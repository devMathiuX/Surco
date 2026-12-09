//! Playlists compartidas con un link.
//!
//! Compartir sube una copia de la playlist (con el video de cada canción, si
//! ya se encontró) a la tabla `shared_playlists` de la cuenta y devuelve un
//! código corto. El link es la página web con ese código; desde ahí se abre
//! Surco con `surco://p/<código>`, o se pega el link en Importar. Leerla no
//! pide cuenta. Ver `supabase/migrations/…_shared_playlists.sql`.
//!
//! Quien recibe el link elige entre guardar una copia (playlist propia,
//! fija, editable) o seguirla ([`FOLLOWED_SOURCE`]): la seguida se trae de
//! nuevo al abrir Surco con lo que cambió el dueño y no se edita a mano. Si
//! el dueño la borra o deja de compartirla, queda como copia con las últimas
//! canciones.
//!
//! Del lado de quien comparte, cada playlist compartida queda anotada en los
//! ajustes locales (`shared_out:<id>` = código y huella del contenido): al
//! sincronizar se vuelve a subir la que cambió y se deja de compartir la que
//! se borró (ver [`Store::reshare_plan`]).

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
/// Origen de una playlist que se sigue (se actualiza sola, no se edita).
pub const FOLLOWED_SOURCE: &str = "seguida";
/// Origen de una playlist propia (igual que en las apps).
const OWN_SOURCE: &str = "propia";
/// Ajuste local que anota una playlist compartida: `<código> <huella>`.
const OUT_KEY: &str = "shared_out:";

/// Una playlist compartida que cambió y hay que volver a subir.
#[derive(Debug, Clone, PartialEq)]
pub struct Upload {
    pub playlist_id: String,
    pub name: String,
    pub tracks: Vec<SharedTrack>,
    /// Huella del contenido: se anota al subirla.
    pub hash: String,
}

/// Lo que hay que hacer con las playlists compartidas desde este equipo.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ResharePlan {
    pub uploads: Vec<Upload>,
    /// Playlists borradas: se dejan de compartir.
    pub gone: Vec<String>,
}

impl ResharePlan {
    pub fn is_empty(&self) -> bool {
        self.uploads.is_empty() && self.gone.is_empty()
    }
}

/// Qué pasó al traer de nuevo una playlist seguida.
#[derive(Debug, Clone, PartialEq)]
pub enum Followed {
    /// Igual que antes.
    Unchanged,
    /// Cambió: quedó guardada. Lleva los matches nuevos (para el buscador).
    Updated(Vec<(String, Match)>),
    /// El dueño la borró o dejó de compartirla: quedó como copia propia.
    /// Lleva el nombre, para avisar.
    Gone(String),
}

/// Huella del contenido (nombre, canciones y videos). FNV-1a: estable entre
/// versiones, no hace falta que sea criptográfica.
pub fn content_hash(name: &str, tracks: &[SharedTrack]) -> String {
    let text = serde_json::to_string(&(name, tracks)).unwrap_or_default();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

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

    /// Anota que esta playlist se compartió con `code` (y con qué contenido).
    pub fn remember_shared(&self, playlist_id: &str, code: &str, hash: &str) -> Result<()> {
        self.set_setting(
            &format!("{OUT_KEY}{playlist_id}"),
            &format!("{code} {hash}"),
        )
    }

    /// El código con el que se compartió esta playlist desde acá, si se
    /// compartió.
    pub fn shared_code(&self, playlist_id: &str) -> Result<Option<String>> {
        Ok(self
            .setting(&format!("{OUT_KEY}{playlist_id}"))?
            .and_then(|v| v.split(' ').next().map(str::to_owned)))
    }

    /// Deja de anotar la playlist como compartida.
    pub fn forget_shared(&self, playlist_id: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM settings WHERE key = ?1",
            [format!("{OUT_KEY}{playlist_id}")],
        )?;
        Ok(())
    }

    /// Las playlists compartidas desde acá que cambiaron (hay que volver a
    /// subirlas) o que se borraron (hay que dejar de compartirlas).
    pub fn reshare_plan(&self) -> Result<ResharePlan> {
        let mut st = self.conn.prepare(
            r"SELECT key, value FROM settings WHERE key LIKE 'shared\_out:%' ESCAPE '\'",
        )?;
        let out = st
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if out.is_empty() {
            return Ok(ResharePlan::default());
        }
        let playlists = self.playlists()?;
        let mut plan = ResharePlan::default();
        for (key, value) in out {
            let id = &key[OUT_KEY.len()..];
            let old_hash = value.split_once(' ').map(|(_, h)| h).unwrap_or_default();
            match playlists.iter().find(|p| p.playlist.id == id) {
                Some(p) => {
                    let tracks = self.shared_tracks(&p.playlist)?;
                    let hash = content_hash(&p.playlist.name, &tracks);
                    if hash != old_hash {
                        plan.uploads.push(Upload {
                            playlist_id: id.to_owned(),
                            name: p.playlist.name.clone(),
                            tracks,
                            hash,
                        });
                    }
                }
                None => plan.gone.push(id.to_owned()),
            }
        }
        Ok(plan)
    }

    /// Los códigos de las playlists que se siguen.
    pub fn followed_codes(&self) -> Result<Vec<String>> {
        Ok(self
            .playlists()?
            .into_iter()
            .filter(|p| p.source == FOLLOWED_SOURCE)
            .filter_map(|p| p.playlist.id.strip_prefix(ID_PREFIX).map(str::to_owned))
            .collect())
    }

    /// Guarda lo que se trajo de una playlist seguida (`None`: ya no se
    /// comparte, queda como copia propia con lo último que tenía).
    pub fn apply_followed(&mut self, code: &str, fetched: Option<&Shared>) -> Result<Followed> {
        let id = format!("{ID_PREFIX}{code}");
        let Some(current) = self
            .playlists()?
            .into_iter()
            .find(|p| p.playlist.id == id && p.source == FOLLOWED_SOURCE)
        else {
            return Ok(Followed::Unchanged);
        };
        match fetched {
            None => {
                self.save_playlist(&current.playlist, OWN_SOURCE)?;
                Ok(Followed::Gone(current.playlist.name))
            }
            Some(shared) => {
                let seeded = self.seed_shared(shared)?;
                let playlist = shared.playlist();
                if playlist == current.playlist {
                    return Ok(Followed::Unchanged);
                }
                self.save_playlist(&playlist, FOLLOWED_SOURCE)?;
                Ok(Followed::Updated(seeded))
            }
        }
    }

    /// Una playlist seguida pasa a ser una copia propia (deja de
    /// actualizarse y se puede editar).
    pub fn keep_copy(&mut self, id: &str) -> Result<()> {
        if let Some(p) = self
            .playlists()?
            .into_iter()
            .find(|p| p.playlist.id == id && p.source == FOLLOWED_SOURCE)
        {
            self.save_playlist(&p.playlist, OWN_SOURCE)?;
        }
        Ok(())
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

/// Sube lo que cambió de las playlists compartidas y deja de compartir las
/// borradas. Devuelve lo que salió bien (`(id, código, huella)` subidas e
/// ids dejados de compartir) para anotarlo; corta en el primer error.
pub async fn reshare(
    client: &Client,
    session: &mut Session,
    plan: &ResharePlan,
) -> (
    Vec<(String, String, String)>,
    Vec<String>,
    Option<surco_sync::Error>,
) {
    let mut uploaded = Vec::new();
    let mut removed = Vec::new();
    for u in &plan.uploads {
        match share(client, session, &u.playlist_id, &u.name, &u.tracks).await {
            Ok(code) => uploaded.push((u.playlist_id.clone(), code, u.hash.clone())),
            Err(e) => return (uploaded, removed, Some(e)),
        }
    }
    for id in &plan.gone {
        match unshare(client, session, id).await {
            Ok(()) => removed.push(id.clone()),
            Err(e) => return (uploaded, removed, Some(e)),
        }
    }
    (uploaded, removed, None)
}

/// Deja de compartir una playlist: el link deja de andar y quienes la
/// siguen se quedan con una copia.
pub async fn unshare(
    client: &Client,
    session: &mut Session,
    playlist_id: &str,
) -> surco_sync::Result<()> {
    if session.expiring() {
        *session = client.refresh(session).await?;
    }
    client
        .call(
            Some(session),
            "unshare_playlist",
            &json!({ "p_playlist_id": playlist_id }),
        )
        .await?;
    Ok(())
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

    fn shared(tracks: &[&str]) -> Shared {
        Shared {
            code: "Ab3dEf7hJk".into(),
            name: "De otro".into(),
            tracks: tracks
                .iter()
                .map(|t| SharedTrack {
                    track: track(t),
                    youtube_id: None,
                })
                .collect(),
        }
    }

    #[test]
    fn followed_updates_and_turns_into_copy() -> Result<()> {
        let mut store = Store::open_in_memory()?;
        store.save_shared(&shared(&["Uno"]), FOLLOWED_SOURCE)?;
        assert_eq!(store.followed_codes()?, vec!["Ab3dEf7hJk".to_owned()]);
        let same = store.apply_followed("Ab3dEf7hJk", Some(&shared(&["Uno"])))?;
        assert_eq!(same, Followed::Unchanged);
        let more = store.apply_followed("Ab3dEf7hJk", Some(&shared(&["Uno", "Dos"])))?;
        assert!(matches!(more, Followed::Updated(_)));
        let p = &store.playlists()?[0];
        assert_eq!(p.playlist.tracks.len(), 2);
        assert_eq!(p.source, FOLLOWED_SOURCE);
        // El dueño la borró: queda como copia con lo último.
        let gone = store.apply_followed("Ab3dEf7hJk", None)?;
        assert_eq!(gone, Followed::Gone("De otro".into()));
        let p = &store.playlists()?[0];
        assert_eq!(p.source, "propia");
        assert_eq!(p.playlist.tracks.len(), 2);
        assert!(store.followed_codes()?.is_empty());
        Ok(())
    }

    #[test]
    fn keep_copy_stops_following() -> Result<()> {
        let mut store = Store::open_in_memory()?;
        store.save_shared(&shared(&["Uno"]), FOLLOWED_SOURCE)?;
        store.keep_copy("compartida-Ab3dEf7hJk")?;
        assert_eq!(store.playlists()?[0].source, "propia");
        Ok(())
    }

    #[test]
    fn reshare_plan_tracks_changes_and_deletes() -> Result<()> {
        let mut store = Store::open_in_memory()?;
        let mut p = Playlist {
            id: "user:1".into(),
            name: "Mía".into(),
            tracks: vec![track("Uno")],
        };
        store.save_playlist(&p, "propia")?;
        assert!(store.reshare_plan()?.is_empty());
        let tracks = store.shared_tracks(&p)?;
        store.remember_shared(&p.id, "Ab3dEf7hJk", &content_hash(&p.name, &tracks))?;
        assert_eq!(store.shared_code(&p.id)?.as_deref(), Some("Ab3dEf7hJk"));
        assert!(store.reshare_plan()?.is_empty());
        p.tracks.push(track("Dos"));
        store.save_playlist(&p, "propia")?;
        let plan = store.reshare_plan()?;
        assert_eq!(plan.uploads.len(), 1);
        assert_eq!(plan.uploads[0].tracks.len(), 2);
        store.remember_shared(&p.id, "Ab3dEf7hJk", &plan.uploads[0].hash)?;
        assert!(store.reshare_plan()?.is_empty());
        store.delete_playlist(&p.id)?;
        let plan = store.reshare_plan()?;
        assert_eq!(plan.gone, vec!["user:1".to_owned()]);
        store.forget_shared(&p.id)?;
        assert!(store.reshare_plan()?.is_empty());
        Ok(())
    }
}
