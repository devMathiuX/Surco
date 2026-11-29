//! Núcleo de Surco para el teléfono.
//!
//! La app de Android (Kotlin) llama a estas funciones a través de los
//! enlaces que genera UniFFI. Acá no hay interfaz ni reproducción: el
//! audio lo reproduce Media3 en Android con la URL que devuelve
//! [`Core::stream`]. Tampoco hay yt-dlp: todo va por InnerTube directo.
//!
//! Se reusan los mismos crates que la versión de escritorio (Spotify,
//! resolver, base de datos), con el mismo esquema de SQLite, así la
//! sincronización con la PC trabaja sobre los mismos datos.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use surco_core::{Playlist, Track};
use surco_provider::{innertube, HttpClient, StreamInfo, STREAM_URL_TTL};
use surco_resolver::{cache_key, BoxFuture, Candidate, Match, Resolver, Searcher};
use surco_storage::Store;

mod account;
mod library;

pub use account::SyncSummary;
pub use library::{Home, PlayedSong, FAV_ID, OWN_SOURCE};

uniffi::setup_scaffolding!();

/// Nombre del archivo de la base de datos dentro de la carpeta de datos.
const DB_FILE: &str = "surco.db";

/// Resultados de búsqueda como máximo.
const MAX_RESULTS: u32 = 20;

/// Errores que ve Kotlin (como excepción con el mensaje).
#[derive(Debug, thiserror::Error, uniffi::Error)]
#[uniffi(flat_error)]
pub enum SurcoError {
    /// Lo que pidió el usuario no sirve (link inválido, playlist inexistente…).
    #[error("{0}")]
    Invalid(String),
    /// Falló la red o YouTube/Spotify contestaron mal.
    #[error("{0}")]
    Network(String),
    /// Falló la base de datos.
    #[error("{0}")]
    Storage(String),
    /// La sesión de la cuenta venció: hay que volver a entrar.
    #[error("{0}")]
    SignedOut(String),
    /// El proyecto de Supabase está en pausa (una semana sin uso).
    #[error("{0}")]
    Paused(String),
}

impl From<surco_storage::Error> for SurcoError {
    fn from(e: surco_storage::Error) -> Self {
        Self::Storage(e.to_string())
    }
}

/// El error con sus causas ("error sending request: …: invalid peer
/// certificate"): reqwest solo muestra la primera, que no dice nada.
pub(crate) fn chain(e: &dyn std::error::Error) -> String {
    let mut out = e.to_string();
    let mut source = e.source();
    while let Some(s) = source {
        let text = s.to_string();
        if !out.contains(&text) {
            out.push_str(": ");
            out.push_str(&text);
        }
        source = s.source();
    }
    out
}

impl From<surco_provider::Error> for SurcoError {
    fn from(e: surco_provider::Error) -> Self {
        Self::Network(chain(&e))
    }
}

impl From<surco_resolver::Error> for SurcoError {
    fn from(e: surco_resolver::Error) -> Self {
        Self::Network(chain(&e))
    }
}

impl From<surco_spotify::Error> for SurcoError {
    fn from(e: surco_spotify::Error) -> Self {
        match e {
            surco_spotify::Error::InvalidLink => Self::Invalid(e.to_string()),
            other => Self::Network(chain(&other)),
        }
    }
}

type Result<T, E = SurcoError> = std::result::Result<T, E>;

/// Una canción.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Song {
    pub title: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub duration_ms: u64,
    pub isrc: Option<String>,
    pub spotify_id: Option<String>,
}

impl From<Track> for Song {
    fn from(t: Track) -> Self {
        Self {
            title: t.title,
            artists: t.artists,
            album: t.album,
            duration_ms: t.duration_ms,
            isrc: t.isrc,
            spotify_id: t.spotify_id,
        }
    }
}

impl From<Song> for Track {
    fn from(s: Song) -> Self {
        Self {
            title: s.title,
            artists: s.artists,
            album: s.album,
            duration_ms: s.duration_ms,
            isrc: s.isrc,
            spotify_id: s.spotify_id,
        }
    }
}

/// Una playlist en la biblioteca, sin sus canciones.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PlaylistSummary {
    pub id: String,
    pub name: String,
    pub track_count: u32,
    /// Cómo se importó (`webplayer`, `embed`, `csv`, `own`…).
    pub source: String,
}

/// Una playlist con sus canciones.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PlaylistDetail {
    pub id: String,
    pub name: String,
    pub songs: Vec<Song>,
    /// Video ya elegido de cada canción (para la portada), si se sabe.
    pub videos: Vec<Option<String>>,
    /// Es propia (o favoritas): se le pueden sacar canciones.
    pub editable: bool,
}

impl From<Playlist> for PlaylistDetail {
    fn from(p: Playlist) -> Self {
        Self {
            id: p.id,
            name: p.name,
            videos: vec![None; p.tracks.len()],
            songs: p.tracks.into_iter().map(Song::from).collect(),
            editable: false,
        }
    }
}

/// Resultado de importar una playlist.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ImportResult {
    pub playlist: PlaylistSummary,
    /// Avisos para mostrar (por ejemplo, playlist recortada).
    pub warnings: Vec<String>,
}

/// Un video de YouTube.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Video {
    pub id: String,
    pub title: String,
    pub channel: Option<String>,
    pub duration_secs: Option<u64>,
    pub views: Option<u64>,
}

/// Video elegido para una canción.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Resolved {
    pub youtube_id: String,
    /// Puntaje 0-100.
    pub score: u8,
    /// Lo eligió el usuario a mano.
    pub manual: bool,
    /// El match es dudoso: conviene ofrecer cambiar el video.
    pub doubtful: bool,
    /// Los otros candidatos, de mejor a peor.
    pub candidates: Vec<Video>,
}

impl From<Match> for Resolved {
    fn from(m: Match) -> Self {
        Self {
            doubtful: m.is_doubtful(),
            youtube_id: m.youtube_id,
            score: m.score,
            manual: m.manual,
            candidates: m
                .candidates
                .into_iter()
                .map(|s| Video {
                    id: s.candidate.id,
                    title: s.candidate.title,
                    channel: s.candidate.channel,
                    duration_secs: s.candidate.duration_secs.map(|d| d.round() as u64),
                    views: s.candidate.views,
                })
                .collect(),
        }
    }
}

/// Lo que necesita el reproductor para bajar el audio.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Stream {
    pub url: String,
    /// Hay que mandar este `User-Agent` al pedir la URL, o YouTube da 403.
    pub user_agent: Option<String>,
    /// Tipo MIME del contenedor (`audio/mp4`).
    pub mime: String,
    pub duration_secs: Option<u64>,
    /// Segundos que le quedan a la URL antes de vencer.
    pub expires_in_secs: u64,
}

/// Busca con InnerTube directo, sin yt-dlp. A diferencia de la PC, no se
/// apaga tras varios fallos: en el teléfono no hay a qué volver.
struct DirectSearcher;

impl Searcher for DirectSearcher {
    fn search<'a>(
        &'a self,
        query: &'a str,
        n: usize,
    ) -> BoxFuture<'a, surco_resolver::Result<Vec<Candidate>>> {
        Box::pin(async move {
            let found = innertube::search(query, n)
                .await
                .map_err(|e| surco_resolver::Error::Search(chain(&e)))?;
            Ok(found
                .into_iter()
                .map(|r| Candidate {
                    id: r.id,
                    title: r.title,
                    channel: r.channel,
                    duration_secs: r.duration.map(|d| d.as_secs_f64()),
                    views: r.views,
                })
                .collect())
        })
    }
}

/// El núcleo: uno por proceso, lo crea la app al arrancar.
#[derive(uniffi::Object)]
pub struct Core {
    /// Carpeta de datos privada de la app.
    dir: PathBuf,
    store: Mutex<Store>,
    /// Hay una vuelta de sincronización en curso.
    syncing: std::sync::atomic::AtomicBool,
    resolver: Resolver,
    http: reqwest::Client,
    /// Cliente por IPv4 para pedir la URL del audio (queda atada a la IP).
    stream_http: HttpClient,
    urls: Mutex<HashMap<String, (StreamInfo, Instant)>>,
}

impl std::fmt::Debug for Core {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Core").finish_non_exhaustive()
    }
}

impl Core {
    fn store(&self) -> Result<std::sync::MutexGuard<'_, Store>> {
        self.store
            .lock()
            .map_err(|_| SurcoError::Storage("base de datos bloqueada".into()))
    }

    pub(crate) fn db_path(&self) -> PathBuf {
        self.dir.join(DB_FILE)
    }

    fn cached_url(&self, video: &str) -> Option<StreamInfo> {
        let urls = self.urls.lock().ok()?;
        let (info, at) = urls.get(video)?;
        (at.elapsed() < STREAM_URL_TTL).then(|| info.clone())
    }

    /// La playlist con los videos ya elegidos de sus canciones.
    pub(crate) fn detail(&self, stored: surco_storage::StoredPlaylist) -> PlaylistDetail {
        let videos = stored
            .playlist
            .tracks
            .iter()
            .map(|t| self.resolver.cached(t).map(|m| m.youtube_id))
            .collect();
        let editable = stored.source == library::OWN_SOURCE;
        PlaylistDetail {
            videos,
            editable,
            ..stored.playlist.into()
        }
    }

    fn summary(stored: &surco_storage::StoredPlaylist) -> PlaylistSummary {
        PlaylistSummary {
            id: stored.playlist.id.clone(),
            name: stored.playlist.name.clone(),
            track_count: u32::try_from(stored.playlist.tracks.len()).unwrap_or(u32::MAX),
            source: stored.source.clone(),
        }
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Core {
    /// Abre (o crea) la base de datos en `data_dir`, la carpeta de datos
    /// privada de la app.
    #[uniffi::constructor]
    pub fn new(data_dir: String) -> Result<Arc<Self>> {
        let dir = PathBuf::from(data_dir);
        std::fs::create_dir_all(&dir).map_err(|e| SurcoError::Storage(e.to_string()))?;
        let store = Store::open(&dir.join(DB_FILE))?;
        let resolver = Resolver::new(Arc::new(DirectSearcher));
        resolver.seed(store.matches()?);
        Ok(Arc::new(Self {
            dir,
            syncing: std::sync::atomic::AtomicBool::new(false),
            store: Mutex::new(store),
            resolver,
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(20))
                .build()
                .unwrap_or_default(),
            stream_http: surco_provider::stream_client(),
            urls: Mutex::new(HashMap::new()),
        }))
    }

    /// Versión del núcleo (la misma que la de escritorio).
    pub fn version(&self) -> String {
        env!("CARGO_PKG_VERSION").to_owned()
    }

    /// Las playlists de la biblioteca, en orden.
    pub fn playlists(&self) -> Result<Vec<PlaylistSummary>> {
        Ok(self
            .store()?
            .playlists()?
            .iter()
            .map(Self::summary)
            .collect())
    }

    /// Una playlist con sus canciones.
    pub fn playlist(&self, id: String) -> Result<PlaylistDetail> {
        let stored = self
            .store()?
            .playlists()?
            .into_iter()
            .find(|p| p.playlist.id == id)
            .ok_or_else(|| SurcoError::Invalid(format!("no existe la playlist {id}")))?;
        Ok(self.detail(stored))
    }

    /// Importa una playlist de Spotify (link, URI o ID) y la guarda.
    pub async fn import_spotify(&self, link: String) -> Result<ImportResult> {
        let imported = surco_spotify::Importer::standard(self.http.clone())
            .import_link(&link)
            .await?;
        let stored = surco_storage::StoredPlaylist {
            playlist: imported.playlist,
            source: imported.source.to_owned(),
        };
        self.store()?
            .save_playlist(&stored.playlist, &stored.source)?;
        Ok(ImportResult {
            playlist: Self::summary(&stored),
            warnings: imported.warnings,
        })
    }

    /// Borra una playlist.
    pub fn delete_playlist(&self, id: String) -> Result<()> {
        Ok(self.store()?.delete_playlist(&id)?)
    }

    /// Busca videos en YouTube.
    pub async fn search_videos(&self, query: String, limit: u32) -> Result<Vec<Video>> {
        let n = limit.clamp(1, MAX_RESULTS) as usize;
        Ok(innertube::search(&query, n)
            .await?
            .into_iter()
            .map(|r| Video {
                id: r.id,
                title: r.title,
                channel: r.channel,
                duration_secs: r.duration.map(|d| d.as_secs()),
                views: r.views,
            })
            .collect())
    }

    /// Sugerencias mientras se escribe en el buscador.
    pub async fn suggestions(&self, query: String, lang: String) -> Result<Vec<String>> {
        Ok(innertube::suggestions(&query, &lang).await?)
    }

    /// Elige el video de YouTube para una canción (o usa el ya guardado).
    pub async fn resolve(&self, song: Song) -> Result<Resolved> {
        let track = Track::from(song);
        if let Some(m) = self.resolver.cached(&track) {
            return Ok(m.into());
        }
        let m = self.resolver.resolve(&track).await?;
        self.store()?.save_match(&cache_key(&track), &m)?;
        Ok(m.into())
    }

    /// El usuario eligió otro video para la canción.
    pub fn choose_video(&self, song: Song, youtube_id: String) -> Result<Resolved> {
        let track = Track::from(song);
        let m = self
            .resolver
            .choose(&track, &youtube_id)
            .ok_or_else(|| SurcoError::Invalid("ese video no es candidato".into()))?;
        self.store()?.save_match(&cache_key(&track), &m)?;
        Ok(m.into())
    }

    /// URL del audio de un video. Con `refresh` pide una nueva aunque haya
    /// una guardada (por ejemplo, después de un 403).
    pub async fn stream(&self, video_id: String, refresh: bool) -> Result<Stream> {
        if !refresh {
            if let Some(info) = self.cached_url(&video_id) {
                return Ok(to_stream(info, STREAM_URL_TTL));
            }
        }
        let info = innertube::player(&self.stream_http, &video_id).await?;
        if let Ok(mut urls) = self.urls.lock() {
            urls.insert(video_id, (info.clone(), Instant::now()));
        }
        Ok(to_stream(info, STREAM_URL_TTL))
    }

    /// Anota en el historial que empezó a sonar una canción.
    pub fn record_play(
        &self,
        song: Song,
        playlist_id: Option<String>,
        youtube_id: Option<String>,
    ) -> Result<()> {
        Ok(self.store()?.record_play(
            &Track::from(song),
            playlist_id.as_deref(),
            youtube_id.as_deref(),
        )?)
    }

    /// Un ajuste guardado (mismas claves que la PC).
    pub fn setting(&self, key: String) -> Result<Option<String>> {
        Ok(self.store()?.setting(&key)?)
    }

    pub fn set_setting(&self, key: String, value: String) -> Result<()> {
        Ok(self.store()?.set_setting(&key, &value)?)
    }
}

fn to_stream(info: StreamInfo, ttl: Duration) -> Stream {
    Stream {
        mime: match info.ext.as_str() {
            "webm" => "audio/webm".into(),
            _ => "audio/mp4".into(),
        },
        url: info.url,
        user_agent: info.user_agent,
        duration_secs: info.duration.map(|d| d.as_secs()),
        expires_in_secs: ttl.as_secs(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn song() -> Song {
        Song {
            title: "Canción".into(),
            artists: vec!["Artista".into()],
            album: None,
            duration_ms: 180_000,
            isrc: None,
            spotify_id: Some("abc".into()),
        }
    }

    #[test]
    fn opens_empty_library_and_keeps_settings() {
        let dir = std::env::temp_dir().join(format!("surco-mobile-{}", std::process::id()));
        let core = Core::new(dir.to_string_lossy().into_owned()).unwrap();
        assert!(core.playlists().unwrap().is_empty());
        core.set_setting("theme".into(), "glass".into()).unwrap();
        assert_eq!(
            core.setting("theme".into()).unwrap().as_deref(),
            Some("glass")
        );
        core.record_play(song(), None, Some("dQw4w9WgXcQ".into()))
            .unwrap();
        assert!(matches!(
            core.playlist("nada".into()),
            Err(SurcoError::Invalid(_))
        ));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn song_round_trips_to_track() {
        let s = song();
        assert_eq!(Song::from(Track::from(s.clone())), s);
    }
}

/// Prueba contra YouTube de verdad: `cargo test -p surco-mobile -- --ignored`.
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod live {
    use super::*;

    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "usa la red"]
    async fn resolves_and_gets_stream() {
        let dir = std::env::temp_dir().join(format!("surco-mobile-live-{}", std::process::id()));
        let core = Core::new(dir.to_string_lossy().into_owned()).unwrap();
        let song = Song {
            title: "Bohemian Rhapsody".into(),
            artists: vec!["Queen".into()],
            album: None,
            duration_ms: 354_000,
            isrc: None,
            spotify_id: None,
        };
        let r = core.resolve(song).await.unwrap();
        println!("video {} puntaje {}", r.youtube_id, r.score);
        match core.stream(r.youtube_id, false).await {
            Ok(s) => {
                println!("stream {} {}", s.mime, &s.url[..60.min(s.url.len())]);
                // Lo mismo que hace ExoPlayer: el primer pedazo con el User-Agent.
                let mut req = surco_provider::stream_client()
                    .get(&s.url)
                    .header("Range", "bytes=0-65535");
                if let Some(ua) = &s.user_agent {
                    req = req.header("User-Agent", ua);
                }
                match req.send().await {
                    Ok(r) => println!("descarga: HTTP {}", r.status()),
                    Err(e) => println!("descarga falló: {e}"),
                }
            }
            Err(e) => println!("stream falló (en la nube es normal): {e}"),
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
