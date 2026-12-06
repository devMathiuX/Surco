//! Compartir una playlist con un link y abrir los links que llegan.
//!
//! Compartir pide cuenta: sube una copia a la nube y copia el link al
//! portapapeles. Un link se abre pegándolo en Importar, o desde la página web
//! con `surco://p/<código>` (el sistema abre Surco con eso como argumento; si
//! Surco ya estaba abierto, se lo pasa a esa ventana, ver [`forward`]).

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::time::Duration;

use iced::Task;
use surco_storage::share::{self, Shared};
use surco_sync::Session;

use crate::playlists::OWN_SOURCE;
use crate::{account, Message, Notice, Surco, RUNTIME};

/// Puerto local donde la ventana abierta escucha links de otra instancia.
const PORT: u16 = 47_615;
/// Primera línea de lo que se manda por el puerto (para no confundirse con
/// otro programa).
const HELLO: &str = "surco-link";

pub(crate) type SharedResult = Result<(String, Session), String>;
pub(crate) type OpenedResult = Result<Option<Shared>, String>;

/// El código de un link pasado como argumento al abrir Surco.
pub(crate) fn code_from_args() -> Option<String> {
    std::env::args().skip(1).find_map(|a| share::parse_code(&a))
}

/// Si ya hay un Surco abierto, le pasa el código y devuelve `true` (esta
/// instancia tiene que cerrarse).
pub(crate) fn forward(code: &str) -> bool {
    let addr = (Ipv4Addr::LOCALHOST, PORT).into();
    let Ok(mut s) = TcpStream::connect_timeout(&addr, Duration::from_millis(300)) else {
        return false;
    };
    let _ = s.set_write_timeout(Some(Duration::from_secs(1)));
    s.write_all(format!("{HELLO}\n{code}\n").as_bytes()).is_ok()
}

/// Escucha los links que manden otras instancias. Cada código llega como
/// [`Message::OpenShared`].
pub(crate) fn listen() -> impl iced::futures::Stream<Item = Message> {
    iced::stream::channel(
        8,
        async |mut out: iced::futures::channel::mpsc::Sender<Message>| {
            use iced::futures::SinkExt;
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
            let started = std::thread::Builder::new()
                .name("surco-links".into())
                .spawn(move || {
                    let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, PORT)) else {
                        tracing::warn!(port = PORT, "no se pudo escuchar links de otras ventanas");
                        return;
                    };
                    for conn in listener.incoming().flatten() {
                        let _ = conn.set_read_timeout(Some(Duration::from_secs(2)));
                        let mut lines = BufReader::new(conn).lines();
                        if lines.next().and_then(|l| l.ok()).as_deref() != Some(HELLO) {
                            continue;
                        }
                        if let Some(code) = lines
                            .next()
                            .and_then(|l| l.ok())
                            .and_then(|l| share::parse_code(&format!("{}{l}", share::SCHEME)))
                        {
                            if tx.send(code).is_err() {
                                return;
                            }
                        }
                    }
                });
            if started.is_err() {
                return;
            }
            while let Some(code) = rx.recv().await {
                if out.send(Message::OpenShared(code)).await.is_err() {
                    return;
                }
            }
        },
    )
}

impl Surco {
    /// Sube la playlist y copia su link.
    pub(crate) fn share_playlist(&mut self, index: usize) -> Task<Message> {
        self.playlist_menu = None;
        let Some((p, _)) = self.playlists.get(index) else {
            return Task::none();
        };
        let Some(mut session) = self.account.session() else {
            self.notice = Some(Notice {
                error: true,
                text: tr!(
                    "Para compartir una playlist necesitás una cuenta (Ajustes > Cuenta). Para abrir un link no hace falta.",
                    "Sharing a playlist needs an account (Settings > Account). Opening a link doesn't."
                )
                .into(),
            });
            return Task::none();
        };
        if p.tracks.is_empty() {
            self.notice = Some(Notice {
                error: true,
                text: tr!("La playlist está vacía.", "The playlist is empty.").into(),
            });
            return Task::none();
        }
        let tracks = match self.store.as_ref().map(|s| s.shared_tracks(p)) {
            Some(Ok(t)) => t,
            _ => p
                .tracks
                .iter()
                .map(|t| share::SharedTrack {
                    track: t.clone(),
                    youtube_id: None,
                })
                .collect(),
        };
        let Some(rt) = RUNTIME.get() else {
            return Task::none();
        };
        let (id, name) = (p.id.clone(), p.name.clone());
        self.notice = Some(Notice {
            error: false,
            text: tr!("Armando el link…", "Making the link…").into(),
        });
        let job = rt.spawn(async move {
            let client = account::client();
            share::share(&client, &mut session, &id, &name, &tracks)
                .await
                .map(|code| (code, session))
                .map_err(|e| account::human(&e))
        });
        Task::perform(
            async move { job.await.unwrap_or_else(|e| Err(e.to_string())) },
            Message::PlaylistShared,
        )
    }

    pub(crate) fn on_playlist_shared(&mut self, result: SharedResult) -> Task<Message> {
        match result {
            Ok((code, session)) => {
                self.account.renewed(session);
                let link = share::link(&code);
                tracing::info!(%link, "playlist compartida");
                self.notice = Some(Notice {
                    error: false,
                    text: trf!("Link copiado: {link}", "Link copied: {link}"),
                });
                iced::clipboard::write(link)
            }
            Err(e) => {
                self.notice = Some(Notice {
                    error: true,
                    text: crate::errors::notice(tr!("No se pudo compartir", "Couldn't share"), &e),
                });
                Task::none()
            }
        }
    }

    /// Trae la playlist de un link para sumarla a la biblioteca.
    pub(crate) fn open_shared(&mut self, code: String) -> Task<Message> {
        let Some(rt) = RUNTIME.get() else {
            return Task::none();
        };
        self.importing = true;
        self.notice = None;
        let job = rt.spawn(async move {
            share::fetch(&account::client(), &code)
                .await
                .map_err(|e| account::human(&e))
        });
        Task::perform(
            async move { job.await.unwrap_or_else(|e| Err(e.to_string())) },
            Message::SharedOpened,
        )
    }

    pub(crate) fn on_shared_opened(&mut self, result: OpenedResult) -> Task<Message> {
        let shared = match result {
            Ok(Some(s)) => s,
            Ok(None) => {
                self.importing = false;
                self.notice = Some(Notice {
                    error: true,
                    text: tr!(
                        "Ese link no existe o se dejó de compartir.",
                        "That link doesn't exist or isn't shared anymore."
                    )
                    .into(),
                });
                return Task::none();
            }
            Err(e) => {
                self.importing = false;
                self.notice = Some(Notice {
                    error: true,
                    text: crate::errors::notice(
                        tr!("No se pudo abrir el link", "Couldn't open the link"),
                        &e,
                    ),
                });
                return Task::none();
            }
        };
        // Los videos de quien compartió: las canciones suenan igual y no hay
        // que buscarlas.
        if let Some(store) = &self.store {
            match store.seed_shared(&shared) {
                Ok(seeded) => {
                    for (k, m) in &seeded {
                        self.resolutions
                            .insert(k.clone(), crate::playback::TrackRes::Done(m.clone()));
                    }
                    if let Some(r) = &self.resolver {
                        r.seed(seeded);
                    }
                }
                Err(e) => {
                    tracing::warn!(error = %e, "guardar los videos de la playlist compartida")
                }
            }
        }
        tracing::info!(code = %shared.code, tracks = shared.tracks.len(), "playlist compartida abierta");
        self.imported(Ok(surco_spotify::Imported {
            playlist: shared.playlist(),
            source: OWN_SOURCE,
            warnings: Vec::new(),
        }))
    }
}
