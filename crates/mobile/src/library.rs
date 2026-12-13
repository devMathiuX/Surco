//! Biblioteca: inicio (lo escuchado), favoritas y playlists propias. Las
//! mismas reglas que la PC (crates/app/src/home.rs, favorites.rs,
//! playlists.rs), así lo que se sincroniza se ve igual en los dos lados.

use std::collections::{HashMap, HashSet};

use surco_core::{Playlist, Track};
use surco_resolver::cache_key;
use surco_storage::{now_ms, StoredPlaylist};

use crate::{Core, PlaylistDetail, PlaylistSummary, Result, Song, SurcoError};

/// ID fijo de la playlist de favoritas (el mismo que la PC).
pub const FAV_ID: &str = "favoritos";
/// Origen de las playlists hechas en la app (el mismo que la PC).
pub const OWN_SOURCE: &str = "propia";

/// Se le pueden agregar y sacar canciones a mano: todas menos la radio, que
/// se arma sola, y las que se siguen (las cambia su dueño). Las importadas también (lo agregado queda hasta que se
/// vuelva a importar la misma playlist).
pub fn editable_source(source: &str) -> bool {
    source != "radio" && source != surco_storage::share::FOLLOWED_SOURCE
}

/// Playlists del inicio.
const HOME_PLAYLISTS: usize = 8;
/// Canciones escuchadas hace poco en el inicio.
const RECENT_SONGS: usize = 10;
/// Historial que se lee para armar el inicio (con repetidas).
const HISTORY_READ: usize = 400;
/// "Tus más escuchadas" como máximo.
const TOP_SONGS: usize = 25;

/// Una canción que ya sonó, con el video con que sonó.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PlayedSong {
    pub song: Song,
    pub youtube_id: Option<String>,
}

/// Lo que muestra el inicio.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Home {
    /// Playlists escuchadas hace poco, la más reciente primero.
    pub recent_playlists: Vec<PlaylistSummary>,
    /// Canciones escuchadas hace poco, sin repetir.
    pub recent_songs: Vec<PlayedSong>,
    /// Las que sonaron dos veces o más, la más escuchada primero.
    pub top_songs: Vec<PlayedSong>,
}

/// Misma canción aunque venga de otra fuente (la misma regla que la PC).
pub(crate) fn same_song(a: &Track, b: &Track) -> bool {
    cache_key(a) == cache_key(b)
        || (a.title.trim().to_lowercase() == b.title.trim().to_lowercase()
            && a.main_artist().trim().to_lowercase() == b.main_artist().trim().to_lowercase())
}

impl Core {
    pub(crate) fn stored(&self, id: &str) -> Result<StoredPlaylist> {
        self.store()?
            .playlists()?
            .into_iter()
            .find(|p| p.playlist.id == id)
            .ok_or_else(|| SurcoError::Invalid(format!("no existe la playlist {id}")))
    }

    /// La playlist, si se puede editar a mano (ver [`editable_source`]).
    pub(crate) fn editable(&self, id: &str) -> Result<StoredPlaylist> {
        let stored = self.stored(id)?;
        if !editable_source(&stored.source) {
            return Err(SurcoError::Invalid(
                "esta playlist no se puede editar: guardá una copia para cambiarla".into(),
            ));
        }
        Ok(stored)
    }

    pub(crate) fn save(&self, stored: &StoredPlaylist) -> Result<()> {
        Ok(self
            .store()?
            .save_playlist(&stored.playlist, &stored.source)?)
    }
}

/// Cómo ordenar una playlist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SortOrder {
    Title,
    Artist,
    Album,
    Duration,
    Reverse,
}

impl From<SortOrder> for surco_core::SortBy {
    fn from(o: SortOrder) -> Self {
        match o {
            SortOrder::Title => Self::Title,
            SortOrder::Artist => Self::Artist,
            SortOrder::Album => Self::Album,
            SortOrder::Duration => Self::Duration,
            SortOrder::Reverse => Self::Reverse,
        }
    }
}

#[uniffi::export]
impl Core {
    /// Lo escuchado hace poco y lo más escuchado, para el inicio.
    pub fn home(&self) -> Result<Home> {
        let store = self.store()?;
        let all = store.playlists()?;
        let recent_playlists = store
            .recent_playlists(HOME_PLAYLISTS)?
            .iter()
            .filter_map(|id| all.iter().find(|p| &p.playlist.id == id))
            .map(|p| self.summary(p))
            .collect();
        let played = store.recent(HISTORY_READ)?;
        drop(store);

        // Más escuchadas: cuántas veces sonó cada una; empata la más reciente.
        let mut counts: HashMap<String, (usize, usize, PlayedSong)> = HashMap::new();
        for (order, p) in played.iter().enumerate() {
            let track = p.track();
            counts
                .entry(cache_key(&track))
                .or_insert_with(|| {
                    (
                        0,
                        order,
                        PlayedSong {
                            song: track.into(),
                            youtube_id: p.youtube_id.clone(),
                        },
                    )
                })
                .0 += 1;
        }
        let mut top: Vec<_> = counts.into_values().filter(|e| e.0 >= 2).collect();
        top.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        let top_songs = top.into_iter().take(TOP_SONGS).map(|e| e.2).collect();

        let mut seen = HashSet::new();
        let recent_songs = played
            .into_iter()
            .filter(|p| seen.insert(cache_key(&p.track())))
            .take(RECENT_SONGS)
            .map(|p| PlayedSong {
                song: p.track().into(),
                youtube_id: p.youtube_id,
            })
            .collect();
        Ok(Home {
            recent_playlists,
            recent_songs,
            top_songs,
        })
    }

    /// La canción está en favoritas.
    pub fn is_favorite(&self, song: Song) -> Result<bool> {
        let track = Track::from(song);
        Ok(self
            .store()?
            .playlists()?
            .iter()
            .find(|p| p.playlist.id == FAV_ID)
            .is_some_and(|p| p.playlist.tracks.iter().any(|t| same_song(t, &track))))
    }

    /// Agrega o quita la canción de favoritas (crea la playlist la primera
    /// vez con `name`). Devuelve si quedó en favoritas.
    pub fn toggle_favorite(&self, song: Song, name: String) -> Result<bool> {
        let track = Track::from(song);
        let mut fav = self.stored(FAV_ID).unwrap_or_else(|_| StoredPlaylist {
            playlist: Playlist {
                id: FAV_ID.into(),
                name,
                tracks: Vec::new(),
            },
            source: OWN_SOURCE.into(),
        });
        let tracks = &mut fav.playlist.tracks;
        let now_in = match tracks.iter().position(|t| same_song(t, &track)) {
            Some(i) => {
                tracks.remove(i);
                false
            }
            None => {
                tracks.push(track);
                true
            }
        };
        self.save(&fav)?;
        Ok(now_in)
    }

    /// Crea una playlist propia vacía.
    pub fn create_playlist(&self, name: String) -> Result<PlaylistSummary> {
        let name = name.trim();
        if name.is_empty() {
            return Err(SurcoError::Invalid("la playlist necesita un nombre".into()));
        }
        let stored = StoredPlaylist {
            playlist: Playlist {
                // Mismo formato que la PC.
                id: format!("user:{}", now_ms()),
                name: name.into(),
                tracks: Vec::new(),
            },
            source: OWN_SOURCE.into(),
        };
        self.save(&stored)?;
        Ok(self.summary(&stored))
    }

    /// Agrega una canción al final de una playlist. `false` si ya estaba.
    pub fn add_to_playlist(&self, id: String, song: Song) -> Result<bool> {
        let track = Track::from(song);
        let mut stored = self.editable(&id)?;
        if stored.playlist.tracks.iter().any(|t| same_song(t, &track)) {
            return Ok(false);
        }
        stored.playlist.tracks.push(track);
        self.save(&stored)?;
        Ok(true)
    }

    /// Saca la canción de la posición `index`.
    pub fn remove_from_playlist(&self, id: String, index: u32) -> Result<PlaylistDetail> {
        let mut stored = self.editable(&id)?;
        let i = index as usize;
        if i >= stored.playlist.tracks.len() {
            return Err(SurcoError::Invalid(
                "esa canción no está en la playlist".into(),
            ));
        }
        stored.playlist.tracks.remove(i);
        self.save(&stored)?;
        Ok(self.detail(stored))
    }

    /// Saca la canción `song` de la playlist (la primera que coincida). Es
    /// lo que usa el reproductor grande, que sabe de qué playlist sale la
    /// canción que suena pero no en qué posición está.
    pub fn remove_song_from_playlist(&self, id: String, song: Song) -> Result<PlaylistDetail> {
        let track = Track::from(song);
        let mut stored = self.editable(&id)?;
        let Some(i) = stored
            .playlist
            .tracks
            .iter()
            .position(|t| same_song(t, &track))
        else {
            return Err(SurcoError::Invalid(
                "esa canción no está en la playlist".into(),
            ));
        };
        stored.playlist.tracks.remove(i);
        self.save(&stored)?;
        Ok(self.detail(stored))
    }

    /// IDs de las playlists que ya tienen la canción (en "Agregar a" se
    /// muestran como "Ya está", como en la PC).
    pub fn playlists_with_song(&self, song: Song) -> Result<Vec<String>> {
        let track = Track::from(song);
        Ok(self
            .store()?
            .playlists()?
            .iter()
            .filter(|p| p.playlist.tracks.iter().any(|t| same_song(t, &track)))
            .map(|p| p.playlist.id.clone())
            .collect())
    }

    /// Mueve la canción de `from` a `to` (arrastrándola).
    pub fn move_in_playlist(&self, id: String, from: u32, to: u32) -> Result<PlaylistDetail> {
        let mut stored = self.editable(&id)?;
        surco_core::move_item(&mut stored.playlist.tracks, from as usize, to as usize);
        self.save(&stored)?;
        Ok(self.detail(stored))
    }

    /// Ordena la playlist (queda guardado así).
    pub fn sort_playlist(&self, id: String, by: SortOrder) -> Result<PlaylistDetail> {
        let mut stored = self.editable(&id)?;
        surco_core::sort_tracks(&mut stored.playlist.tracks, by.into());
        self.save(&stored)?;
        Ok(self.detail(stored))
    }

    pub fn rename_playlist(&self, id: String, name: String) -> Result<()> {
        let name = name.trim();
        if name.is_empty() {
            return Err(SurcoError::Invalid("la playlist necesita un nombre".into()));
        }
        self.editable(&id)?;
        Ok(self.store()?.rename_playlist(&id, name)?)
    }

    /// Guarda el orden de las playlists (arrastradas en la Biblioteca). Las
    /// que no están en `ids` quedan donde estaban. Se sincroniza como en la PC.
    pub fn set_playlist_order(&self, ids: Vec<String>) -> Result<()> {
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        Ok(self.store()?.set_playlist_order(&ids)?)
    }

    /// Las playlists donde se puede agregar a mano: propias, favoritas e
    /// importadas (Spotify, YouTube, CSV), como en la PC. La radio no.
    pub fn own_playlists(&self) -> Result<Vec<PlaylistSummary>> {
        Ok(self
            .store()?
            .playlists()?
            .iter()
            .filter(|p| editable_source(&p.source))
            .map(|p| self.summary(p))
            .collect())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn song(title: &str) -> Song {
        Song {
            title: title.into(),
            artists: vec!["Artista".into()],
            album: None,
            duration_ms: 200_000,
            isrc: None,
            spotify_id: None,
        }
    }

    fn core() -> std::sync::Arc<Core> {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "surco-mobile-lib-{}-{}-{n}",
            std::process::id(),
            now_ms()
        ));
        Core::new(dir.to_string_lossy().into_owned()).unwrap()
    }

    #[test]
    fn playlist_order_is_saved() {
        let core = core();
        // Los ids salen de la hora en ms: una pausa para que no se repitan.
        let create = |name: &str| {
            std::thread::sleep(std::time::Duration::from_millis(3));
            core.create_playlist(name.into()).unwrap().id
        };
        let (a, b, c) = (create("A"), create("B"), create("C"));
        core.set_playlist_order(vec![c.clone(), a.clone(), b.clone()])
            .unwrap();
        let ids: Vec<String> = core
            .playlists()
            .unwrap()
            .into_iter()
            .map(|p| p.id)
            .collect();
        assert_eq!(ids, vec![c, a, b]);
    }

    #[test]
    fn favorites_toggle() {
        let core = core();
        assert!(!core.is_favorite(song("A")).unwrap());
        assert!(core.toggle_favorite(song("A"), "Favoritas".into()).unwrap());
        assert!(core.is_favorite(song("a ")).unwrap());
        assert!(!core.toggle_favorite(song("A"), "Favoritas".into()).unwrap());
        assert!(!core.is_favorite(song("A")).unwrap());
        assert_eq!(core.playlist(FAV_ID.into()).unwrap().name, "Favoritas");
    }

    #[test]
    fn own_playlists() {
        let core = core();
        let p = core.create_playlist("Mía".into()).unwrap();
        assert!(core.add_to_playlist(p.id.clone(), song("A")).unwrap());
        assert!(!core.add_to_playlist(p.id.clone(), song("A")).unwrap());
        assert!(core.add_to_playlist(p.id.clone(), song("B")).unwrap());
        let d = core.remove_from_playlist(p.id.clone(), 0).unwrap();
        assert_eq!(d.songs.len(), 1);
        assert_eq!(d.songs[0].title, "B");
        core.rename_playlist(p.id.clone(), "Otra".into()).unwrap();
        assert_eq!(core.own_playlists().unwrap()[0].name, "Otra");
        assert!(core.create_playlist("  ".into()).is_err());
    }

    #[test]
    fn imported_playlists_accept_songs() {
        let core = core();
        let imported = StoredPlaylist {
            playlist: Playlist {
                id: "spotify:abc".into(),
                name: "De Spotify".into(),
                tracks: vec![Track::from(song("A"))],
            },
            source: "spotify".into(),
        };
        core.save(&imported).unwrap();
        let lists = core.own_playlists().unwrap();
        assert!(lists.iter().any(|p| p.id == "spotify:abc"));
        assert!(core
            .add_to_playlist("spotify:abc".into(), song("B"))
            .unwrap());
        let d = core.playlist("spotify:abc".into()).unwrap();
        assert_eq!(d.songs.len(), 2);
        assert!(d.editable);
    }

    #[test]
    fn now_playing_song_is_found_and_removed() {
        let core = core();
        let list = core.create_playlist("Mía".into()).unwrap();
        for t in ["A", "B", "C"] {
            core.add_to_playlist(list.id.clone(), song(t)).unwrap();
        }
        assert_eq!(
            core.playlists_with_song(song("B")).unwrap(),
            std::slice::from_ref(&list.id)
        );
        assert!(core.playlists_with_song(song("Z")).unwrap().is_empty());
        let d = core
            .remove_song_from_playlist(list.id.clone(), song("B"))
            .unwrap();
        let titles: Vec<_> = d.songs.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, ["A", "C"]);
        assert!(core.remove_song_from_playlist(list.id, song("B")).is_err());
    }

    #[test]
    fn home_counts_plays() {
        let core = core();
        for t in ["A", "B", "A", "C", "A", "B"] {
            core.record_play(song(t), None, Some(format!("vid{t}")))
                .unwrap();
        }
        let home = core.home().unwrap();
        let recent: Vec<_> = home
            .recent_songs
            .iter()
            .map(|p| p.song.title.as_str())
            .collect();
        assert_eq!(recent.len(), 3);
        let top: Vec<_> = home
            .top_songs
            .iter()
            .map(|p| p.song.title.as_str())
            .collect();
        assert_eq!(top, ["A", "B"]);
        assert_eq!(home.top_songs[0].youtube_id.as_deref(), Some("vidA"));
    }
}
