//! Recomendadas al final de una playlist (como en la PC,
//! crates/app/src/playlists.rs `load_recs`/`on_recs`): canciones del Mix de
//! YouTube de algunas canciones de la playlist, sin las que ya están.

use std::collections::HashSet;

use surco_core::Track;
use surco_provider::{innertube, track_from, SearchResult};
use surco_resolver::{cache_key, Match};

use crate::library::same_song;
use crate::{Core, Result, SurcoError, Video};

/// Recomendadas que se muestran.
const RECS_SHOWN: usize = 10;
/// Videos que se piden a cada Mix.
const RECS_MIX: usize = 25;

#[uniffi::export(async_runtime = "tokio")]
impl Core {
    /// Canciones para sumar a la playlist `id`. Con `again` usa otras
    /// semillas (el botón "Otras").
    pub async fn playlist_recs(&self, id: String, again: bool) -> Result<Vec<Video>> {
        let stored = self.stored(&id)?;
        let tracks = stored.playlist.tracks;
        if tracks.is_empty() {
            return Ok(Vec::new());
        }
        let videos: Vec<String> = tracks
            .iter()
            .filter_map(|t| self.resolver.cached(t).map(|m| m.youtube_id))
            .collect();
        // Semillas: una al azar, la última y la primera ("Otras" cambia la de
        // azar). Varias, porque el Mix de algún video puede fallar.
        let r = random();
        let mut seeds = Vec::new();
        if let (Some(first), Some(last)) = (videos.first(), videos.last()) {
            seeds.push(videos[r % videos.len()].clone());
            for v in [last, first] {
                if !seeds.contains(v) && (!again || seeds.len() < 2) {
                    seeds.push(v.clone());
                }
            }
        }
        let mix = |i: usize| {
            let seed = seeds.get(i).cloned();
            async move {
                match seed {
                    Some(s) => innertube::mix(&s, RECS_MIX).await,
                    None => Ok(Vec::new()),
                }
            }
        };
        let (a, b, c) = tokio::join!(mix(0), mix(1), mix(2));
        let mut all = Vec::new();
        let mut last_err = None;
        for l in [a, b, c] {
            match l {
                Ok(l) => all.extend(l),
                Err(e) => last_err = Some(e),
            }
        }
        // Si ningún Mix anda (o todavía no se eligió ningún video), canciones
        // de un artista de la playlist.
        if all.is_empty() {
            let artist = tracks[(r / 7) % tracks.len()].main_artist().to_owned();
            if !artist.is_empty() {
                match innertube::search(&artist, RECS_MIX).await {
                    Ok(l) => all.extend(l),
                    Err(e) => last_err = Some(e),
                }
            }
        }
        if all.is_empty() {
            if let Some(e) = last_err {
                return Err(e.into());
            }
        }
        Ok(pick(all, &tracks, &videos))
    }

    /// Suma un video a la playlist como canción, con ese mismo video
    /// elegido. `false` si ya estaba.
    pub fn add_video_to_playlist(&self, id: String, video: Video) -> Result<bool> {
        if video.id.is_empty() {
            return Err(SurcoError::Invalid("falta el video".into()));
        }
        let track = track_from(&SearchResult::from(video.clone()));
        let mut stored = self.editable(&id)?;
        if stored.playlist.tracks.iter().any(|t| same_song(t, &track)) {
            return Ok(false);
        }
        let key = cache_key(&track);
        let m = Match {
            youtube_id: video.id,
            score: 100,
            manual: true,
            candidates: Vec::new(),
        };
        self.store()?.save_match(&key, &m)?;
        self.resolver.seed([(key, m)]);
        stored.playlist.tracks.push(track);
        self.save(&stored)?;
        Ok(true)
    }
}

/// Las recomendadas sin duración rara, sin las que ya están (ni otra versión
/// con el mismo nombre) y mezclando las de las semillas.
fn pick(list: Vec<SearchResult>, tracks: &[Track], videos: &[String]) -> Vec<Video> {
    let mut known: HashSet<String> = videos.iter().cloned().collect();
    let title_key = |t: &Track| format!("{}|{}", t.main_artist(), t.title).to_lowercase();
    let mut titles: HashSet<String> = tracks.iter().map(title_key).collect();
    let out: Vec<SearchResult> = list
        .into_iter()
        .filter(|r| {
            r.duration
                .is_none_or(|d| (60..=15 * 60).contains(&d.as_secs()))
        })
        .filter(|r| known.insert(r.id.clone()))
        .filter(|r| titles.insert(title_key(&track_from(r))))
        .collect();
    let half = out.len().div_ceil(2);
    let (a, b) = out.split_at(half);
    let mut mixed = Vec::with_capacity(out.len());
    for i in 0..half {
        mixed.extend(a.get(i).cloned());
        mixed.extend(b.get(i).cloned());
    }
    mixed.truncate(RECS_SHOWN);
    mixed.into_iter().map(Video::from).collect()
}

fn random() -> usize {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as usize ^ d.as_secs() as usize)
        .unwrap_or(0)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn result(id: &str, title: &str, channel: &str, secs: u64) -> SearchResult {
        SearchResult {
            id: id.into(),
            title: title.into(),
            channel: Some(channel.into()),
            duration: Some(std::time::Duration::from_secs(secs)),
            views: None,
        }
    }

    #[test]
    fn leaves_out_what_is_already_there() {
        let tracks = vec![Track {
            title: "Song A".into(),
            artists: vec!["Band".into()],
            album: None,
            duration_ms: 200_000,
            isrc: None,
            spotify_id: None,
        }];
        let list = vec![
            result("a1", "Band - Song A", "Band", 200),
            result("old", "Other - Old", "Other", 200),
            result("b1", "Band - Song B", "Band", 200),
            result("long", "Mix 3 hours", "Band", 3 * 3600),
            result("b1", "Band - Song B", "Band", 200),
        ];
        let out = pick(list, &tracks, &["old".to_owned()]);
        let ids: Vec<&str> = out.iter().map(|v| v.id.as_str()).collect();
        assert_eq!(ids, ["b1"]);
    }
}
