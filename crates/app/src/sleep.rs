//! Temporizador para dormir: pausa la música después de unos minutos o al
//! terminar la canción que suena.

use std::time::{Duration, Instant};

use iced::widget::{button, column, container, text, tooltip};
use iced::{Element, Length, Size, Task};
use surco_player::Command;

use crate::icons::{self, Kind};
use crate::{theme, Message, Notice, Surco};

/// Minutos que se ofrecen.
pub const MINUTES: [u64; 5] = [15, 30, 45, 60, 90];

const MENU_WIDTH: f32 = 260.0;

/// Temporizador en marcha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sleep {
    /// Pausar a esta hora.
    At(Instant),
    /// Pausar cuando termine la canción que suena.
    EndOfSong,
}

#[derive(Debug, Clone, Copy)]
pub enum SleepMsg {
    /// Abrir o cerrar el menú del botón.
    Menu(bool),
    /// Pausar en tantos minutos.
    Minutes(u64),
    EndOfSong,
    Cancel,
    /// Pasó un segundo (solo con un temporizador por hora).
    Tick,
}

impl Surco {
    pub(crate) fn on_sleep(&mut self, msg: SleepMsg) -> Task<Message> {
        match msg {
            SleepMsg::Menu(open) => {
                if open {
                    self.menu_at = self.pointer;
                }
                self.sleep_menu = open;
            }
            SleepMsg::Minutes(m) => {
                self.sleep_menu = false;
                self.sleep = Some(Sleep::At(Instant::now() + Duration::from_secs(m * 60)));
                self.notice = Some(Notice {
                    error: false,
                    text: trf!("La música se pausa en {m} min.", "Music pauses in {m} min."),
                });
                self.update_preload();
            }
            SleepMsg::EndOfSong => {
                self.sleep_menu = false;
                self.sleep = Some(Sleep::EndOfSong);
                self.notice = Some(Notice {
                    error: false,
                    text: tr!(
                        "La música se pausa al terminar esta canción.",
                        "Music pauses when this song ends."
                    )
                    .into(),
                });
                // Sin la siguiente pre-cargada: así no arranca sola.
                self.update_preload();
            }
            SleepMsg::Cancel => {
                self.sleep_menu = false;
                self.sleep = None;
                self.update_preload();
            }
            SleepMsg::Tick => {
                if let Some(Sleep::At(at)) = self.sleep {
                    if Instant::now() >= at {
                        self.sleep = None;
                        self.send(Command::Pause);
                        self.notice = Some(Notice {
                            error: false,
                            text: tr!(
                                "Pausé la música (temporizador).",
                                "Paused the music (sleep timer)."
                            )
                            .into(),
                        });
                    }
                }
            }
        }
        Task::none()
    }

    /// Esperando el fin de la canción para pausar (no se pre-carga la siguiente).
    pub(crate) fn sleep_at_end_of_song(&self) -> bool {
        self.sleep == Some(Sleep::EndOfSong)
    }

    /// Terminó la canción con el temporizador "al terminar": se deja lista
    /// la siguiente, en pausa.
    pub(crate) fn sleep_song_ended(&mut self) {
        self.sleep = None;
        self.send(Command::Pause);
        self.notice = Some(Notice {
            error: false,
            text: tr!(
                "Pausé la música (temporizador).",
                "Paused the music (sleep timer)."
            )
            .into(),
        });
    }

    /// Lo que falta, para el botón.
    fn sleep_label(&self) -> String {
        match self.sleep {
            Some(Sleep::At(at)) => {
                let left = at.saturating_duration_since(Instant::now()).as_secs();
                let min = left.div_ceil(60);
                trf!(
                    "Se pausa en {min} min",
                    "Pauses in {min} min"
                )
            }
            Some(Sleep::EndOfSong) => {
                tr!("Se pausa al terminar esta canción", "Pauses when this song ends").into()
            }
            None => tr!("Temporizador para dormir", "Sleep timer").into(),
        }
    }

    /// Botón de la barra de abajo.
    pub(crate) fn sleep_button(&self) -> Element<'_, Message> {
        let on = self.sleep.is_some();
        let icon = icons::icon(
            Kind::Sleep,
            if on {
                theme::colors().accent
            } else {
                theme::colors().text
            },
            18.0,
        );
        tooltip(
            button(icon)
                .on_press(Message::Sleep(SleepMsg::Menu(true)))
                .padding(6)
                .style(theme::side_button),
            container(text(self.sleep_label()).size(theme::SIZE_S))
                .padding(6)
                .style(theme::card),
            tooltip::Position::Top,
        )
        .into()
    }

    /// Menú del temporizador, arriba del botón.
    pub(crate) fn view_sleep_menu(&self) -> Option<Element<'_, Message>> {
        if !self.sleep_menu {
            return None;
        }
        let option = |label: String, msg: SleepMsg, selected: bool| {
            button(text(label).size(theme::SIZE_S).style(if selected {
                theme::accent_text
            } else {
                theme::plain_text
            }))
            .on_press(Message::Sleep(msg))
            .width(Length::Fill)
            .padding([8, 10])
            .style(theme::list_button(false))
        };
        let mut options = column![].spacing(2);
        for m in MINUTES {
            options = options.push(option(
                trf!("En {m} minutos", "In {m} minutes"),
                SleepMsg::Minutes(m),
                false,
            ));
        }
        options = options.push(option(
            tr!("Al terminar esta canción", "When this song ends").into(),
            SleepMsg::EndOfSong,
            self.sleep_at_end_of_song(),
        ));
        let mut rows = MINUTES.len() + 1;
        if self.sleep.is_some() {
            rows += 1;
            options = options.push(option(
                tr!("Apagar el temporizador", "Turn off the timer").into(),
                SleepMsg::Cancel,
                false,
            ));
        }
        let card = container(
            column![
                container(
                    text(self.sleep_label())
                        .size(theme::SIZE_S)
                        .style(theme::secondary_text)
                )
                .padding([0, 10]),
                options,
            ]
            .spacing(8),
        )
        .padding(12)
        .width(MENU_WIDTH)
        .style(theme::dialog);
        let size = Size::new(MENU_WIDTH, 52.0 + rows as f32 * 37.0);
        Some(self.anchored_at(card, size, Message::Sleep(SleepMsg::Menu(false)), true))
    }
}
