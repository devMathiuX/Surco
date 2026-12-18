//! El audio de YouTube (m4a fragmentado) pasado a AAC "suelto" (ADTS)
//! mientras se baja, para el iPhone.
//!
//! AVPlayer no arranca un m4a fragmentado hasta tenerlo entero: recorre
//! todos los fragmentos para saber cuánto dura, y con datos móviles eso son
//! varios segundos de espera en la primera canción (Android, con ExoPlayer,
//! arranca con lo primero que llega). Un AAC con cabeceras ADTS, en cambio,
//! lo empieza a tocar con el primer pedazo. Las muestras de audio son las
//! mismas: solo cambia la "caja" (7 bytes de cabecera por cada cuadro de
//! 1024 muestras en lugar de las cajas `moof`/`mdat`).
//!
//! AVPlayer necesita el largo total antes de empezar. Del índice (`sidx`) se
//! sabe cuántos bytes y cuántas muestras trae cada fragmento, y con eso se
//! calcula un largo que nunca se queda corto; al final se rellena con ceros
//! lo que sobre (unos 36 bytes por fragmento con los archivos de YouTube).

/// Muestras por cuadro de AAC.
const FRAME: u64 = 1024;
/// Cabecera ADTS sin CRC.
const HEADER: u64 = 7;
/// Lo mínimo que ocupa un `moof` de una pista sin contar 4 bytes por
/// muestra: moof 8 + mfhd 16 + traf 8 + tfhd 16 + trun 12.
const MIN_MOOF: u64 = 60;

/// Errores de formato: el archivo no es como los de YouTube.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Unsupported(pub &'static str);

/// Convierte de a pedazos un m4a fragmentado (como llega de la red) en AAC
/// con cabeceras ADTS.
pub(crate) struct Adts {
    /// Bytes recibidos que todavía no se pudieron procesar.
    pending: Vec<u8>,
    /// Bytes del m4a recibidos en total.
    consumed: u64,
    state: State,
    /// Datos de la cabecera ADTS (perfil, frecuencia, canales).
    config: Option<[u8; 3]>,
    /// Largo final del AAC (con el relleno), una vez leído el índice.
    total: Option<u64>,
    /// Duración exacta en segundos, del índice.
    seconds: f64,
    /// AAC escrito hasta ahora.
    written: u64,
    /// Tamaños de las muestras del fragmento en curso.
    sizes: Vec<u32>,
    /// Muestra en curso dentro del `mdat` y bytes que le faltan.
    sample: usize,
    left: u64,
    /// Bytes a saltear en el `mdat` antes de la primera muestra.
    gap: u64,
}

enum State {
    /// Leyendo cajas de arriba (ftyp, moov, sidx, moof…).
    Boxes,
    /// Dentro de un `mdat`: faltan estos bytes.
    Mdat(u64),
    /// Salteando una caja que no interesa: faltan estos bytes.
    Skip(u64),
}

impl Adts {
    pub(crate) fn new() -> Self {
        Self {
            pending: Vec::new(),
            consumed: 0,
            state: State::Boxes,
            config: None,
            total: None,
            seconds: 0.0,
            written: 0,
            sizes: Vec::new(),
            sample: 0,
            left: 0,
            gap: 0,
        }
    }

    /// Bytes del m4a ya recibidos (para retomar la bajada desde ahí).
    pub(crate) fn consumed(&self) -> u64 {
        self.consumed
    }

    /// Largo final del AAC, cuando ya se sabe.
    pub(crate) fn total(&self) -> Option<u64> {
        self.total
    }

    /// Duración exacta (0 hasta leer el índice). AVPlayer solo la estima
    /// con un AAC suelto.
    pub(crate) fn seconds(&self) -> f64 {
        self.seconds
    }

    /// Procesa bytes del m4a y agrega a `out` el AAC que salga.
    pub(crate) fn push(&mut self, bytes: &[u8], out: &mut Vec<u8>) -> Result<(), Unsupported> {
        self.consumed += bytes.len() as u64;
        let mut buf = std::mem::take(&mut self.pending);
        buf.extend_from_slice(bytes);
        let mut pos = 0usize;
        let result = self.process(&buf, &mut pos, out);
        buf.drain(..pos);
        self.pending = buf;
        result
    }

    /// Terminó el m4a: completa el largo anunciado con ceros.
    pub(crate) fn finish(&mut self, out: &mut Vec<u8>) -> Result<(), Unsupported> {
        let total = self.total.ok_or(Unsupported("terminó sin índice"))?;
        let fill = total.saturating_sub(self.written);
        out.resize(out.len() + fill as usize, 0);
        self.written += fill;
        Ok(())
    }

    fn process(
        &mut self,
        data: &[u8],
        pos: &mut usize,
        out: &mut Vec<u8>,
    ) -> Result<(), Unsupported> {
        loop {
            let avail = (data.len() - *pos) as u64;
            match self.state {
                State::Skip(n) => {
                    let take = n.min(avail);
                    *pos += take as usize;
                    if take < n {
                        self.state = State::Skip(n - take);
                        return Ok(());
                    }
                    self.state = State::Boxes;
                }
                State::Mdat(n) => {
                    if avail == 0 {
                        return Ok(());
                    }
                    let take = self.mdat(&data[*pos..*pos + n.min(avail) as usize], out)?;
                    *pos += take;
                    let rest = n - take as u64;
                    if rest == 0 {
                        if self.sample < self.sizes.len() || self.left > 0 {
                            return Err(Unsupported("faltan muestras en el mdat"));
                        }
                        self.state = State::Boxes;
                    } else {
                        self.state = State::Mdat(rest);
                        return Ok(());
                    }
                }
                State::Boxes => {
                    let buf = &data[*pos..];
                    let Some((size, kind, header)) = box_header(buf) else {
                        return Ok(());
                    };
                    match &kind {
                        b"mdat" => {
                            if self.total.is_none() || (self.sizes.is_empty() && self.sample == 0) {
                                return Err(Unsupported("mdat sin moof"));
                            }
                            *pos += header;
                            self.state = State::Mdat(size - header as u64);
                        }
                        b"moov" | b"sidx" | b"moof" => {
                            if (buf.len() as u64) < size {
                                return Ok(());
                            }
                            let body = &buf[header..size as usize];
                            match &kind {
                                b"moov" => self.config = Some(config(body)?),
                                b"sidx" => self.index(body)?,
                                _ => self.fragment(body, size)?,
                            }
                            *pos += size as usize;
                        }
                        _ => {
                            *pos += header;
                            self.state = State::Skip(size - header as u64);
                        }
                    }
                }
            }
        }
    }

    /// Lee el índice: calcula el largo del AAC.
    fn index(&mut self, body: &[u8]) -> Result<(), Unsupported> {
        if self.total.is_some() {
            return Ok(());
        }
        if self.config.is_none() {
            return Err(Unsupported("sidx antes del moov"));
        }
        let version = *body.first().ok_or(Unsupported("sidx corto"))?;
        let timescale = u64::from(be32(body, 8)?);
        let refs_at = if version == 0 { 20 } else { 28 };
        let count = usize::from(be16(body, refs_at + 2)?);
        if timescale == 0 || count == 0 {
            return Err(Unsupported("sidx vacío"));
        }
        let rate = self.rate()?;
        let mut total = 0u64;
        let mut ticks = 0u64;
        for i in 0..count {
            let at = refs_at + 4 + i * 12;
            let word = be32(body, at)?;
            if word >> 31 != 0 {
                return Err(Unsupported("sidx anidado"));
            }
            let size = u64::from(word & 0x7fff_ffff);
            let duration = u64::from(be32(body, at + 4)?);
            ticks += duration;
            // Cuadros como mucho (redondeando para arriba).
            let samples = (duration * rate).div_ceil(timescale);
            let frames = samples.div_ceil(FRAME);
            // AAC del fragmento = muestras + 7 por cuadro
            //   = size - moof - 8 (cabecera del mdat) + 7 × cuadros,
            // con moof >= MIN_MOOF + 4 × cuadros.
            let out = (size + 3 * frames).saturating_sub(MIN_MOOF + 8);
            total += out;
        }
        self.total = Some(total);
        self.seconds = ticks as f64 / timescale as f64;
        Ok(())
    }

    /// Muestras por segundo, de la configuración del moov.
    fn rate(&self) -> Result<u64, Unsupported> {
        let config = self.config.ok_or(Unsupported("sin configuración"))?;
        let index = usize::from((config[0] >> 2) & 0xf);
        RATES
            .get(index)
            .copied()
            .ok_or(Unsupported("frecuencia rara"))
    }

    /// Lee un `moof`: los tamaños de las muestras que trae el `mdat` que sigue.
    fn fragment(&mut self, body: &[u8], moof_size: u64) -> Result<(), Unsupported> {
        if self.total.is_none() {
            return Err(Unsupported("moof antes del índice"));
        }
        let traf = find(body, b"traf").ok_or(Unsupported("moof sin traf"))?;
        let tfhd = find(traf, b"tfhd").ok_or(Unsupported("traf sin tfhd"))?;
        let trun = find(traf, b"trun").ok_or(Unsupported("traf sin trun"))?;
        let tf_flags = be32(tfhd, 0)? & 0xff_ffff;
        if tf_flags & 0x1 != 0 {
            return Err(Unsupported("tfhd con base-data-offset"));
        }
        // Campos opcionales del tfhd, en orden: base offset (8), descripción
        // (4), duración (4), tamaño (4), flags (4).
        let mut at = 8;
        if tf_flags & 0x2 != 0 {
            at += 4;
        }
        if tf_flags & 0x8 != 0 {
            at += 4;
        }
        let default_size = if tf_flags & 0x10 != 0 {
            Some(be32(tfhd, at)?)
        } else {
            None
        };

        let flags = be32(trun, 0)? & 0xff_ffff;
        let count = be32(trun, 4)? as usize;
        let mut at = 8;
        let data_offset = if flags & 0x1 != 0 {
            let v = be32(trun, at)? as i32;
            at += 4;
            Some(i64::from(v))
        } else {
            None
        };
        if flags & 0x4 != 0 {
            at += 4;
        }
        let has_duration = flags & 0x100 != 0;
        let has_size = flags & 0x200 != 0;
        let has_flags = flags & 0x400 != 0;
        let has_cto = flags & 0x800 != 0;
        let mut sizes = Vec::with_capacity(count);
        for _ in 0..count {
            if has_duration {
                at += 4;
            }
            let size = if has_size {
                let v = be32(trun, at)?;
                at += 4;
                v
            } else {
                default_size.ok_or(Unsupported("muestras sin tamaño"))?
            };
            if has_flags {
                at += 4;
            }
            if has_cto {
                at += 4;
            }
            if size == 0 || u64::from(size) + HEADER > 0x1fff {
                return Err(Unsupported("muestra de tamaño raro"));
            }
            sizes.push(size);
        }
        // Las muestras empiezan donde dice el trun (contado desde el moof);
        // lo normal es justo después de la cabecera del mdat.
        let start = moof_size as i64 + 8;
        self.gap = match data_offset {
            Some(off) if off < start => return Err(Unsupported("muestras antes del mdat")),
            Some(off) => (off - start) as u64,
            None => 0,
        };
        self.sizes = sizes;
        self.sample = 0;
        self.left = 0;
        Ok(())
    }

    /// Bytes de un `mdat`: los copia con una cabecera ADTS por muestra.
    /// Devuelve cuántos usó (todos, salvo que se terminen las muestras).
    fn mdat(&mut self, bytes: &[u8], out: &mut Vec<u8>) -> Result<usize, Unsupported> {
        let mut used = 0usize;
        while used < bytes.len() {
            if self.gap > 0 {
                let take = self.gap.min((bytes.len() - used) as u64);
                self.gap -= take;
                used += take as usize;
                continue;
            }
            if self.left == 0 {
                let Some(&size) = self.sizes.get(self.sample) else {
                    // Sobra algo al final del mdat: se ignora.
                    return Ok(bytes.len());
                };
                self.sample += 1;
                self.left = u64::from(size);
                self.emit(&header(self.config.unwrap_or_default(), size), out)?;
            }
            let take = self.left.min((bytes.len() - used) as u64) as usize;
            self.emit(&bytes[used..used + take], out)?;
            self.left -= take as u64;
            used += take;
        }
        if self.left == 0 && self.sample == self.sizes.len() {
            self.sizes.clear();
            self.sample = 0;
        }
        Ok(used)
    }

    fn emit(&mut self, bytes: &[u8], out: &mut Vec<u8>) -> Result<(), Unsupported> {
        self.written += bytes.len() as u64;
        if self.total.is_some_and(|t| self.written > t) {
            return Err(Unsupported("el AAC pasó el largo calculado"));
        }
        out.extend_from_slice(bytes);
        Ok(())
    }
}

/// Frecuencias de muestreo de AAC, por índice.
const RATES: [u64; 13] = [
    96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350,
];

/// Cabecera ADTS de un cuadro de `size` bytes.
fn header(config: [u8; 3], size: u32) -> [u8; 7] {
    let len = size + HEADER as u32;
    [
        0xff,
        0xf1,
        config[0],
        config[1] | ((len >> 11) & 0x3) as u8,
        ((len >> 3) & 0xff) as u8,
        (((len & 0x7) << 5) as u8) | 0x1f,
        0xfc,
    ]
}

/// Perfil, frecuencia y canales (bytes 2 y 3 de la cabecera ADTS) sacados
/// de la AudioSpecificConfig del `esds` dentro del `moov`.
fn config(moov: &[u8]) -> Result<[u8; 3], Unsupported> {
    let at = moov
        .windows(4)
        .position(|w| w == b"esds")
        .ok_or(Unsupported("sin esds"))?;
    // esds: versión y flags (4), después descriptores.
    let mut p = at + 8;
    descriptor(moov, &mut p, 0x03, 0)?;
    // ES_Descriptor: id (2) y flags (1), con campos opcionales.
    let flags = *moov.get(p + 2).ok_or(Unsupported("esds corto"))?;
    p += 3;
    if flags & 0x80 != 0 {
        p += 2;
    }
    if flags & 0x40 != 0 {
        p += 1 + usize::from(*moov.get(p).ok_or(Unsupported("esds corto"))?);
    }
    if flags & 0x20 != 0 {
        p += 2;
    }
    // DecoderConfigDescriptor: 13 bytes antes de la DecoderSpecificInfo.
    descriptor(moov, &mut p, 0x04, 13)?;
    descriptor(moov, &mut p, 0x05, 0)?;
    let a = *moov.get(p).ok_or(Unsupported("esds corto"))?;
    let b = *moov.get(p + 1).ok_or(Unsupported("esds corto"))?;
    let object = a >> 3;
    let rate = ((a & 0x7) << 1) | (b >> 7);
    let channels = (b >> 3) & 0xf;
    if !(1..=4).contains(&object) || rate > 12 || channels == 0 || channels > 7 {
        return Err(Unsupported("AAC que ADTS no puede describir"));
    }
    Ok([
        ((object - 1) << 6) | (rate << 2) | (channels >> 2),
        (channels & 0x3) << 6,
        0,
    ])
}

/// Salta la cabecera de un descriptor del `esds` (tag y largo variable) y
/// `skip` bytes más.
fn descriptor(buf: &[u8], p: &mut usize, tag: u8, skip: usize) -> Result<(), Unsupported> {
    if buf.get(*p) != Some(&tag) {
        return Err(Unsupported("esds raro"));
    }
    *p += 1;
    for _ in 0..4 {
        let b = *buf.get(*p).ok_or(Unsupported("esds corto"))?;
        *p += 1;
        if b & 0x80 == 0 {
            break;
        }
    }
    *p += skip;
    Ok(())
}

/// (tamaño, tipo, largo de la cabecera) de la caja que empieza en `buf`.
fn box_header(buf: &[u8]) -> Option<(u64, [u8; 4], usize)> {
    if buf.len() < 8 {
        return None;
    }
    let size = u64::from(u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]));
    let kind = [buf[4], buf[5], buf[6], buf[7]];
    if size == 1 {
        if buf.len() < 16 {
            return None;
        }
        let mut big = [0u8; 8];
        big.copy_from_slice(&buf[8..16]);
        return Some((u64::from_be_bytes(big).max(16), kind, 16));
    }
    // size 0 = hasta el final: se trata como muy grande.
    let size = if size == 0 {
        u64::MAX >> 1
    } else {
        size.max(8)
    };
    Some((size, kind, 8))
}

/// El contenido de la caja `kind` dentro de `buf` (que tiene cajas seguidas).
fn find<'a>(buf: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    let mut at = 0usize;
    while let Some((size, k, header)) = box_header(&buf[at..]) {
        let end = at.checked_add(usize::try_from(size).ok()?)?;
        if end > buf.len() {
            return None;
        }
        if &k == kind {
            return Some(&buf[at + header..end]);
        }
        at = end;
    }
    None
}

fn be32(buf: &[u8], at: usize) -> Result<u32, Unsupported> {
    buf.get(at..at + 4)
        .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or(Unsupported("caja corta"))
}

fn be16(buf: &[u8], at: usize) -> Result<u16, Unsupported> {
    buf.get(at..at + 2)
        .map(|b| u16::from_be_bytes([b[0], b[1]]))
        .ok_or(Unsupported("caja corta"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DASH: &[u8] = include_bytes!("../tests/fixtures/fragmentos.m4a");

    fn convert(data: &[u8], step: usize) -> (Vec<u8>, u64) {
        let mut a = Adts::new();
        let mut out = Vec::new();
        for piece in data.chunks(step) {
            a.push(piece, &mut out).unwrap_or_else(|e| panic!("{e:?}"));
        }
        a.finish(&mut out).unwrap_or_else(|e| panic!("{e:?}"));
        (out, a.total().unwrap_or(0))
    }

    /// Recorre los cuadros ADTS: (cuadros, bytes de audio, relleno final).
    fn frames(aac: &[u8]) -> (usize, usize, usize) {
        let (mut at, mut n, mut audio) = (0usize, 0usize, 0usize);
        while at + 7 <= aac.len() && aac[at] == 0xff && aac[at + 1] & 0xf6 == 0xf0 {
            let len = (usize::from(aac[at + 3] & 0x3) << 11)
                | (usize::from(aac[at + 4]) << 3)
                | usize::from(aac[at + 5] >> 5);
            assert!(len > 7);
            n += 1;
            audio += len - 7;
            at += len;
        }
        let rest = &aac[at.min(aac.len())..];
        assert!(
            rest.iter().all(|&b| b == 0),
            "basura después del último cuadro"
        );
        (n, audio, rest.len())
    }

    #[test]
    fn converts_fragmented_m4a() {
        let (out, total) = convert(DASH, DASH.len());
        assert_eq!(out.len() as u64, total);
        let (n, audio, fill) = frames(&out);
        let mut a = Adts::new();
        a.push(DASH, &mut Vec::new())
            .unwrap_or_else(|e| panic!("{e:?}"));
        assert!((a.seconds() - 6.0).abs() < 0.1, "{} s", a.seconds());
        // 6 s a 44,1 kHz: unos 259 cuadros (más el de arranque del codificador).
        assert!((255..=265).contains(&n), "{n} cuadros");
        assert!(audio > 60_000);
        // El relleno es chico: menos de 100 bytes por fragmento.
        assert!(fill < 100 * 8, "relleno de {fill}");
        // Estéreo, 44,1 kHz, AAC-LC.
        assert_eq!(out[2], (1 << 6) | (4 << 2));
        assert_eq!(out[3] >> 6, 2);
    }

    #[test]
    fn same_result_in_small_pieces() {
        let (whole, _) = convert(DASH, DASH.len());
        for step in [1, 7, 100, 4096] {
            assert_eq!(convert(DASH, step).0, whole, "pedazos de {step}");
        }
    }

    #[test]
    fn total_known_after_header() {
        let mut a = Adts::new();
        let mut out = Vec::new();
        a.push(&DASH[..2048], &mut out)
            .unwrap_or_else(|e| panic!("{e:?}"));
        assert!(a.total().is_some());
    }

    #[test]
    fn rejects_non_fragmented() {
        let plain = include_bytes!("../../player/tests/fixtures/tone.m4a");
        let mut a = Adts::new();
        let mut out = Vec::new();
        let r = a.push(plain, &mut out).and_then(|()| a.finish(&mut out));
        assert!(r.is_err());
    }
}
