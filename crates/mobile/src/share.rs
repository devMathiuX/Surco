//! Playlists compartidas con un link (lo mismo que en la PC, ver
//! `surco_storage::share`). Compartir pide cuenta; abrir un link no.

use surco_storage::share;
use surco_storage::StoredPlaylist;

use crate::account::client;
use crate::library::OWN_SOURCE;
use crate::{Core, ImportResult, Result, SurcoError};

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
        Ok(share::link(&code?))
    }

    /// Es un link de playlist compartida de Surco (la página o
    /// `surco://p/…`).
    pub fn is_shared_link(&self, link: String) -> bool {
        share::parse_code(&link).is_some()
    }

    /// Trae la playlist de un link y la suma a la biblioteca (como playlist
    /// propia). Abrir el mismo link otra vez la actualiza.
    pub async fn open_shared(&self, link: String) -> Result<ImportResult> {
        let code = share::parse_code(&link)
            .ok_or_else(|| SurcoError::Invalid("ese no es un link de Surco".into()))?;
        let shared = share::fetch(&client(), &code).await?.ok_or_else(|| {
            SurcoError::Invalid("ese link no existe o se dejó de compartir".into())
        })?;
        let (playlist, seeded) = self.store()?.save_shared(&shared, OWN_SOURCE)?;
        self.resolver.seed(seeded);
        let stored = StoredPlaylist {
            playlist,
            source: OWN_SOURCE.to_owned(),
        };
        Ok(ImportResult {
            playlist: self.summary(&stored),
            warnings: Vec::new(),
        })
    }
}
