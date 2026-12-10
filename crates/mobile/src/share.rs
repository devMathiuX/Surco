//! Playlists compartidas con un link (lo mismo que en la PC, ver
//! `surco_storage::share`). Compartir pide cuenta; abrir un link no.

use surco_storage::share;
use surco_storage::StoredPlaylist;

use crate::account::client;
use crate::library::OWN_SOURCE;
use crate::{Core, ImportResult, Result, SurcoError};

/// Lo que pasó al traer de nuevo las playlists que se siguen.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FollowRefresh {
    /// Alguna cambió: hay que recargar la biblioteca.
    pub changed: bool,
    /// Nombres de las que su dueño dejó de compartir (quedaron como copia).
    pub gone: Vec<String>,
}

#[uniffi::export(async_runtime = "tokio")]
impl Core {
    /// Sube la playlist y devuelve el link para compartir. Volver a
    /// compartirla actualiza la copia y mantiene el mismo link.
    pub async fn share_playlist(&self, id: String) -> Result<String> {
        let mut session = self.session().ok_or_else(|| {
            SurcoError::SignedOut("para compartir una playlist hace falta una cuenta".into())
        })?;
        let stored = self.stored(&id)?;
        if stored.playlist.tracks.is_empty() {
            return Err(SurcoError::Invalid("la playlist está vacía".into()));
        }
        let tracks = self.store()?.shared_tracks(&stored.playlist)?;
        let hash = share::content_hash(&stored.playlist.name, &tracks);
        let before = session.clone();
        let code = share::share(
            &client(),
            &mut session,
            &stored.playlist.id,
            &stored.playlist.name,
            &tracks,
        )
        .await;
        if session != before {
            self.save_session(&session)?;
        }
        let code = code?;
        // Anotada: al editarla se vuelve a subir sola (ver `sync_now`).
        self.store()?
            .remember_shared(&stored.playlist.id, &code, &hash)?;
        Ok(share::link(&code))
    }

    /// Es un link de playlist compartida de Surco (la página o
    /// `surco://p/…`).
    pub fn is_shared_link(&self, link: String) -> bool {
        share::parse_code(&link).is_some()
    }

    /// Trae la playlist de un link y la suma a la biblioteca: con `follow`
    /// se sigue (se actualiza sola, ver [`Core::refresh_followed`]); si no,
    /// queda una copia propia que se puede editar. Abrir el mismo link otra
    /// vez la actualiza.
    pub async fn open_shared(&self, link: String, follow: bool) -> Result<ImportResult> {
        let code = share::parse_code(&link)
            .ok_or_else(|| SurcoError::Invalid("ese no es un link de Surco".into()))?;
        let shared = share::fetch(&client(), &code).await?.ok_or_else(|| {
            SurcoError::Invalid("ese link no existe o se dejó de compartir".into())
        })?;
        let source = if follow {
            share::FOLLOWED_SOURCE
        } else {
            OWN_SOURCE
        };
        let (playlist, seeded) = self.store()?.save_shared(&shared, source)?;
        self.resolver.seed(seeded);
        let stored = StoredPlaylist {
            playlist,
            source: source.to_owned(),
        };
        Ok(ImportResult {
            playlist: self.summary(&stored),
            warnings: Vec::new(),
        })
    }

    /// Una playlist que se sigue pasa a ser copia propia (deja de
    /// actualizarse y se puede editar).
    pub fn keep_copy(&self, id: String) -> Result<()> {
        Ok(self.store()?.keep_copy(&id)?)
    }

    /// Trae de nuevo las playlists que se siguen (al abrir la app). Sin
    /// internet no cambia nada.
    pub async fn refresh_followed(&self) -> Result<FollowRefresh> {
        let codes = self.store()?.followed_codes()?;
        let mut out = FollowRefresh {
            changed: false,
            gone: Vec::new(),
        };
        let client = client();
        for code in codes {
            let fetched = match share::fetch(&client, &code).await {
                Ok(f) => f,
                Err(e) => {
                    tracing::warn!(error = %e, %code, "traer playlist seguida");
                    continue;
                }
            };
            match self.store()?.apply_followed(&code, fetched.as_ref())? {
                share::Followed::Unchanged => {}
                share::Followed::Updated(seeded) => {
                    self.resolver.seed(seeded);
                    out.changed = true;
                }
                share::Followed::Gone(name) => {
                    out.changed = true;
                    out.gone.push(name);
                }
            }
        }
        Ok(out)
    }
}

impl Core {
    /// Vuelve a subir las playlists compartidas que cambiaron y deja de
    /// compartir las borradas. Va después de cada sincronización (los
    /// cambios de otros equipos de la cuenta también cuentan).
    pub(crate) async fn reshare_changed(&self, session: &mut surco_sync::Session) {
        let plan = match self.store().and_then(|s| Ok(s.reshare_plan()?)) {
            Ok(p) if !p.is_empty() => p,
            Ok(_) => return,
            Err(e) => {
                tracing::warn!(error = %e, "ver playlists compartidas");
                return;
            }
        };
        let (uploaded, removed, err) = share::reshare(&client(), session, &plan).await;
        if let Ok(store) = self.store() {
            for (id, code, hash) in &uploaded {
                let _ = store.remember_shared(id, code, hash);
            }
            for id in &removed {
                let _ = store.forget_shared(id);
            }
        }
        if let Some(e) = err {
            tracing::warn!(error = %e, "volver a subir playlists compartidas");
        }
    }
}
