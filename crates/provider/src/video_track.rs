//! Canciones armadas a partir de videos de YouTube (radio, búsqueda,
//! playlists de YouTube). Lo usan la PC y el teléfono, así el mismo video
//! da la misma canción (y la misma clave) en los dos.

use surco_core::Track;

use crate::SearchResult;

/// Canción a partir de un video: "Artista - Título (Official Video)" →
/// título y artista limpios; si no hay guion, el artista es el canal.
pub fn track_from(r: &SearchResult) -> Track {
    let (artist, title) = split_title(&r.title, r.channel.as_deref());
    Track {
        title,
        artists: vec![artist],
        album: None,
        duration_ms: r.duration.map(|d| d.as_millis() as u64).unwrap_or(0),
        isrc: None,
        // Clave estable y única por video (ver `cache_key`).
        spotify_id: Some(format!("yt:{}", r.id)),
    }
}

/// Palabras de los paréntesis que no son parte del nombre de la canción.
const NOISE: &[&str] = &[
    "official",
    "oficial",
    "video",
    "vídeo",
    "audio",
    "lyric",
    "letra",
    "visualizer",
    "visualiser",
    "4k",
    "hd",
    "hq",
    "remaster",
    "mv",
    "clip",
];

pub fn split_title(raw: &str, channel: Option<&str>) -> (String, String) {
    let cleaned = strip_noise(raw);
    let dash = [" - ", " – ", " — "]
        .iter()
        .find_map(|sep| cleaned.split_once(sep));
    match dash {
        Some((a, t)) if !a.trim().is_empty() && !t.trim().is_empty() => {
            (a.trim().to_owned(), t.trim().to_owned())
        }
        _ => (
            channel.map(clean_channel).unwrap_or_default(),
            cleaned.trim().to_owned(),
        ),
    }
}

/// Saca los `(…)` y `[…]` que solo dicen "Official Video", "4K", etc.
fn strip_noise(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find(['(', '[']) {
        let close = if rest[start..].starts_with('(') {
            ')'
        } else {
            ']'
        };
        let Some(len) = rest[start..].find(close) else {
            break;
        };
        let inner = rest[start + 1..start + len].to_lowercase();
        out.push_str(&rest[..start]);
        if !NOISE.iter().any(|w| inner.contains(w)) {
            out.push_str(&rest[start..=start + len]);
        }
        rest = &rest[start + len + 1..];
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn clean_channel(c: &str) -> String {
    let mut c = c.trim();
    for suffix in [" - Topic", "VEVO", " (official)", " Official"] {
        if let Some(s) = c.strip_suffix(suffix) {
            c = s.trim();
        }
    }
    c.to_owned()
}

/// Si es un link a una playlist de YouTube o YouTube Music, su ID (`list=`).
pub fn youtube_playlist_id(input: &str) -> Option<String> {
    let s = input.trim();
    let rest = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
        .unwrap_or(s);
    let host = rest.split(['/', '?']).next()?.to_ascii_lowercase();
    let host_ok = host == "youtu.be" || host == "youtube.com" || host.ends_with(".youtube.com");
    if !host_ok {
        return None;
    }
    let query = s.split_once('?')?.1;
    query
        .split(['&', '#'])
        .find_map(|kv| kv.strip_prefix("list="))
        .filter(|id| {
            !id.is_empty()
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
        .map(str::to_owned)
}

/// Si es un link a un video de YouTube o YouTube Music, su ID
/// (`watch?v=`, `youtu.be/`, `shorts/`, `live/`, `embed/`).
pub fn youtube_video_id(input: &str) -> Option<String> {
    let s = input.trim();
    let rest = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
        .unwrap_or(s);
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.to_ascii_lowercase();
    let valid = |id: &str| {
        id.len() == 11
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    };
    let id = if host == "youtu.be" {
        path.split(['?', '&', '#', '/']).next()
    } else if host == "youtube.com" || host.ends_with(".youtube.com") {
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        let by_path = ["shorts/", "live/", "embed/"]
            .iter()
            .find_map(|p| path.strip_prefix(p))
            .map(|rest| rest.split(['/', '#']).next().unwrap_or(rest));
        by_path.or_else(|| query.split(['&', '#']).find_map(|kv| kv.strip_prefix("v=")))
    } else {
        None
    }?;
    valid(id).then(|| id.to_owned())
}

#[cfg(test)]
mod tests {
    #[test]
    fn video_links() {
        use super::youtube_video_id as id;
        let want = Some("hNE7OcIf7cA".to_owned());
        assert_eq!(id("https://youtu.be/hNE7OcIf7cA?si=abc"), want);
        assert_eq!(
            id("https://www.youtube.com/watch?v=hNE7OcIf7cA&list=RDx"),
            want
        );
        assert_eq!(id("music.youtube.com/watch?v=hNE7OcIf7cA"), want);
        assert_eq!(id("https://m.youtube.com/shorts/hNE7OcIf7cA"), want);
        assert_eq!(id("Arcángel - Po' encima"), None);
        assert_eq!(id("https://www.youtube.com/playlist?list=PL123"), None);
        assert_eq!(id("https://example.com/watch?v=hNE7OcIf7cA"), None);
    }

    use super::*;
    use std::time::Duration;
    #[test]
    fn splits_artist_and_title() {
        assert_eq!(
            split_title(
                "Rick Astley - Never Gonna Give You Up (Official Video) (4K Remaster)",
                Some("Rick Astley")
            ),
            ("Rick Astley".into(), "Never Gonna Give You Up".into())
        );
        assert_eq!(
            split_title("Bad Bunny - Tití Me Preguntó (Live) [Video Oficial]", None),
            ("Bad Bunny".into(), "Tití Me Preguntó (Live)".into())
        );
        assert_eq!(
            split_title("Tarzan Boy", Some("Baltimora - Topic")),
            ("Baltimora".into(), "Tarzan Boy".into())
        );
        assert_eq!(
            split_title("Hello", Some("AdeleVEVO")),
            ("Adele".into(), "Hello".into())
        );
    }

    #[test]
    fn radio_tracks_have_unique_keys() {
        let r = SearchResult {
            id: "dQw4w9WgXcQ".into(),
            title: "Rick Astley - Never Gonna Give You Up".into(),
            channel: None,
            duration: Some(Duration::from_secs(214)),
            views: None,
        };
        let t = track_from(&r);
        assert_eq!(t.spotify_id.as_deref(), Some("yt:dQw4w9WgXcQ"));
        assert_eq!(t.duration_ms, 214_000);
    }

    #[test]
    fn detects_youtube_playlist_links() {
        for (url, id) in [
            (
                "https://www.youtube.com/playlist?list=PLMoz13LLcTU-x",
                Some("PLMoz13LLcTU-x"),
            ),
            (
                "https://music.youtube.com/playlist?list=OLAK5uy_abc&si=xyz",
                Some("OLAK5uy_abc"),
            ),
            (
                "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=RDdQw4w9WgXcQ",
                Some("RDdQw4w9WgXcQ"),
            ),
            ("https://www.youtube.com/watch?v=dQw4w9WgXcQ", None),
            (
                "https://open.spotify.com/playlist/37i9dQZF1DX4UtSsGT1Sbe",
                None,
            ),
            ("https://evil.com/?list=x&youtube.com/", None),
        ] {
            assert_eq!(youtube_playlist_id(url).as_deref(), id, "{url}");
        }
    }
}
