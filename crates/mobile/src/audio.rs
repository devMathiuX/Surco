//! Audio de YouTube para el iPhone, bajado entero en un solo pedido.
//!
//! Desde diciembre de 2026 YouTube (con datos móviles, al menos) contesta
//! el primer pedido de rango de un audio y a los siguientes les da 403,
//! aunque se pida una URL nueva. Con pedazos de 1 MiB eso cortaba las
//! canciones en el minuto. Ahora el primer pedido pide hasta [`BIG`] bytes
//! (una canción entera, como hace yt-dlp con sus pedazos de 10 MiB) y se lee
//! a medida que llega: AVPlayer recibe sus pedazos de lo ya bajado sin
//! esperar al final.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use reqwest::header::{CONTENT_RANGE, RANGE, USER_AGENT};
use tokio::sync::watch;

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

/// Bajadas en curso o terminadas, de la menos a la más usada.
#[derive(Default)]
pub(crate) struct Downloads(Mutex<Vec<(String, Arc<Download>)>>);

/// Un audio que se está bajando.
struct Download {
    data: Mutex<Vec<u8>>,
    mime: Mutex<String>,
    progress: watch::Sender<Progress>,
    /// Ya no se usa (salió de la lista): la bajada se corta.
    dropped: AtomicBool,
}

#[derive(Clone, Default)]
struct Progress {
    /// Bytes bajados.
    len: u64,
    /// Largo total del archivo, cuando se sabe.
    total: Option<u64>,
    /// La bajada terminó (entera o con `error`).
    done: bool,
    error: Option<String>,
}

impl Download {
    fn new(data: Vec<u8>, total: Option<u64>, mime: String) -> Arc<Self> {
        let len = data.len() as u64;
        Arc::new(Self {
            data: Mutex::new(data),
            mime: Mutex::new(mime),
            progress: watch::Sender::new(Progress {
                len,
                total,
                ..Progress::default()
            }),
            dropped: AtomicBool::new(false),
        })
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
        let ready = match p.total {
            Some(total) => p.len >= want.min(total),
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
        let fresh = Download::new(Vec::new(), None, "audio/mp4".into());
        spawn(core, video, fresh.clone());
        return fresh;
    };
    let found = list.iter().position(|(v, _)| v == video);
    let existing = found.map(|i| list.remove(i).1);
    let download = match existing {
        Some(d) if d.progress.borrow().error.is_none() => d,
        Some(failed) => {
            let p = failed.progress.borrow().clone();
            let data = failed.data.lock().map(|d| d.clone()).unwrap_or_default();
            let again = Download::new(data, p.total, failed.mime());
            spawn(core, video, again.clone());
            again
        }
        None => {
            let fresh = Download::new(Vec::new(), None, "audio/mp4".into());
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
    loop {
        if download.dropped.load(Ordering::Relaxed) {
            return Ok(());
        }
        let p = download.progress.borrow().clone();
        let offset = p.len;
        if p.total.is_some_and(|t| offset >= t) {
            return Ok(());
        }
        let wanted = next_route.unwrap_or_else(|| core.route.load(Ordering::Relaxed));
        let (info, route) = core.stream_by(video, refresh, wanted).await?;
        let stream = to_stream(info, STREAM_URL_TTL);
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
        if let Ok(mut m) = download.mime.lock() {
            m.clone_from(&stream.mime);
        }
        download
            .progress
            .send_modify(|p| p.total = total.or(p.total));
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
                    let len = match download.data.lock() {
                        Ok(mut d) => {
                            d.extend_from_slice(&bytes);
                            d.len() as u64
                        }
                        Err(_) => return Err(SurcoError::Network("audio bloqueado".into())),
                    };
                    download.progress.send_modify(|p| p.len = len);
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
            download.progress.send_modify(|p| p.total = Some(p.len));
            return Ok(());
        }
    }
}
