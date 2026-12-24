//! Audio de YouTube para el iPhone, bajado entero en un solo pedido.
//!
//! Desde diciembre de 2026 YouTube (con datos móviles, al menos) contesta
//! el primer pedido de rango de un audio y a los siguientes les da 403,
//! aunque se pida una URL nueva. Con pedazos de 1 MiB eso cortaba las
//! canciones en el minuto. Ahora el primer pedido pide hasta [`BIG`] bytes
//! (una canción entera, como hace yt-dlp con sus pedazos de 10 MiB) y se lee
//! a medida que llega: AVPlayer recibe sus pedazos de lo ya bajado sin
//! esperar al final.
//!
//! Lo que recibe AVPlayer no es el m4a tal cual sino el mismo audio como AAC
//! con cabeceras ADTS (ver [`crate::adts`]): con el m4a fragmentado AVPlayer
//! esperaba a tenerlo entero antes de sonar (hasta 10 s la primera canción
//! con datos móviles); con ADTS arranca con el primer pedazo. Si el archivo
//! no se puede convertir, va el m4a como antes.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use reqwest::header::{CONTENT_RANGE, RANGE, USER_AGENT};
use tokio::sync::watch;

use crate::adts::Adts;
use crate::{chain, to_stream, AudioChunk, Core, Result, SurcoError, ROUTES};
use surco_provider::STREAM_URL_TTL;

/// Bytes por pedido: 10 MiB, como yt-dlp. Una canción de 5 minutos a
/// 128 kb/s ocupa unos 5 MB, así que casi siempre alcanza con uno.
const BIG: u64 = 10 << 20;
/// Sin llegar nada en este tiempo, la conexión se da por colgada.
const STALL: Duration = Duration::from_secs(20);
/// Audios guardados como máximo (el que suena y los que siguen).
const KEEP: usize = 4;
/// Cortes de red seguidos tras los cuales se abandona la bajada.
const MAX_NET_ERRORS: u32 = 4;
/// Un pedido de AVPlayer se contesta en cuanto hay esto (o lo que pidió, si
/// es menos), sin esperar al pedazo entero: así suena antes.
const MIN_PIECE: u64 = 64 << 10;

/// Bajadas en curso o terminadas, de la menos a la más usada.
#[derive(Default)]
pub(crate) struct Downloads(Mutex<Vec<(String, Arc<Download>)>>);

/// Un audio que se está bajando.
struct Download {
    /// Lo que se le da a AVPlayer (AAC con ADTS, o el m4a tal cual).
    data: Mutex<Vec<u8>>,
    mime: Mutex<String>,
    progress: watch::Sender<Progress>,
    /// Ya no se usa (salió de la lista): la bajada se corta.
    dropped: AtomicBool,
    /// Cómo se pasa lo que llega de YouTube a `data`.
    conv: Mutex<Conv>,
}

/// Qué se hace con los bytes del m4a que llegan.
enum Conv {
    /// Se pasan a ADTS. `head` guarda lo recibido hasta saber si se puede
    /// (por si hay que volver al m4a).
    Adts { adts: Adts, head: Vec<u8> },
    /// Van tal cual.
    Raw,
}

/// Qué hizo [`Download::feed`].
enum Fed {
    Ok,
    /// El m4a ya no se puede seguir convirtiendo.
    Broken(String),
}

#[derive(Clone, Default)]
struct Progress {
    /// Bytes bajados.
    len: u64,
    /// Largo total del archivo, cuando se sabe.
    total: Option<u64>,
    /// Duración exacta del audio (0 si no se sabe).
    seconds: f64,
    /// La bajada terminó (entera o con `error`).
    done: bool,
    error: Option<String>,
}

impl Download {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            data: Mutex::new(Vec::new()),
            mime: Mutex::new("audio/aac".into()),
            progress: watch::Sender::new(Progress::default()),
            dropped: AtomicBool::new(false),
            conv: Mutex::new(Conv::Adts {
                adts: Adts::new(),
                head: Vec::new(),
            }),
        })
    }

    /// Bytes del m4a ya recibidos: la bajada sigue desde ahí.
    fn raw_len(&self) -> u64 {
        match self.conv.lock().as_deref() {
            Ok(Conv::Adts { adts, .. }) => adts.consumed(),
            _ => self.data.lock().map(|d| d.len() as u64).unwrap_or(0),
        }
    }

    /// Bytes nuevos del m4a (que mide `raw_total` en total).
    fn feed(&self, bytes: &[u8], raw_total: Option<u64>) -> Fed {
        let (Ok(mut conv), Ok(mut data)) = (self.conv.lock(), self.data.lock()) else {
            return Fed::Broken("audio bloqueado".into());
        };
        let mut seconds = 0.0;
        let total = match &mut *conv {
            Conv::Raw => {
                data.extend_from_slice(bytes);
                raw_total
            }
            Conv::Adts { adts, head } => match adts.push(bytes, &mut data) {
                Ok(()) if adts.total().is_some() => {
                    head.clear();
                    seconds = adts.seconds();
                    adts.total()
                }
                Ok(()) => {
                    head.extend_from_slice(bytes);
                    None
                }
                Err(e) if adts.total().is_none() => {
                    // No es como los de YouTube: va el m4a tal cual.
                    tracing::warn!(error = e.0, "audio sin pasar a AAC");
                    head.extend_from_slice(bytes);
                    *data = std::mem::take(head);
                    *conv = Conv::Raw;
                    if let Ok(mut m) = self.mime.lock() {
                        *m = "audio/mp4".into();
                    }
                    raw_total
                }
                Err(e) => return Fed::Broken(format!("no se pudo pasar a AAC: {}", e.0)),
            },
        };
        let len = data.len() as u64;
        self.progress.send_modify(|p| {
            p.len = len;
            if total.is_some() {
                p.total = total;
                p.seconds = seconds;
            }
        });
        Fed::Ok
    }

    /// Llegó el m4a entero: completa el AAC.
    fn complete(&self) -> Fed {
        let (Ok(mut conv), Ok(mut data)) = (self.conv.lock(), self.data.lock()) else {
            return Fed::Broken("audio bloqueado".into());
        };
        let total = match &mut *conv {
            Conv::Raw => data.len() as u64,
            Conv::Adts { adts, head } => {
                if adts.total().is_none() || adts.finish(&mut data).is_err() {
                    // Terminó sin poder convertirse: el m4a tal cual.
                    *data = std::mem::take(head);
                    *conv = Conv::Raw;
                    if let Ok(mut m) = self.mime.lock() {
                        *m = "audio/mp4".into();
                    }
                }
                data.len() as u64
            }
        };
        self.progress.send_modify(|p| {
            p.len = total;
            p.total = Some(total);
        });
        Fed::Ok
    }

    fn mime(&self) -> String {
        self.mime
            .lock()
            .map(|m| m.clone())
            .unwrap_or_else(|_| "audio/mp4".into())
    }

    fn finish(&self, error: Option<String>) {
        self.progress.send_modify(|p| {
            p.done = true;
            p.error = error;
        });
    }
}

/// Bytes `start..start+length` del audio de `video`: espera a que la bajada
/// llegue hasta ahí (o termine).
pub(crate) async fn read(
    core: &Arc<Core>,
    video: &str,
    start: u64,
    length: u64,
) -> Result<AudioChunk> {
    let download = get_or_start(core, video);
    let mut rx = download.progress.subscribe();
    loop {
        let p = rx.borrow_and_update().clone();
        let want = start + length.max(1);
        let enough = start + length.clamp(1, MIN_PIECE);
        let ready = match p.total {
            Some(total) => p.len >= enough.min(total),
            None => false,
        };
        if ready || (p.done && p.len > start) || p.total.is_some_and(|t| start >= t) {
            let data = download
                .data
                .lock()
                .map(|d| {
                    let from = (start as usize).min(d.len());
                    let to = (want as usize).min(d.len());
                    d[from..to].to_vec()
                })
                .unwrap_or_default();
            return Ok(AudioChunk {
                total: p.total.unwrap_or(p.len),
                data,
                mime: download.mime(),
                seconds: p.seconds,
            });
        }
        if p.done {
            return Err(SurcoError::Network(
                p.error.unwrap_or_else(|| "no llegó el audio".into()),
            ));
        }
        if tokio::time::timeout(crate::READ_AUDIO_TIMEOUT, rx.changed())
            .await
            .is_err()
        {
            return Err(SurcoError::Network("el audio dejó de llegar".into()));
        }
    }
}

/// La bajada de un video: la que ya hay o una nueva. Una que falló se
/// retoma desde donde quedó.
fn get_or_start(core: &Arc<Core>, video: &str) -> Arc<Download> {
    let Ok(mut list) = core.downloads.0.lock() else {
        let fresh = Download::new();
        spawn(core, video, fresh.clone());
        return fresh;
    };
    let found = list.iter().position(|(v, _)| v == video);
    let existing = found.map(|i| list.remove(i).1);
    let download = match existing {
        Some(d) if d.progress.borrow().error.is_none() => d,
        Some(failed) => {
            // La bajada anterior ya terminó (con error): sigue la misma.
            failed.progress.send_modify(|p| {
                p.done = false;
                p.error = None;
            });
            spawn(core, video, failed.clone());
            failed
        }
        None => {
            let fresh = Download::new();
            spawn(core, video, fresh.clone());
            fresh
        }
    };
    list.push((video.to_owned(), download.clone()));
    while list.len() > KEEP {
        let (_, old) = list.remove(0);
        old.dropped.store(true, Ordering::Relaxed);
    }
    download
}

fn spawn(core: &Arc<Core>, video: &str, download: Arc<Download>) {
    let core = core.clone();
    let video = video.to_owned();
    tokio::spawn(async move {
        let error = run(&core, &video, &download).await.err().map(|e| match e {
            SurcoError::Network(m) => m,
            other => other.to_string(),
        });
        if let Some(e) = &error {
            tracing::warn!(video, error = %e, "no se pudo bajar el audio");
        }
        download.finish(error);
    });
}

/// Baja el audio entero, por pedidos de [`BIG`] bytes. Ante un 403 pide una
/// URL nueva por el mismo camino y después prueba el siguiente ([`ROUTES`]).
async fn run(core: &Core, video: &str, download: &Download) -> Result<()> {
    let mut refresh = false;
    let mut next_route: Option<usize> = None;
    let mut forbidden = 0usize;
    let mut net_errors = 0u32;
    let mut raw_total: Option<u64> = None;
    loop {
        if download.dropped.load(Ordering::Relaxed) {
            return Ok(());
        }
        let offset = download.raw_len();
        if raw_total.is_some_and(|t| offset >= t) {
            return finished(download.complete());
        }
        let wanted = next_route.unwrap_or_else(|| core.route.load(Ordering::Relaxed));
        let (info, route) = core.stream_by(video, refresh, wanted).await?;
        let stream = to_stream(info, STREAM_URL_TTL, route);
        refresh = false;
        let end = offset + BIG - 1;
        let mut request = core
            .route_http(route)
            .get(&stream.url)
            .header(RANGE, format!("bytes={offset}-{end}"));
        if let Some(agent) = &stream.user_agent {
            request = request.header(USER_AGENT, agent);
        }
        let response = match tokio::time::timeout(STALL, request.send()).await {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => {
                net_errors += 1;
                if net_errors >= MAX_NET_ERRORS {
                    return Err(SurcoError::Network(chain(&e)));
                }
                tokio::time::sleep(Duration::from_millis(500 * u64::from(net_errors))).await;
                continue;
            }
            Err(_) => {
                net_errors += 1;
                if net_errors >= MAX_NET_ERRORS {
                    return Err(SurcoError::Network("YouTube no contesta".into()));
                }
                continue;
            }
        };
        let status = response.status();
        if status.as_u16() == 403 || status.as_u16() == 410 {
            forbidden += 1;
            if forbidden >= ROUTES.len() * 2 {
                return Err(SurcoError::Network(format!(
                    "la URL del audio sigue dando 403 (probé {} caminos)",
                    ROUTES.len()
                )));
            }
            tracing::warn!(video, route, forbidden, offset, "403 al bajar audio");
            refresh = true;
            let step = usize::from(forbidden.is_multiple_of(2));
            next_route = Some((route + step) % ROUTES.len());
            continue;
        }
        if !status.is_success() {
            return Err(SurcoError::Network(format!("YouTube contestó {status}")));
        }
        // "Content-Range: bytes 0-1048575/3456789" trae el largo total.
        let total = response
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit('/').next())
            .and_then(|v| v.parse::<u64>().ok())
            .or_else(|| response.content_length().map(|l| offset + l));
        if stream.mime != "audio/mp4" {
            // No es m4a (webm): va tal cual.
            if let Ok(mut conv) = download.conv.lock() {
                if matches!(*conv, Conv::Adts { .. }) && offset == 0 {
                    *conv = Conv::Raw;
                    if let Ok(mut m) = download.mime.lock() {
                        m.clone_from(&stream.mime);
                    }
                }
            }
        }
        raw_total = total.or(raw_total);
        if forbidden > 0 && route != core.route.load(Ordering::Relaxed) {
            // El plan B anduvo: las canciones que siguen arrancan por ahí.
            tracing::warn!(video, route, "audio por otro camino");
            core.route.store(route, Ordering::Relaxed);
        }
        let mut response = response;
        let mut got = 0u64;
        loop {
            if download.dropped.load(Ordering::Relaxed) {
                return Ok(());
            }
            match tokio::time::timeout(STALL, response.chunk()).await {
                Ok(Ok(Some(bytes))) => {
                    got += bytes.len() as u64;
                    if let Fed::Broken(e) = download.feed(&bytes, raw_total) {
                        return Err(SurcoError::Network(e));
                    }
                }
                Ok(Ok(None)) => break,
                Ok(Err(_)) | Err(_) => {
                    // Se cortó a mitad: se sigue desde lo que llegó.
                    net_errors += 1;
                    if net_errors >= MAX_NET_ERRORS {
                        return Err(SurcoError::Network("se cortó la descarga del audio".into()));
                    }
                    break;
                }
            }
        }
        if got > 0 {
            net_errors = 0;
            forbidden = 0;
            next_route = None;
        }
        if total.is_none() {
            // Sin largo total: lo que llegó es todo.
            return finished(download.complete());
        }
    }
}

fn finished(fed: Fed) -> Result<()> {
    match fed {
        Fed::Ok => Ok(()),
        Fed::Broken(e) => Err(SurcoError::Network(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fetch(file: &[u8], step: usize) -> (Vec<u8>, String, Progress) {
        let d = Download::new();
        for piece in file.chunks(step) {
            assert!(matches!(d.feed(piece, Some(file.len() as u64)), Fed::Ok));
        }
        assert!(matches!(d.complete(), Fed::Ok));
        let data = d.data.lock().map(|d| d.clone()).unwrap_or_default();
        let p = d.progress.borrow().clone();
        (data, d.mime(), p)
    }

    #[test]
    fn fragmented_m4a_goes_out_as_aac() {
        let file = include_bytes!("../tests/fixtures/fragmentos.m4a");
        let (data, mime, p) = fetch(file, 1000);
        assert_eq!(mime, "audio/aac");
        assert_eq!(&data[..2], &[0xff, 0xf1]);
        assert_eq!(p.total, Some(data.len() as u64));
        assert!((p.seconds - 6.0).abs() < 0.1);
    }

    #[test]
    fn total_is_known_after_the_first_bytes() {
        let file = include_bytes!("../tests/fixtures/fragmentos.m4a");
        let d = Download::new();
        assert!(matches!(
            d.feed(&file[..4096], Some(file.len() as u64)),
            Fed::Ok
        ));
        let p = d.progress.borrow().clone();
        assert!(p.total.is_some());
        assert!(p.len > 0);
    }

    #[test]
    fn other_m4a_goes_as_is() {
        let file = include_bytes!("../../player/tests/fixtures/tone.m4a");
        let (data, mime, p) = fetch(file, 1000);
        assert_eq!(mime, "audio/mp4");
        assert_eq!(data, file.to_vec());
        assert_eq!(p.total, Some(file.len() as u64));
    }
}
