//! Favoritas: una playlist propia más (ID fijo), que se llena con el corazón
//! de la barra o del menú de una canción. Al ser una playlist común viaja a
//! la cuenta como las demás.

use iced::widget::{button, container, text, tooltip};
use iced::Element;
use surco_core::{Playlist, Track};

use crate::icons::{self, Kind};
use crate::playlists::{same_song, OWN_SOURCE};
use crate::{theme, Message, Surco};

/// ID de la playlist de favoritas.
pub const FAV_ID: &str = "favoritos";

impl Surco {
    /// Índice de la playlist de favoritas, si ya existe.
    pub(crate) fn favorites_index(&self) -> Option<usize> {
        self.playlists.iter().position(|(p, _)| p.id == FAV_ID)
    }

    pub(crate) fn is_favorite(&self, track: &Track) -> bool {
        self.favorites_index().is_some_and(|i| {
            self.playlists[i]
                .0
                .tracks
                .iter()
                .any(|t| same_song(t, track))
        })
    }

    /// Agrega o quita la canción de favoritas (crea la playlist la primera vez).
    pub(crate) fn toggle_favorite(&mut self, track: Track) {
        let index = match self.favorites_index() {
            Some(i) => i,
            None => {
                let playlist = Playlist {
                    id: FAV_ID.into(),
                    name: tr!("Favoritas", "Favorites").into(),
                    tracks: Vec::new(),
                };
                self.persist_playlist(&playlist, OWN_SOURCE);
                self.playlists.push((playlist, OWN_SOURCE.into()));
                self.playlists.len() - 1
            }
        };
        let at = self.playlists[index]
            .0
            .tracks
            .iter()
            .position(|t| same_song(t, &track));
        match at {
            Some(i) => self.remove_from_playlist(index, i),
            None => self.add_to_playlist(index, track),
        }
    }

    /// Corazón de la barra para la canción que suena.
    pub(crate) fn favorite_button(&self) -> Element<'_, Message> {
        let Some(track) = self.now_track() else {
            return iced::widget::Space::new().into();
        };
        let on = self.is_favorite(track);
        let icon = icons::icon(
            if on { Kind::HeartOn } else { Kind::Heart },
            if on {
                theme::colors().accent
            } else {
                theme::colors().text
            },
            18.0,
        );
        tooltip(
            button(icon)
                .on_press(Message::ToggleFavorite(track.clone()))
                .padding(6)
                .style(theme::side_button),
            container(
                text(if on {
                    tr!("Quitar de favoritas", "Remove from favorites")
                } else {
                    tr!("Agregar a favoritas", "Add to favorites")
                })
                .size(theme::SIZE_S),
            )
            .padding(6)
            .style(theme::card),
            tooltip::Position::Top,
        )
        .into()
    }
}
