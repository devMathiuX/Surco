//! Playlists compartidas con un link.
//!
//! Compartir sube una copia de la playlist (con el video de cada canción, si
//! ya se encontró) a la tabla `shared_playlists` de la cuenta y devuelve un
//! código corto. El link es la página web con ese código; desde ahí se abre
//! Surco con `surco://p/<código>`, o se pega el link en Importar. Leerla no
//! pide cuenta. Ver `supabase/migrations/…_shared_playlists.sql`.

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use surco_core::{Playlist, Track};
use surco_resolver::{cache_key, Match};
use surco_sync::{Client, Session};

use crate::{Result, Store};

/// Página que muestra la playlist compartida (lleva `?c=<código>`).
pub const LINK_BASE: &str = "https://devmathiux.github.io/Surco/p/";
/// Esquema con el que la página abre la app.
pub const SCHEME: &str = "surco://p/";
/// Las playlists que llegan por link se guardan con este prefijo + código:
/// abrir el mismo link otra vez la actualiza en vez de duplicarla.
pub const ID_PREFIX: &str = "compartida-";

/// Una canción compartida: la canción y el video que eligió quien compartió.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SharedTrack {
    #[serde(flatten)]
    pub track: Track,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub youtube_id: Option<String>,
}

/// Una playlist que llegó por link.
#[derive(Debug, Clone, PartialEq)]
pub struct Shared {
    pub code: String,
    pub name: String,
    pub tracks: Vec<SharedTrack>,
}

/// El link para compartir un código.
pub fn link(code: &str) -> String {
    format!("{LINK_BASE}?c={code}")
}

/// El código de un link de Surco (la página o `surco://p/…`), si lo es.
pub fn parse_code(input: &str) -> Option<String> {
    let s = input.trim();
    let rest = if let Some(r) = s.strip_prefix(SCHEME) {
        r
    } else if let Some(r) = s.strip_prefix("surco://playlist/") {
        r
    } else {
        let r = s
            .strip_prefix("https://")
            .or_else(|| s.strip_prefix("http://"))?;
        let r = r.strip_prefix("devmathiux.github.io/")?;
        let r = r
            .strip_prefix("Surco/p")
            .or_else(|| r.strip_prefix("surco/p"))?;
        let q = r.split_once('?').map(|(_, q)| q).unwrap_or("");
        q.split(['&', '#'])
            .find_map(|kv| kv.strip_prefix("c="))
            .or_else(|| r.split_once('#').map(|(_, h)| h))?
    };
    let code: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect();
    (4..=32).contains(&code.len()).then_some(code)
}

impl Store {
    /// Las canciones de la playlist con el video ya elegido de cada una.
    pub fn shared_tracks(&self, playlist: &Playlist) -> Result<Vec<SharedTrack>> {
        let mut st = self
            .conn
            .prepare("SELECT youtube_id FROM matches WHERE key = ?1")?;
        playlist
            .tracks
            .iter()
            .map(|t| {
                let youtube_id = st
                    .query_row([cache_key(t)], |r| r.get::<_, String>(0))
                    .optional()?;
                Ok(SharedTrack {
                    track: t.clone(),
                    youtube_id,
                })
            })
            .collect()
    }

    /// Guarda en la biblioteca una playlist que llegó por link, como playlist
    /// propia (se puede editar). Devuelve la playlist y los matches nuevos
    /// (ver [`Store::seed_shared`]).
    pub fn save_shared(
        &mut self,
        shared: &Shared,
        source: &str,
    ) -> Result<(Playlist, Vec<(String, Match)>)> {
        let seeded = self.seed_shared(shared)?;
        let playlist = shared.playlist();
        self.save_playlist(&playlist, source)?;
        Ok((playlist, seeded))
    }

    /// Los videos de quien compartió quedan como match de cada canción,
    /// salvo que ya hubiera uno. Devuelve los nuevos (para el buscador).
    pub fn seed_shared(&self, shared: &Shared) -> Result<Vec<(String, Match)>> {
        let mut seeded = Vec::new();
        for t in &shared.tracks {
            let Some(id) = t.youtube_id.as_deref().filter(|v| valid_video(v)) else {
                continue;
            };
            let key = cache_key(&t.track);
            let known: Option<i64> = self
                .conn
                .query_row("SELECT 1 FROM matches WHERE key = ?1", [&key], |r| r.get(0))
                .optional()?;
            if known.is_some() {
                continue;
            }
            let m = Match {
                youtube_id: id.to_owned(),
                score: 100,
                manual: false,
                candidates: Vec::new(),
            };
            self.save_match(&key, &m)?;
            seeded.push((key, m));
        }
        Ok(seeded)
    }
}

impl Shared {
    /// Cómo queda en la biblioteca.
    pub fn playlist(&self) -> Playlist {
        Playlist {
            id: format!("{ID_PREFIX}{}", self.code),
            name: self.name.clone(),
            tracks: self.tracks.iter().map(|t| t.track.clone()).collect(),
        }
    }
}

fn valid_video(id: &str) -> bool {
    id.len() == 11
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Sube (o actualiza) la playlist compartida y devuelve su código. Renueva
/// la sesión si está por vencer: hay que guardar la que queda en `session`.
pub async fn share(
    client: &Client,
    session: &mut Session,
    playlist_id: &str,
    name: &str,
    tracks: &[SharedTrack],
) -> surco_sync::Result<String> {
    if session.expiring() {
        *session = client.refresh(session).await?;
    }
    let args = json!({
        "p_playlist_id": playlist_id,
        "p_name": name,
        "p_tracks": tracks,
    });
    let v = client.call(Some(session), "share_playlist", &args).await?;
    v.as_str()
        .map(str::to_owned)
        .ok_or_else(|| surco_sync::Error::Local("la nube no devolvió el código".into()))
}

/// Trae una playlist compartida. `None` si el link no existe (o se dejó de
/// compartir).
pub async fn fetch(client: &Client, code: &str) -> surco_sync::Result<Option<Shared>> {
    let v = client
        .call(None, "shared_playlist", &json!({ "p_code": code }))
        .await?;
    if v.is_null() {
        return Ok(None);
    }
    let name = v
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let tracks = v
        .get("tracks")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|t| serde_json::from_value(t.clone()).ok())
                .collect()
        })
        .unwrap_or_default();
    Ok(Some(Shared {
        code: code.to_owned(),
        name,
        tracks,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(title: &str) -> Track {
        Track {
            title: title.into(),
            artists: vec!["Artista".into()],
            album: None,
            duration_ms: 200_000,
            isrc: None,
            spotify_id: None,
        }
    }

    #[test]
    fn parses_links() {
        let code = Some("Ab3dEf7hJk".to_owned());
        assert_eq!(parse_code(&link("Ab3dEf7hJk")), code);
        assert_eq!(parse_code(" surco://p/Ab3dEf7hJk "), code);
        assert_eq!(parse_code("surco://p/Ab3dEf7hJk/"), code);
        assert_eq!(
            parse_code("https://devmathiux.github.io/Surco/p/?x=1&c=Ab3dEf7hJk"),
            code
        );
        assert_eq!(
            parse_code("https://devmathiux.github.io/Surco/p/#Ab3dEf7hJk"),
            code
        );
        assert_eq!(parse_code("https://open.spotify.com/playlist/abc"), None);
        assert_eq!(parse_code("https://devmathiux.github.io/Surco/"), None);
        assert_eq!(parse_code("surco://p/"), None);
    }

    #[test]
    fn track_json_is_flat() {
        let t = SharedTrack {
            track: track("Uno"),
            youtube_id: Some("dQw4w9WgXcQ".into()),
        };
        let v = serde_json::to_value(&t).unwrap();
        assert_eq!(v["title"], "Uno");
        assert_eq!(v["youtube_id"], "dQw4w9WgXcQ");
        let back: SharedTrack = serde_json::from_value(v).unwrap();
        assert_eq!(back, t);
        // Sin video también se lee.
        let plain: SharedTrack =
            serde_json::from_value(serde_json::to_value(track("Dos")).unwrap()).unwrap();
        assert_eq!(plain.youtube_id, None);
    }

    #[test]
    fn round_trip_through_store() -> Result<()> {
        let mut store = Store::open_in_memory()?;
        let a = track("Uno");
        let b = track("Dos");
        let playlist = Playlist {
            id: "p".into(),
            name: "Mía".into(),
            tracks: vec![a.clone(), b.clone()],
        };
        store.save_playlist(&playlist, "propia")?;
        let m = Match {
            youtube_id: "dQw4w9WgXcQ".into(),
            score: 90,
            manual: true,
            candidates: Vec::new(),
        };
        store.save_match(&cache_key(&a), &m)?;
        let tracks = store.shared_tracks(&playlist)?;
        assert_eq!(tracks[0].youtube_id.as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(tracks[1].youtube_id, None);

        // Otro equipo, sin matches: los recibe.
        let mut other = Store::open_in_memory()?;
        let shared = Shared {
            code: "Ab3dEf7hJk".into(),
            name: "Mía".into(),
            tracks,
        };
        let (saved, seeded) = other.save_shared(&shared, "propia")?;
        assert_eq!(saved.id, "compartida-Ab3dEf7hJk");
        assert_eq!(saved.tracks, vec![a, b]);
        assert_eq!(seeded.len(), 1);
        assert!(!seeded[0].1.manual);
        assert_eq!(other.playlists()?.len(), 1);
        // Abrir el link de nuevo no duplica.
        other.save_shared(&shared, "propia")?;
        assert_eq!(other.playlists()?.len(), 1);
        Ok(())
    }
}
