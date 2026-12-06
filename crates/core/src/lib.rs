//! Modelos y tipos compartidos por todos los crates de Surco.
//!
//! Este crate no hace I/O: solo define datos y contratos.

pub mod errors;

use serde::{Deserialize, Serialize};

/// Una canción tal como la describe la fuente de la playlist (Spotify, CSV…).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Track {
    pub title: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub duration_ms: u64,
    pub isrc: Option<String>,
    /// ID de Spotify, si la canción viene de Spotify.
    pub spotify_id: Option<String>,
}

impl Track {
    /// Artista principal (el primero), o cadena vacía si no hay.
    pub fn main_artist(&self) -> &str {
        self.artists.first().map(String::as_str).unwrap_or_default()
    }

    /// ¿La canción coincide con lo buscado dentro de una playlist? Busca en
    /// título, artistas y álbum, sin distinguir mayúsculas ni tildes; cada
    /// palabra tiene que aparecer en algún lado. Vacío coincide con todo.
    /// La usan la PC, Android y iPhone, así buscan igual.
    pub fn matches(&self, query: &str) -> bool {
        song_matches(&self.title, &self.artists, self.album.as_deref(), query)
    }
}

/// Lo mismo que [`Track::matches`], con los campos sueltos.
pub fn song_matches(title: &str, artists: &[String], album: Option<&str>, query: &str) -> bool {
    let q = fold(query);
    if q.trim().is_empty() {
        return true;
    }
    let hay = fold(&format!(
        "{} {} {}",
        title,
        artists.join(" "),
        album.unwrap_or("")
    ));
    q.split_whitespace().all(|w| hay.contains(w))
}

/// Cómo ordenar las canciones de una playlist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortBy {
    Title,
    Artist,
    Album,
    Duration,
    /// Dar vuelta el orden actual.
    Reverse,
}

/// Ordena canciones (sin importar mayúsculas ni tildes). Es estable: las que
/// empatan quedan como estaban.
pub fn sort_tracks(tracks: &mut [Track], by: SortBy) {
    let text = |s: &str| fold(s.trim());
    match by {
        SortBy::Title => tracks.sort_by_cached_key(|t| text(&t.title)),
        SortBy::Artist => tracks.sort_by_cached_key(|t| (text(t.main_artist()), text(&t.title))),
        SortBy::Album => tracks.sort_by_cached_key(|t| {
            (
                t.album.as_deref().map(text).unwrap_or_default(),
                text(t.main_artist()),
            )
        }),
        SortBy::Duration => tracks.sort_by_key(|t| t.duration_ms),
        SortBy::Reverse => tracks.reverse(),
    }
}

/// Mueve el elemento de `from` a `to` (las demás se corren). Índices fuera
/// de rango no hacen nada.
pub fn move_item<T>(items: &mut Vec<T>, from: usize, to: usize) {
    if from >= items.len() || to >= items.len() || from == to {
        return;
    }
    let item = items.remove(from);
    items.insert(to, item);
}

/// Minúsculas y sin tildes, para comparar sin importar cómo se escriba.
pub fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

/// Una playlist importada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Playlist {
    /// Identificador estable (ID de Spotify o hash del CSV).
    pub id: String,
    pub name: String,
    pub tracks: Vec<Track>,
}

/// Estado de la resolución Spotify -> YouTube de un elemento de la cola.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Resolution {
    #[default]
    Pending,
    Resolved {
        youtube_id: String,
        /// Puntaje 0-100 del match.
        score: u8,
    },
    Failed(String),
}

impl Resolution {
    /// Umbral por debajo del cual un match se considera dudoso.
    pub const DOUBTFUL_THRESHOLD: u8 = 60;

    pub fn is_doubtful(&self) -> bool {
        matches!(self, Resolution::Resolved { score, .. } if *score < Self::DOUBTFUL_THRESHOLD)
    }
}

/// Un elemento de la cola de reproducción.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueItem {
    pub track: Track,
    pub resolution: Resolution,
}

impl From<Track> for QueueItem {
    fn from(track: Track) -> Self {
        Self {
            track,
            resolution: Resolution::Pending,
        }
    }
}

/// Estados del reproductor.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PlayerState {
    #[default]
    Idle,
    Loading,
    Playing,
    Paused,
    Error(String),
}

/// Modo de repetición.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RepeatMode {
    #[default]
    Off,
    One,
    All,
}

/// Formatea una duración en milisegundos como `m:ss` (o `h:mm:ss`).
pub fn format_duration(ms: u64) -> String {
    let total = ms / 1000;
    let (h, m, s) = (total / 3600, (total / 60) % 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(title: &str, artist: &str, secs: u64) -> Track {
        Track {
            title: title.into(),
            artists: vec![artist.into()],
            album: None,
            duration_ms: secs * 1000,
            isrc: None,
            spotify_id: None,
        }
    }

    #[test]
    fn sorts_and_moves_tracks() {
        let mut v = vec![
            t("Ébano", "Zeta", 200),
            t("abril", "Beta", 100),
            t("Casa", "beta", 300),
        ];
        sort_tracks(&mut v, SortBy::Title);
        let titles: Vec<_> = v.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, ["abril", "Casa", "Ébano"]);
        sort_tracks(&mut v, SortBy::Artist);
        assert_eq!(v[0].title, "abril");
        assert_eq!(v[2].artists[0], "Zeta");
        sort_tracks(&mut v, SortBy::Duration);
        assert_eq!(v[0].duration_ms, 100_000);
        sort_tracks(&mut v, SortBy::Reverse);
        assert_eq!(v[0].duration_ms, 300_000);
        move_item(&mut v, 0, 2);
        assert_eq!(v[2].duration_ms, 300_000);
        move_item(&mut v, 5, 0);
        assert_eq!(v.len(), 3);
    }

    #[test]
    fn song_matches_every_word_without_accents() {
        let artists = vec!["Soda Stereo".to_string()];
        assert!(song_matches("Canción Animal", &artists, None, "cancion"));
        assert!(song_matches(
            "Canción Animal",
            &artists,
            None,
            "SODA animal"
        ));
        assert!(song_matches(
            "Persiana",
            &artists,
            Some("Señales"),
            "senales"
        ));
        assert!(!song_matches("Canción Animal", &artists, None, "cerati"));
        assert!(song_matches("Canción Animal", &artists, None, "  "));
    }

    fn track(artists: &[&str]) -> Track {
        Track {
            title: "Song".into(),
            artists: artists.iter().map(|a| a.to_string()).collect(),
            album: None,
            duration_ms: 0,
            isrc: None,
            spotify_id: None,
        }
    }

    #[test]
    fn duration_formatting() {
        assert_eq!(format_duration(0), "0:00");
        assert_eq!(format_duration(65_000), "1:05");
        assert_eq!(format_duration(3_725_999), "1:02:05");
    }

    #[test]
    fn main_artist() {
        assert_eq!(track(&["A", "B"]).main_artist(), "A");
        assert_eq!(track(&[]).main_artist(), "");
    }

    #[test]
    fn doubtful_threshold() {
        let r = |score| Resolution::Resolved {
            youtube_id: "x".into(),
            score,
        };
        assert!(r(59).is_doubtful());
        assert!(!r(60).is_doubtful());
        assert!(!Resolution::Pending.is_doubtful());
    }
}
