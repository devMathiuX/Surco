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
mod recs;
mod share;
pub use share::FollowRefresh;
mod youtube;

pub use account::SyncSummary;
pub use library::{Home, PlayedSong, FAV_ID, OWN_SOURCE};
pub use youtube::YoutubeBridge;

uniffi::setup_scaffolding!();

/// Nombre del archivo de la base de datos dentro de la carpeta de datos.
const DB_FILE: &str = "surco.db";

/// Resultados de búsqueda como máximo.
const MAX_RESULTS: u32 = 20;

/// Videos que se traen de una playlist de YouTube como máximo (como la PC).
const YOUTUBE_MAX: usize = 2000;

/// `source` de las playlists de YouTube (el mismo que pone la PC).
const YOUTUBE_SOURCE: &str = "YouTube";

/// Portadas por playlist (un mosaico de 2×2).
const COVERS: usize = 4;

/// Videos que se piden al Mix como máximo.
const MAX_MIX: u32 = 50;

/// Tope para bajar un pedazo de audio (1 MiB): con mala señal tarda, pero
/// una conexión colgada no puede dejar la canción parada para siempre.
const READ_AUDIO_TIMEOUT: Duration = Duration::from_secs(30);

/// Por qué IP sale un pedido de audio.
#[derive(Debug, Clone, Copy)]
enum Family {
    /// Solo IPv4, como yt-dlp `--force-ipv4`.
    V4,
    /// La que elija el sistema (IPv6 si hay).
    Any,
}

/// Caminos para pedir y bajar el audio, en orden: si YouTube corta la URL
/// (403) por uno, se prueba el siguiente.
const ROUTES: [(innertube::PlayerClient, Family); 4] = [
    (innertube::PlayerClient::VisionOs, Family::V4),
    (innertube::PlayerClient::VisionOs, Family::Any),
    (innertube::PlayerClient::IosProducer, Family::V4),
    (innertube::PlayerClient::IosProducer, Family::Any),
];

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

/// Qué tipo de problema hubo, para mostrar un aviso corto en vez del error
/// técnico entero. Ver [`surco_core::errors`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ErrorKind {
    /// No hay internet.
    Offline,
    /// La conexión tardó demasiado.
    Timeout,
    /// YouTube o Spotify frenaron el pedido.
    Blocked,
    /// El servidor falló.
    Server,
    /// La canción no está en YouTube (o no la encontramos): se elige el
    /// video a mano.
    NotFound,
    /// Otra cosa: si el texto es legible ([`readable_error`]) se muestra tal
    /// cual, si no un "algo falló" genérico.
    Other,
}

/// Agrupa un error (el de Surco o el del sistema) por su texto.
#[uniffi::export]
pub fn error_kind(message: &str) -> ErrorKind {
    use surco_core::errors::{classify, ErrorKind as K};
    match classify(message) {
        K::Offline => ErrorKind::Offline,
        K::Timeout => ErrorKind::Timeout,
        K::Blocked => ErrorKind::Blocked,
        K::Server => ErrorKind::Server,
        K::NotFound => ErrorKind::NotFound,
        // En el celular todavía no se puede entrar con Google: se muestra el
        // texto ("Este video tiene restricción de edad").
        K::AgeRestricted => ErrorKind::Other,
        K::Other => ErrorKind::Other,
    }
}

/// ¿El error se puede mostrar tal cual (corto y sin detalles técnicos)?
#[uniffi::export]
pub fn readable_error(message: &str) -> bool {
    surco_core::errors::is_readable(message)
}

/// Posiciones (desde 0) de las canciones que coinciden con lo buscado dentro
/// de una playlist: título, artistas y álbum, sin mayúsculas ni tildes, cada
/// palabra en algún lado. Igual que el buscador de la playlist en la PC.
#[uniffi::export]
pub fn filter_songs(songs: &[Song], query: &str) -> Vec<u32> {
    songs
        .iter()
        .enumerate()
        .filter(|(_, s)| surco_core::song_matches(&s.title, &s.artists, s.album.as_deref(), query))
        .map(|(i, _)| i as u32)
        .collect()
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
    /// Videos de las primeras canciones ya resueltas (hasta 4), para la portada.
    pub covers: Vec<String>,
}

/// Un artista (canal de YouTube) en la búsqueda.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Artist {
    pub id: String,
    pub name: String,
    /// Suscriptores, si YouTube los informa.
    pub followers: Option<u64>,
}

/// Una playlist con sus canciones.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PlaylistDetail {
    pub id: String,
    pub name: String,
    pub songs: Vec<Song>,
    /// Video ya elegido de cada canción (para la portada), si se sabe.
    pub videos: Vec<Option<String>>,
    /// Se le pueden agregar y sacar canciones (todas menos la radio y las
    /// que se siguen).
    pub editable: bool,
    /// Se sigue: se actualiza sola con lo que cambia su dueño.
    pub followed: bool,
}

impl From<Playlist> for PlaylistDetail {
    fn from(p: Playlist) -> Self {
        Self {
            id: p.id,
            name: p.name,
            videos: vec![None; p.tracks.len()],
            songs: p.tracks.into_iter().map(Song::from).collect(),
            editable: false,
            followed: false,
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

impl From<surco_provider::SearchResult> for Video {
    fn from(r: surco_provider::SearchResult) -> Self {
        Self {
            id: r.id,
            title: r.title,
            channel: r.channel,
            duration_secs: r.duration.map(|d| d.as_secs()),
            views: r.views,
        }
    }
}

impl From<Video> for surco_provider::SearchResult {
    fn from(v: Video) -> Self {
        Self {
            id: v.id,
            title: v.title,
            channel: v.channel,
            duration: v.duration_secs.map(Duration::from_secs),
            views: v.views,
        }
    }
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
    /// Cuánto más fuerte que la referencia de YouTube suena (dB), para el
    /// volumen parejo (ver [`normalize_gain`]).
    pub loudness_db: Option<f32>,
}

/// Un pedazo del audio (ver [`Core::read_audio`]).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AudioChunk {
    pub data: Vec<u8>,
    /// Largo total del archivo en bytes.
    pub total: u64,
    /// Tipo MIME del contenedor (`audio/mp4`).
    pub mime: String,
}

fn candidate_of(r: surco_provider::SearchResult) -> Candidate {
    Candidate {
        id: r.id,
        title: r.title,
        channel: r.channel,
        duration_secs: r.duration.map(|d| d.as_secs_f64()),
        views: r.views,
    }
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
            Ok(found.into_iter().map(candidate_of).collect())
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
    /// Cliente sin forzar IPv4 (plan B del audio: con datos móviles la IPv4
    /// puede salir por direcciones distintas y YouTube corta la URL).
    any_http: HttpClient,
    /// URL de cada video y el camino ([`ROUTES`]) por el que se pidió.
    urls: Mutex<HashMap<String, (StreamInfo, Instant, usize)>>,
    /// Camino con el que arranca cada video: el último que anduvo.
    route: std::sync::atomic::AtomicUsize,
    /// Un candado por video: pedidos simultáneos de la misma URL (AVPlayer
    /// pide varios rangos a la vez) esperan al primero en vez de repetirlo.
    fetching: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// Cuenta de Google para los videos con restricción de edad.
    youtube: youtube::Youtube,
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

    fn cached_url(&self, video: &str) -> Option<(StreamInfo, usize)> {
        self.cached_url_since(video, None)
    }

    /// La URL guardada (y su camino), si no venció y (con `since`) es de
    /// después de ese momento.
    fn cached_url_since(&self, video: &str, since: Option<Instant>) -> Option<(StreamInfo, usize)> {
        let urls = self.urls.lock().ok()?;
        let (info, at, route) = urls.get(video)?;
        let fresh = since.is_none_or(|t| *at >= t);
        (fresh && at.elapsed() < STREAM_URL_TTL).then(|| (info.clone(), *route))
    }

    /// La URL del audio y el camino por el que salió. Con `refresh` pide una
    /// nueva por el camino `route`; si no, sirve la guardada.
    async fn stream_by(
        &self,
        video_id: &str,
        refresh: bool,
        route: usize,
    ) -> Result<(StreamInfo, usize)> {
        if !refresh {
            if let Some(found) = self.cached_url(video_id) {
                return Ok(found);
            }
        }
        let asked = Instant::now();
        let lock = self
            .fetching
            .lock()
            .map(|mut m| m.entry(video_id.to_owned()).or_default().clone())
            .unwrap_or_default();
        let _guard = lock.lock().await;
        // Mientras se esperaba, otro pedido pudo haber traído una URL nueva.
        if let Some(found) = self.cached_url_since(video_id, refresh.then_some(asked)) {
            return Ok(found);
        }
        let route = route % ROUTES.len();
        let info = if self.youtube.is_age_gated(video_id) {
            self.logged_stream(video_id).await?
        } else {
            let http = self.route_http(route);
            match innertube::player_as(http, video_id, ROUTES[route].0).await {
                Err(surco_provider::Error::AgeRestricted(reason)) => {
                    self.youtube.mark_age_gated(video_id, &reason);
                    self.logged_stream(video_id).await?
                }
                other => other?,
            }
        };
        // Con cuenta la URL sale siempre por IPv4 (ver `logged_stream`).
        let route = if self.youtube.is_age_gated(video_id) {
            0
        } else {
            route
        };
        if let Ok(mut urls) = self.urls.lock() {
            urls.insert(video_id.to_owned(), (info.clone(), Instant::now(), route));
        }
        Ok((info, route))
    }

    /// Cliente HTTP de un camino: la URL y la descarga salen por el mismo.
    fn route_http(&self, route: usize) -> &HttpClient {
        match ROUTES[route % ROUTES.len()].1 {
            Family::V4 => &self.stream_http,
            Family::Any => &self.any_http,
        }
    }

    /// La playlist con los videos ya elegidos de sus canciones.
    pub(crate) fn detail(&self, stored: surco_storage::StoredPlaylist) -> PlaylistDetail {
        let videos = stored
            .playlist
            .tracks
            .iter()
            .map(|t| self.resolver.cached(t).map(|m| m.youtube_id))
            .collect();
        let editable = library::editable_source(&stored.source);
        let followed = stored.source == surco_storage::share::FOLLOWED_SOURCE;
        PlaylistDetail {
            videos,
            editable,
            followed,
            ..stored.playlist.into()
        }
    }

    /// Una playlist de YouTube: cada canción queda atada a su video (como
    /// en la PC, con la misma clave `yt:<video>` y el mismo ID `yt:<lista>`).
    async fn import_youtube(&self, list: &str) -> Result<ImportResult> {
        if list.starts_with("RD") {
            return Err(SurcoError::Invalid(
                "Los Mix de YouTube cambian solos y no se pueden importar.".into(),
            ));
        }
        let (title, videos) = innertube::playlist_videos(list, YOUTUBE_MAX).await?;
        if videos.is_empty() {
            return Err(SurcoError::Invalid(
                "Esa playlist de YouTube no tiene videos disponibles.".into(),
            ));
        }
        let mut matches = Vec::with_capacity(videos.len());
        let tracks: Vec<Track> = videos
            .iter()
            .map(|v| {
                let t = surco_provider::track_from(v);
                let m = Match {
                    youtube_id: v.id.clone(),
                    score: 100,
                    manual: true,
                    candidates: Vec::new(),
                };
                matches.push((cache_key(&t), m));
                t
            })
            .collect();
        let playlist = Playlist {
            id: format!("yt:{list}"),
            name: title,
            tracks,
        };
        {
            let mut store = self.store()?;
            for (key, m) in &matches {
                store.save_match(key, m)?;
            }
            store.save_playlist(&playlist, YOUTUBE_SOURCE)?;
        }
        self.resolver.seed(matches);
        let stored = surco_storage::StoredPlaylist {
            playlist,
            source: YOUTUBE_SOURCE.to_owned(),
        };
        Ok(ImportResult {
            playlist: self.summary(&stored),
            warnings: Vec::new(),
        })
    }

    pub(crate) fn summary(&self, stored: &surco_storage::StoredPlaylist) -> PlaylistSummary {
        let covers = stored
            .playlist
            .tracks
            .iter()
            .filter_map(|t| self.resolver.cached(t).map(|m| m.youtube_id))
            .take(COVERS)
            .collect();
        PlaylistSummary {
            id: stored.playlist.id.clone(),
            name: stored.playlist.name.clone(),
            track_count: u32::try_from(stored.playlist.tracks.len()).unwrap_or(u32::MAX),
            source: stored.source.clone(),
            covers,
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
            any_http: HttpClient::new(),
            urls: Mutex::new(HashMap::new()),
            route: std::sync::atomic::AtomicUsize::new(0),
            fetching: Mutex::new(HashMap::new()),
            youtube: youtube::Youtube::default(),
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
            .map(|p| self.summary(p))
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

    /// Importa una playlist de Spotify (link, URI o ID) o de YouTube /
    /// YouTube Music (link con `list=`) y la guarda.
    pub async fn import_spotify(&self, link: String) -> Result<ImportResult> {
        if surco_storage::share::parse_code(&link).is_some() {
            return self.open_shared(link, false).await;
        }
        if let Some(list) = surco_provider::youtube_playlist_id(&link) {
            return self.import_youtube(&list).await;
        }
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
            playlist: self.summary(&stored),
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

    /// Artistas (canales) que coinciden con `query`.
    pub async fn search_artists(&self, query: String, limit: u32) -> Result<Vec<Artist>> {
        let n = limit.clamp(1, MAX_RESULTS) as usize;
        Ok(innertube::search_channels(&query, n)
            .await?
            .into_iter()
            .map(|c| Artist {
                id: c.id,
                name: c.title,
                followers: c.followers,
            })
            .collect())
    }

    /// Canciones parecidas a `video_id` (el Mix de YouTube) para seguir la
    /// cola: sin el video mismo, sin los de `avoid_ids` y sin otras
    /// versiones de las canciones de `avoid_titles` (lo que ya está en la
    /// cola o ya sonó).
    pub async fn similar(
        &self,
        video_id: String,
        avoid_ids: Vec<String>,
        avoid_titles: Vec<String>,
        limit: u32,
    ) -> Result<Vec<Video>> {
        let n = limit.clamp(1, MAX_MIX) as usize;
        let list = innertube::mix(&video_id, MAX_MIX as usize).await?;
        let mut avoid_titles = avoid_titles;
        if let Some(seed) = list.iter().find(|r| r.id == video_id) {
            avoid_titles.push(seed.title.clone());
        }
        let mut avoid_ids = avoid_ids;
        avoid_ids.push(video_id);
        Ok(similar_videos(list, &avoid_ids, &avoid_titles)
            .into_iter()
            .take(n)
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

    /// Videos posibles para una canción, para elegir otro. Si llegó sin
    /// candidatos (de una playlist compartida, de una recomendada…), los busca.
    pub async fn video_options(&self, song: Song) -> Result<Resolved> {
        let track = Track::from(song);
        if let Some(m) = self
            .resolver
            .cached(&track)
            .filter(|m| m.candidates.len() > 1)
        {
            return Ok(m.into());
        }
        let m = self.resolver.research(&track).await?;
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

    /// Búsqueda armada para elegir a mano el video de una canción (título y
    /// artistas), para poner de entrada en el campo.
    pub fn manual_query(&self, song: Song) -> String {
        surco_resolver::manual_query(&Track::from(song))
    }

    /// Buscar a mano el video de una canción: con palabras, o con un link
    /// de YouTube (trae ese video solo). Vacío si no encontró nada.
    pub async fn find_videos(&self, song: Song, query: String) -> Result<Vec<Video>> {
        let track = Track::from(song);
        let scored = if let Some(id) = surco_provider::youtube_video_id(&query) {
            let candidate = match innertube::video_info(&id).await {
                Ok(r) => candidate_of(r),
                // Sin título igual sirve: lo que importa es el ID.
                Err(_) => Candidate {
                    title: format!("youtu.be/{id}"),
                    id,
                    channel: None,
                    duration_secs: None,
                    views: None,
                },
            };
            surco_resolver::rank(&track, vec![candidate])
        } else {
            match self.resolver.search_for(&track, &query).await {
                Ok(list) => list,
                Err(surco_resolver::Error::NoResults) => Vec::new(),
                Err(e) => return Err(e.into()),
            }
        };
        Ok(scored
            .into_iter()
            .map(|c| Video {
                id: c.candidate.id,
                title: c.candidate.title,
                channel: c.candidate.channel,
                duration_secs: c.candidate.duration_secs.map(|d| d as u64),
                views: c.candidate.views,
            })
            .collect())
    }

    /// El usuario eligió un video (de los candidatos, de su búsqueda o de un
    /// link): queda guardado como elegido a mano.
    pub fn use_video(&self, song: Song, video: Video) -> Result<Resolved> {
        let track = Track::from(song);
        let m = self.resolver.choose_candidate(
            &track,
            Candidate {
                id: video.id,
                title: video.title,
                channel: video.channel,
                duration_secs: video.duration_secs.map(|d| d as f64),
                views: video.views,
            },
        );
        self.store()?.save_match(&cache_key(&track), &m)?;
        Ok(m.into())
    }

    /// URL del audio de un video. Con `refresh` pide una nueva aunque haya
    /// una guardada (por ejemplo, después de un 403).
    pub async fn stream(&self, video_id: String, refresh: bool) -> Result<Stream> {
        let route = self.route.load(std::sync::atomic::Ordering::Relaxed);
        let (info, _) = self.stream_by(&video_id, refresh, route).await?;
        Ok(to_stream(info, STREAM_URL_TTL))
    }

    /// Prepara la conexión con YouTube (y su `visitorData`) para que la
    /// primera canción arranque rápido. La app la llama al abrir.
    pub async fn warm_up(&self) {
        if let Err(e) = innertube::warm_up(&self.stream_http).await {
            tracing::warn!(error = %e, "no se pudo preparar la conexión con YouTube");
        }
    }

    /// Un pedazo del audio de un video (bytes `start..start+length`).
    ///
    /// Para iOS: AVPlayer pide el audio por acá (ver ios/Surco/AudioLoader.swift),
    /// así la descarga sale por IPv4 con el mismo cliente que pidió la URL
    /// (YouTube la ata a esa IP), con su `User-Agent`, y una URL vencida
    /// (403) se renueva sola.
    pub async fn read_audio(
        &self,
        video_id: String,
        start: u64,
        length: u64,
    ) -> Result<AudioChunk> {
        use reqwest::header::{CONTENT_RANGE, RANGE, USER_AGENT};
        let end = start + length.max(1) - 1;
        let mut refresh = false;
        // Camino por el que se pide la URL nueva después de un 403.
        let mut next_route: Option<usize> = None;
        let mut forbidden = 0usize;
        let mut last = SurcoError::Network("la URL del audio sigue dando 403".into());
        for attempt in 0..(3 + ROUTES.len() * 2) {
            if attempt > 0 && !refresh {
                // Se cortó la conexión: un respiro antes de reintentar.
                tokio::time::sleep(Duration::from_millis(500 * attempt.min(4) as u64)).await;
            }
            let wanted =
                next_route.unwrap_or_else(|| self.route.load(std::sync::atomic::Ordering::Relaxed));
            let (info, route) = self.stream_by(&video_id, refresh, wanted).await?;
            let stream = to_stream(info, STREAM_URL_TTL);
            refresh = false;
            // Sin tope, una conexión que se cuelga deja a AVPlayer esperando
            // para siempre (la canción se queda parada a mitad).
            let mut request = self
                .route_http(route)
                .get(&stream.url)
                .header(RANGE, format!("bytes={start}-{end}"))
                .timeout(READ_AUDIO_TIMEOUT);
            if let Some(agent) = &stream.user_agent {
                request = request.header(USER_AGENT, agent);
            }
            let response = match request.send().await {
                Ok(r) => r,
                Err(e) => {
                    last = SurcoError::Network(chain(&e));
                    continue;
                }
            };
            let status = response.status();
            if status.as_u16() == 403 || status.as_u16() == 410 {
                // YouTube a veces da el primer pedazo y después corta la URL
                // (aunque se pida otra) para un cliente o una IP: primero
                // una URL nueva por el mismo camino, después el siguiente.
                forbidden += 1;
                refresh = true;
                let step = usize::from(forbidden.is_multiple_of(2));
                next_route = Some((route + step) % ROUTES.len());
                if forbidden >= ROUTES.len() * 2 {
                    last = SurcoError::Network(format!(
                        "la URL del audio sigue dando 403 (probé {} caminos)",
                        ROUTES.len()
                    ));
                    break;
                }
                tracing::warn!(video = %video_id, route, forbidden, "403 al bajar audio");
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
                .or_else(|| response.content_length().map(|l| start + l));
            let data = match response.bytes().await {
                Ok(d) => d.to_vec(),
                Err(e) => {
                    last = SurcoError::Network(chain(&e));
                    continue;
                }
            };
            if route != self.route.load(std::sync::atomic::Ordering::Relaxed) && forbidden > 0 {
                // El plan B anduvo: las canciones que siguen arrancan por ahí.
                tracing::warn!(video = %video_id, route, "audio por otro camino");
                self.route
                    .store(route, std::sync::atomic::Ordering::Relaxed);
            }
            return Ok(AudioChunk {
                total: total.unwrap_or(start + data.len() as u64),
                data,
                mime: stream.mime,
            });
        }
        Err(last)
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
        loudness_db: info.loudness_db,
    }
}

/// Volumen (0-1) para un audio que suena `loudness_db` por encima de la
/// referencia, con el volumen parejo prendido: lo más fuerte se baja hasta la
/// referencia, lo más bajo queda igual. El mismo cálculo que la PC.
#[uniffi::export]
pub fn normalize_gain(loudness_db: Option<f32>) -> f32 {
    match loudness_db {
        Some(db) if db.is_finite() && db > 0.0 => 10.0_f32.powf(-db.min(20.0) / 20.0),
        _ => 1.0,
    }
}

/// Los videos del Mix sin la semilla, sin repetidos y sin otras versiones
/// de una misma canción ("(Official Video)", "Letra", el artista al revés…).
fn similar_videos(
    list: Vec<surco_provider::SearchResult>,
    avoid_ids: &[String],
    avoid_titles: &[String],
) -> Vec<Video> {
    let mut seen: Vec<Vec<String>> = avoid_titles.iter().map(|t| title_parts(t)).collect();
    let mut out: Vec<Video> = Vec::new();
    for r in list {
        if avoid_ids.contains(&r.id) || out.iter().any(|v| v.id == r.id) {
            continue;
        }
        let parts = title_parts(&r.title);
        if seen.iter().any(|s| same_song(s, &parts)) {
            continue;
        }
        seen.push(parts);
        out.push(Video {
            id: r.id,
            title: r.title,
            channel: r.channel,
            duration_secs: r.duration.map(|d| d.as_secs()),
            views: r.views,
        });
    }
    out
}

/// Palabras que no cambian qué canción es.
const NOISE: [&str; 8] = [
    "letra",
    "lyrics",
    "lyric",
    "official",
    "oficial",
    "video",
    "audio",
    "visualizer",
];

/// Las partes de un título separadas por " - " ("Artista - Canción"), en
/// minúsculas, sin tildes, sin lo que va entre paréntesis o corchetes, sin
/// invitados ("ft.") ni palabras como "Letra". La última es la canción.
pub(crate) fn title_parts(title: &str) -> Vec<String> {
    let mut depth = 0i32;
    let mut plain = String::new();
    for c in title.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            _ if depth == 0 => plain.push(c),
            _ => {}
        }
    }
    plain
        .to_lowercase()
        .split(" - ")
        .map(|part| {
            let part = [" ft.", " ft ", " feat.", " feat ", ","]
                .iter()
                .fold(part, |s, sep| s.split(sep).next().unwrap_or(s));
            part.chars()
                .map(|c| match c {
                    'á' | 'à' | 'ä' => 'a',
                    'é' | 'è' | 'ë' => 'e',
                    'í' | 'ì' | 'ï' => 'i',
                    'ó' | 'ò' | 'ö' => 'o',
                    'ú' | 'ù' | 'ü' => 'u',
                    c if c.is_alphanumeric() => c,
                    _ => ' ',
                })
                .collect::<String>()
                .split_whitespace()
                .filter(|w| !NOISE.contains(w))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|p| !p.is_empty())
        .collect()
}

/// Misma canción: el nombre de una aparece como parte de la otra.
fn same_song(a: &[String], b: &[String]) -> bool {
    a.last().is_some_and(|x| b.contains(x)) || b.last().is_some_and(|x| a.contains(x))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn title_parts_ignore_versions() {
        assert_eq!(
            title_parts("Jr Torres - Un Suspiro [Official]"),
            ["jr torres", "un suspiro"]
        );
        assert_eq!(title_parts("Un Suspiró"), ["un suspiro"]);
        assert_eq!(
            title_parts("Un Suspiro Letra - Jr Torres, Ariel"),
            ["un suspiro", "jr torres"]
        );
        assert_eq!(
            title_parts("Marca Registrada Ft. Ariel Camacho - La Ruina (Video Oficial)"),
            ["marca registrada", "la ruina"]
        );
        assert!(same_song(
            &title_parts("Un Suspiro Letra - Jr Torres"),
            &title_parts("Jr Torres - Un Suspiro")
        ));
        assert!(!same_song(
            &title_parts("Ariel Camacho - La Ruina"),
            &title_parts("Ariel Camacho - Te Metiste")
        ));
    }

    #[test]
    fn similar_skips_seed_and_other_versions() {
        let r = |id: &str, title: &str| surco_provider::SearchResult {
            id: id.into(),
            title: title.into(),
            channel: None,
            duration: None,
            views: None,
        };
        let list = vec![
            r("aaaaaaaaaaa", "Jr Torres - Un Suspiro [Official]"),
            r("bbbbbbbbbbb", "Un Suspiró"),
            r("ccccccccccc", "Ariel Camacho - La Vida Ruina"),
            r("ccccccccccc", "Ariel Camacho - La Vida Ruina"),
            r("ddddddddddd", "La Vida Ruina (Letra)"),
            r("fffffffffff", "Un Suspiro Letra - Jr Torres"),
            r("eeeeeeeeeee", "Natanael Cano - Mi Bello Ángel"),
        ];
        let out = similar_videos(
            list,
            &["aaaaaaaaaaa".into()],
            &["Jr Torres - Un Suspiro [Official]".into()],
        );
        let ids: Vec<_> = out.iter().map(|v| v.id.as_str()).collect();
        assert_eq!(ids, ["ccccccccccc", "eeeeeeeeeee"]);
    }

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
    async fn similar_songs() {
        let dir = std::env::temp_dir().join(format!("surco-mobile-similar-{}", std::process::id()));
        let core = Core::new(dir.to_string_lossy().into_owned()).unwrap();
        let list = core
            .similar("dQw4w9WgXcQ".into(), vec![], vec!["Take On Me".into()], 20)
            .await
            .unwrap();
        for v in &list {
            println!("{} {} / {:?}", v.id, v.title, v.channel);
        }
        assert!(list.len() >= 5);
        assert!(list
            .iter()
            .all(|v| v.id != "dQw4w9WgXcQ" && !v.title.contains("Take On Me")));
        let r = core
            .import_spotify(
                "https://music.youtube.com/playlist?list=PLGBuKfnErZlBUh0KAYO3MvJ0bGqVZkhuG&si=x"
                    .into(),
            )
            .await
            .unwrap();
        println!(
            "{} {} {:?}",
            r.playlist.name, r.playlist.track_count, r.playlist.covers
        );
        assert!(r.playlist.track_count > 100);
        assert_eq!(
            r.playlist.covers.len(),
            4,
            "las canciones ya quedan atadas a su video"
        );
        let recs = core
            .playlist_recs(r.playlist.id.clone(), false)
            .await
            .unwrap();
        println!("recs: {recs:?}");
        assert!(recs.len() >= 5);
        assert!(core
            .add_video_to_playlist(r.playlist.id.clone(), recs[0].clone())
            .unwrap());
        let detail = core.playlist(r.playlist.id.clone()).unwrap();
        assert_eq!(
            detail.videos.last().cloned().flatten().as_deref(),
            Some(recs[0].id.as_str())
        );
        let artists = core.search_artists("jr torres".into(), 3).await.unwrap();
        println!("{artists:?}");
        assert!(!artists.is_empty());
    }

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
