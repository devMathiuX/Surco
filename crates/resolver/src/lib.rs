//! Resolución Spotify -> YouTube: búsqueda con yt-dlp + scoring.
//!
//! Para cada canción se arma la query `"{artista principal} - {título limpio}"`,
//! se buscan 5 candidatos y se puntúa cada uno (0-100, ver [`score`]). Si el
//! mejor queda por debajo de [`DOUBTFUL`], se hace una segunda búsqueda
//! (`"… audio"`) y se suman sus candidatos. Los matches se cachean en memoria
//! (en disco desde la Fase 6). Como mucho [`MAX_CONCURRENT`] búsquedas a la vez.

pub use surco_core as core;

pub mod clean;
pub mod score;

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use surco_core::{Resolution, Track};
use surco_provider::YtDlp;
use tokio::sync::Semaphore;

pub use clean::{clean_title, CleanTitle};
pub use score::Breakdown;

/// Errores de este crate.
#[derive(Debug, Clone, thiserror::Error)]
pub enum Error {
    #[error("búsqueda en YouTube: {0}")]
    Search(String),
    #[error("No encontramos esta canción en YouTube")]
    NoResults,
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Por debajo de este puntaje el match es dudoso.
pub const DOUBTFUL: u8 = Resolution::DOUBTFUL_THRESHOLD;
/// Resultados por búsqueda.
pub const SEARCH_RESULTS: usize = 5;
/// Resultados de una búsqueda a mano.
pub const MANUAL_RESULTS: usize = 10;
/// Búsquedas simultáneas como máximo.
pub const MAX_CONCURRENT: usize = 3;

/// Un video candidato.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Candidate {
    pub id: String,
    pub title: String,
    pub channel: Option<String>,
    pub duration_secs: Option<f64>,
    pub views: Option<u64>,
}

/// Candidato con su puntaje.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Scored {
    pub candidate: Candidate,
    pub score: u8,
    pub breakdown: Breakdown,
}

/// Resultado de resolver una canción.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Match {
    /// Video elegido (el mejor, o el que eligió el usuario).
    pub youtube_id: String,
    pub score: u8,
    /// `true` si lo eligió el usuario a mano.
    pub manual: bool,
    /// Todos los candidatos, de mejor a peor.
    pub candidates: Vec<Scored>,
}

impl Match {
    pub fn is_doubtful(&self) -> bool {
        !self.manual && self.score < DOUBTFUL
    }

    pub fn resolution(&self) -> Resolution {
        Resolution::Resolved {
            youtube_id: self.youtube_id.clone(),
            // Lo elegido a mano cuenta como seguro.
            score: if self.manual { 100 } else { self.score },
        }
    }
}

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Algo que busca videos. En la app es yt-dlp; en los tests, un falso.
pub trait Searcher: Send + Sync {
    fn search<'a>(&'a self, query: &'a str, n: usize) -> BoxFuture<'a, Result<Vec<Candidate>>>;
}

impl Searcher for YtDlp {
    fn search<'a>(&'a self, query: &'a str, n: usize) -> BoxFuture<'a, Result<Vec<Candidate>>> {
        Box::pin(async move {
            let results = YtDlp::search(self, query, n)
                .await
                .map_err(|e| Error::Search(e.to_string()))?;
            Ok(results
                .into_iter()
                .map(|r| Candidate {
                    id: r.id,
                    title: r.title,
                    channel: r.channel,
                    duration_secs: r.duration.map(|d: Duration| d.as_secs_f64()),
                    views: r.views,
                })
                .collect())
        })
    }
}

/// Query de búsqueda: `"{artista principal} - {título limpio}"`.
pub fn build_query(track: &Track) -> String {
    let clean = clean_title(&track.title);
    match track.main_artist() {
        "" => clean.title,
        artist => format!("{artist} - {}", clean.title),
    }
}

/// Otras búsquedas para cuando la principal no trae nada (YouTube a veces
/// esconde todos los resultados de una búsqueda detrás de "confirmá tu
/// edad"): título con los invitados, el título tal cual y el título solo.
pub fn fallback_queries(track: &Track) -> Vec<String> {
    let clean = clean_title(&track.title);
    let mut others: Vec<&str> = track.artists.iter().skip(1).map(String::as_str).collect();
    for f in &clean.featured {
        if !others.iter().any(|o| o.eq_ignore_ascii_case(f)) {
            others.push(f);
        }
    }
    let mut out = Vec::new();
    if !others.is_empty() {
        out.push(format!("{} {}", clean.title, others.join(" ")));
    }
    out.push(track.title.trim().to_owned());
    out.push(clean.title.clone());
    let main = build_query(track);
    let mut seen = vec![main];
    out.retain(|q| {
        let fresh = !q.is_empty() && !seen.contains(q);
        seen.push(q.clone());
        fresh
    });
    out
}

/// Query para buscar a mano (lo que aparece escrito al elegir el video):
/// título limpio y todos los artistas.
pub fn manual_query(track: &Track) -> String {
    let clean = clean_title(&track.title);
    if track.artists.is_empty() {
        clean.title
    } else {
        format!("{} {}", clean.title, track.artists.join(" "))
    }
}

/// Clave de caché: el ID de Spotify, o artista|título|duración.
pub fn cache_key(track: &Track) -> String {
    track.spotify_id.clone().unwrap_or_else(|| {
        format!(
            "{}|{}|{}",
            track.main_artist().to_lowercase(),
            track.title.to_lowercase(),
            track.duration_ms / 1000
        )
    })
}

/// Puntúa y ordena candidatos (mejor primero; a igual puntaje, más vistas).
pub fn rank(track: &Track, candidates: Vec<Candidate>) -> Vec<Scored> {
    let clean = clean_title(&track.title);
    let mut scored: Vec<Scored> = candidates
        .into_iter()
        .map(|c| {
            let breakdown = score::score(track, &clean, &c);
            Scored {
                score: breakdown.total(),
                breakdown,
                candidate: c,
            }
        })
        .collect();
    scored.sort_by(|a, b| {
        b.score.cmp(&a.score).then(
            b.candidate
                .views
                .unwrap_or(0)
                .cmp(&a.candidate.views.unwrap_or(0)),
        )
    });
    scored
}

/// Resolver con caché en memoria y límite de concurrencia.
pub struct Resolver {
    searcher: Arc<dyn Searcher>,
    cache: Mutex<HashMap<String, Match>>,
    limit: Semaphore,
}

impl std::fmt::Debug for Resolver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Resolver").finish_non_exhaustive()
    }
}

impl Resolver {
    pub fn new(searcher: Arc<dyn Searcher>) -> Self {
        Self {
            searcher,
            cache: Mutex::new(HashMap::new()),
            limit: Semaphore::new(MAX_CONCURRENT),
        }
    }

    /// Carga matches guardados (de la base de datos) en la caché en memoria.
    pub fn seed(&self, matches: impl IntoIterator<Item = (String, Match)>) {
        if let Ok(mut cache) = self.cache.lock() {
            cache.extend(matches);
        }
    }

    /// Match cacheado, si hay.
    pub fn cached(&self, track: &Track) -> Option<Match> {
        self.cache.lock().ok()?.get(&cache_key(track)).cloned()
    }

    /// Resuelve una canción (o devuelve el match cacheado).
    pub async fn resolve(&self, track: &Track) -> Result<Match> {
        if let Some(m) = self.cached(track) {
            return Ok(m);
        }
        let _permit = self
            .limit
            .acquire()
            .await
            .map_err(|e| Error::Search(e.to_string()))?;
        // Otra tarea pudo resolverla mientras esperábamos.
        if let Some(m) = self.cached(track) {
            return Ok(m);
        }

        let ranked = self.search_ranked(track).await?;
        let best = ranked.first().ok_or(Error::NoResults)?;
        let m = Match {
            youtube_id: best.candidate.id.clone(),
            score: best.score,
            manual: false,
            candidates: ranked,
        };
        tracing::info!(title = %track.title, id = %m.youtube_id, score = m.score, "canción resuelta");
        if let Ok(mut cache) = self.cache.lock() {
            cache.insert(cache_key(track), m.clone());
        }
        Ok(m)
    }

    /// Busca y ordena los candidatos de una canción (sin tocar la caché).
    async fn search_ranked(&self, track: &Track) -> Result<Vec<Scored>> {
        let query = build_query(track);
        let mut candidates = match self.searcher.search(&query, SEARCH_RESULTS).await {
            Ok(c) => c,
            // YouTube a veces corta una búsqueda (403/429 sueltos): un reintento.
            Err(e) => {
                tracing::debug!(error = %e, "falló la búsqueda, reintento");
                tokio::time::sleep(std::time::Duration::from_millis(800)).await;
                self.searcher.search(&query, SEARCH_RESULTS).await?
            }
        };
        if candidates.is_empty() {
            for alt in fallback_queries(track) {
                tracing::debug!(%alt, "la búsqueda no trajo nada, pruebo con otras palabras");
                if let Ok(found) = self.searcher.search(&alt, SEARCH_RESULTS).await {
                    if !found.is_empty() {
                        candidates = found;
                        break;
                    }
                }
            }
        }
        let mut ranked = rank(track, candidates.clone());

        if ranked.first().is_none_or(|b| b.score < DOUBTFUL) {
            // Segunda vuelta: suele traer el "Topic" o un "Official Audio".
            let retry = format!("{query} audio");
            tracing::debug!(%retry, "match dudoso, busco de nuevo");
            if let Ok(more) = self.searcher.search(&retry, SEARCH_RESULTS).await {
                for c in more {
                    if !candidates.iter().any(|x| x.id == c.id) {
                        candidates.push(c);
                    }
                }
                ranked = rank(track, candidates);
            }
        }

        Ok(ranked)
    }

    /// Vuelve a buscar los candidatos de una canción para poder elegir otro
    /// video, sin cambiar el elegido. Sirve para las que llegaron sin
    /// candidatos (de la radio, de una playlist compartida, agregadas desde
    /// una recomendación).
    pub async fn research(&self, track: &Track) -> Result<Match> {
        let _permit = self
            .limit
            .acquire()
            .await
            .map_err(|e| Error::Search(e.to_string()))?;
        let mut ranked = self.search_ranked(track).await?;
        let m = match self.cached(track) {
            Some(mut m) => {
                // El elegido queda primero aunque no haya salido en la búsqueda.
                if let Some(i) = ranked.iter().position(|c| c.candidate.id == m.youtube_id) {
                    let current = ranked.remove(i);
                    ranked.insert(0, current);
                } else if let Some(current) =
                    m.candidates.iter().find(|c| c.candidate.id == m.youtube_id)
                {
                    ranked.insert(0, current.clone());
                }
                m.candidates = ranked;
                m
            }
            None => {
                let best = ranked.first().ok_or(Error::NoResults)?;
                Match {
                    youtube_id: best.candidate.id.clone(),
                    score: best.score,
                    manual: false,
                    candidates: ranked,
                }
            }
        };
        if let Ok(mut cache) = self.cache.lock() {
            cache.insert(cache_key(track), m.clone());
        }
        Ok(m)
    }

    /// Búsqueda a mano (con lo que escribió el usuario) para elegir el video
    /// de una canción. No cambia nada hasta que se elija uno.
    pub async fn search_for(&self, track: &Track, query: &str) -> Result<Vec<Scored>> {
        let _permit = self
            .limit
            .acquire()
            .await
            .map_err(|e| Error::Search(e.to_string()))?;
        let found = self.searcher.search(query.trim(), MANUAL_RESULTS).await?;
        if found.is_empty() {
            return Err(Error::NoResults);
        }
        Ok(rank(track, found))
    }

    /// El usuario eligió un video (de los candidatos, de su búsqueda o de un
    /// link). Queda como elegido a mano: no lo cambia el resolver.
    pub fn choose_candidate(&self, track: &Track, candidate: Candidate) -> Match {
        let breakdown = score::score(track, &clean_title(&track.title), &candidate);
        let scored = Scored {
            score: breakdown.total(),
            breakdown,
            candidate,
        };
        let key = cache_key(track);
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        let m = cache.entry(key).or_insert_with(|| Match {
            youtube_id: String::new(),
            score: 0,
            manual: true,
            candidates: Vec::new(),
        });
        let score = match m
            .candidates
            .iter()
            .find(|c| c.candidate.id == scored.candidate.id)
        {
            Some(c) => c.score,
            None => {
                let score = scored.score;
                m.candidates.insert(0, scored.clone());
                score
            }
        };
        m.youtube_id = scored.candidate.id;
        m.score = score;
        m.manual = true;
        m.clone()
    }

    /// El usuario eligió otro candidato a mano.
    pub fn choose(&self, track: &Track, youtube_id: &str) -> Option<Match> {
        let mut cache = self.cache.lock().ok()?;
        let m = cache.get_mut(&cache_key(track))?;
        let chosen = m.candidates.iter().find(|c| c.candidate.id == youtube_id)?;
        m.score = chosen.score;
        m.youtube_id = youtube_id.to_owned();
        m.manual = true;
        Some(m.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn track(title: &str, artist: &str, secs: u64, id: &str) -> Track {
        Track {
            title: title.into(),
            artists: vec![artist.into()],
            album: None,
            duration_ms: secs * 1000,
            isrc: None,
            spotify_id: Some(id.into()),
        }
    }

    fn cand(id: &str, title: &str, channel: &str, secs: f64) -> Candidate {
        Candidate {
            id: id.into(),
            title: title.into(),
            channel: Some(channel.into()),
            duration_secs: Some(secs),
            views: None,
        }
    }

    /// Buscador falso: primera búsqueda solo trae basura; la de "audio" trae el bueno.
    struct Fake {
        calls: AtomicUsize,
        running: AtomicUsize,
        max_running: AtomicUsize,
    }

    impl Searcher for Fake {
        fn search<'a>(&'a self, query: &'a str, _: usize) -> BoxFuture<'a, Result<Vec<Candidate>>> {
            Box::pin(async move {
                self.calls.fetch_add(1, Ordering::SeqCst);
                let now = self.running.fetch_add(1, Ordering::SeqCst) + 1;
                self.max_running.fetch_max(now, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(30)).await;
                self.running.fetch_sub(1, Ordering::SeqCst);
                if query.ends_with(" audio") {
                    return Ok(vec![cand("good", "Song", "Artist - Topic", 200.0)]);
                }
                Ok(vec![
                    cand("live", "Artist - Song (Live)", "Fan", 260.0),
                    cand("cover", "Song (cover)", "Someone", 200.0),
                ])
            })
        }
    }

    fn fake() -> Arc<Fake> {
        Arc::new(Fake {
            calls: AtomicUsize::new(0),
            running: AtomicUsize::new(0),
            max_running: AtomicUsize::new(0),
        })
    }

    #[test]
    fn query_uses_clean_title() {
        let t = track("Under Pressure - Remastered 2011", "Queen", 248, "x");
        assert_eq!(build_query(&t), "Queen - Under Pressure");
        let t = track("Bad Guy (feat. Justin Bieber)", "Billie Eilish", 194, "x");
        assert_eq!(build_query(&t), "Billie Eilish - Bad Guy");
    }

    #[tokio::test]
    async fn retries_when_doubtful_and_caches() {
        let f = fake();
        let r = Resolver::new(f.clone());
        let t = track("Song", "Artist", 200, "abc");
        let m = r.resolve(&t).await.unwrap();
        assert_eq!(m.youtube_id, "good");
        assert!(!m.is_doubtful());
        assert_eq!(m.candidates.len(), 3);
        assert_eq!(f.calls.load(Ordering::SeqCst), 2);
        // Segunda vez: desde la caché, sin buscar.
        r.resolve(&t).await.unwrap();
        assert_eq!(f.calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn limits_concurrency() {
        let f = fake();
        let r = Arc::new(Resolver::new(f.clone()));
        let jobs: Vec<_> = (0..8)
            .map(|i| {
                let r = r.clone();
                tokio::spawn(async move {
                    r.resolve(&track("Song", "Artist", 200, &format!("id{i}")))
                        .await
                })
            })
            .collect();
        for j in jobs {
            j.await.unwrap().unwrap();
        }
        assert!(f.max_running.load(Ordering::SeqCst) <= MAX_CONCURRENT);
    }

    #[tokio::test]
    async fn manual_choice() {
        let r = Resolver::new(fake());
        let t = track("Song", "Artist", 200, "abc");
        r.resolve(&t).await.unwrap();
        let m = r.choose(&t, "cover").unwrap();
        assert_eq!(m.youtube_id, "cover");
        assert!(m.manual && !m.is_doubtful());
        assert!(r.choose(&t, "nope").is_none());
        assert_eq!(r.cached(&t).unwrap().youtube_id, "cover");
    }

    #[test]
    fn fallback_queries_use_guests() {
        let mut t = track("Po' encima (feat. Bryant Myers)", "Arcángel", 211, "x");
        assert_eq!(
            fallback_queries(&t),
            [
                "Po' encima Bryant Myers",
                "Po' encima (feat. Bryant Myers)",
                "Po' encima"
            ]
        );
        t.artists.push("Bryant Myers".into());
        assert_eq!(fallback_queries(&t)[0], "Po' encima Bryant Myers");
        assert_eq!(manual_query(&t), "Po' encima Arcángel Bryant Myers");
    }

    /// Buscador que no trae nada con el artista principal (como YouTube con
    /// "Arcángel - Po' encima", que pide confirmar la edad).
    struct Gated;

    impl Searcher for Gated {
        fn search<'a>(&'a self, query: &'a str, _: usize) -> BoxFuture<'a, Result<Vec<Candidate>>> {
            Box::pin(async move {
                if query.contains("Arcángel") {
                    return Ok(Vec::new());
                }
                Ok(vec![cand(
                    "po",
                    "Arcángel, Bryant Myers - Po' Encima",
                    "Arcangel",
                    211.0,
                )])
            })
        }
    }

    #[tokio::test]
    async fn empty_search_tries_other_words() {
        let r = Resolver::new(Arc::new(Gated));
        let t = track("Po' encima (feat. Bryant Myers)", "Arcángel", 211, "x");
        assert_eq!(r.resolve(&t).await.unwrap().youtube_id, "po");
    }

    #[tokio::test]
    async fn manual_pick_without_match() {
        let r = Resolver::new(Arc::new(Gated));
        let t = track("Algo", "Arcángel", 200, "y");
        let m = r.choose_candidate(&t, cand("link", "Algo (video)", "Alguien", 200.0));
        assert!(m.manual && !m.is_doubtful());
        assert_eq!(m.youtube_id, "link");
        assert_eq!(r.cached(&t).unwrap().youtube_id, "link");
        // Uno que ya era candidato conserva su puntaje.
        let m = r.choose_candidate(&t, cand("link", "Algo (video)", "Alguien", 200.0));
        assert_eq!(m.candidates.len(), 1);
    }

    #[tokio::test]
    async fn research_fills_candidates_and_keeps_the_choice() {
        let r = Resolver::new(fake());
        let t = track("Song", "Artist", 200, "abc");
        // Llegó sin candidatos (por ejemplo, de una playlist compartida).
        r.seed([(
            cache_key(&t),
            Match {
                youtube_id: "shared".into(),
                score: 90,
                manual: false,
                candidates: Vec::new(),
            },
        )]);
        let m = r.research(&t).await.unwrap();
        assert_eq!(m.youtube_id, "shared");
        assert!(m.candidates.len() >= 3);
        assert!(r.choose(&t, "good").is_some());
    }
}
