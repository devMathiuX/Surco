//! Barra de título propia: la ventana no usa la del sistema y Surco dibuja
//! la suya con los colores del tema.
//!
//! - Windows y Linux: sin decoraciones; botones propios de minimizar,
//!   maximizar y cerrar a la derecha, la franja de arriba arrastra la ventana
//!   (doble clic maximiza) y los bordes la agrandan.
//! - macOS: la barra del sistema queda transparente encima del contenido y
//!   los semáforos nativos se ven sobre la franja de Surco (no hay botones
//!   propios; el sistema agranda la ventana desde los bordes).
//!
//! En Windows cerrar sigue escondiendo Surco en la bandeja (ver `tray`).

use iced::widget::{button, column, container, mouse_area, row, Space};
use iced::window::{self, Direction};
use iced::{mouse, Element, Length, Padding, Subscription, Task};

use crate::{icons, theme, Message, Surco};

/// macOS deja los semáforos del sistema; el resto, botones propios.
pub const NATIVE_BUTTONS: bool = cfg!(target_os = "macos");

/// Alto de la franja de arriba.
pub const HEIGHT: f32 = if NATIVE_BUTTONS { 28.0 } else { 32.0 };

/// Ancho de los bordes que agrandan la ventana (solo sin decoraciones).
const EDGE: f32 = 5.0;

/// macOS: espacio libre a la izquierda para los semáforos.
const MAC_LIGHTS: f32 = 78.0;

#[derive(Debug, Clone, Copy)]
pub enum WinMsg {
    /// Se apretó el botón izquierdo sobre la franja.
    Press,
    /// Se movió el mouse sobre la franja (arrastra si estaba apretado).
    Move,
    Release,
    Minimize,
    ToggleMaximize,
    Close,
    /// Se agarró un borde para agrandar la ventana.
    Resize(Direction),
    /// Cambió el tamaño: se pregunta si quedó maximizada.
    Resized,
    Maximized(bool),
}

/// Ajustes de la ventana según el sistema.
pub fn settings(base: window::Settings) -> window::Settings {
    #[cfg(target_os = "macos")]
    {
        window::Settings {
            platform_specific: window::settings::PlatformSpecific {
                title_hidden: true,
                titlebar_transparent: true,
                fullsize_content_view: true,
            },
            ..base
        }
    }
    #[cfg(windows)]
    {
        window::Settings {
            decorations: false,
            platform_specific: window::settings::PlatformSpecific {
                // Sombra y esquinas redondeadas de Windows 11 aunque no
                // tenga la barra del sistema.
                undecorated_shadow: true,
                corner_preference: window::settings::platform::CornerPreference::Round,
                ..Default::default()
            },
            ..base
        }
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        window::Settings {
            decorations: false,
            ..base
        }
    }
}

/// Mientras esté apretado el botón sobre la franja, moverse arrastra la
/// ventana. Así un clic suelto no arranca a moverla y el doble clic llega.
#[derive(Debug, Default)]
pub struct TitleState {
    pressed: bool,
    pub maximized: bool,
}

impl Surco {
    pub(crate) fn on_window(&mut self, msg: WinMsg) -> Task<Message> {
        let on_window = |f: fn(window::Id) -> Task<Message>| window::oldest().and_then(f);
        match msg {
            WinMsg::Press => self.title.pressed = true,
            WinMsg::Release => self.title.pressed = false,
            WinMsg::Move => {
                if std::mem::take(&mut self.title.pressed) {
                    return on_window(window::drag);
                }
            }
            WinMsg::Minimize => {
                self.title.pressed = false;
                return on_window(|id| window::minimize(id, true));
            }
            WinMsg::ToggleMaximize => {
                self.title.pressed = false;
                return on_window(window::toggle_maximize);
            }
            // Igual que la X del sistema: en Windows va a la bandeja.
            WinMsg::Close => {
                return window::oldest().and_then(|id| Task::done(Message::CloseRequested(id)))
            }
            WinMsg::Resize(direction) => {
                return window::oldest().and_then(move |id| window::drag_resize(id, direction))
            }
            WinMsg::Resized => {
                return window::oldest().and_then(|id| {
                    window::is_maximized(id).map(|m| Message::Window(WinMsg::Maximized(m)))
                })
            }
            WinMsg::Maximized(m) => self.title.maximized = m,
        }
        Task::none()
    }

    /// Si quedó maximizada (para el ícono del botón y los bordes).
    pub(crate) fn window_subscription() -> Option<Subscription<Message>> {
        (!NATIVE_BUTTONS).then(|| window::resize_events().map(|_| Message::Window(WinMsg::Resized)))
    }

    /// La franja de arriba, a todo lo ancho. `pad` es el margen a los
    /// costados (el tema Vidrio deja aire alrededor de los paneles).
    pub(crate) fn view_title_bar(&self, pad: f32) -> Element<'_, Message> {
        let drag = mouse_area(
            container(Space::new())
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .on_press(Message::Window(WinMsg::Press))
        .on_release(Message::Window(WinMsg::Release))
        .on_move(|_| Message::Window(WinMsg::Move))
        .on_double_click(Message::Window(WinMsg::ToggleMaximize));

        let bar: Element<'_, Message> = if NATIVE_BUTTONS {
            row![Space::new().width(MAC_LIGHTS), drag].into()
        } else {
            let c = theme::colors();
            let control = |kind, close, msg| {
                button(
                    container(icons::icon(kind, c.text, 16.0))
                        .center_x(Length::Fill)
                        .center_y(Length::Fill),
                )
                .on_press(Message::Window(msg))
                .width(42)
                .height(Length::Fill)
                .padding(0)
                .style(theme::window_button(close))
            };
            row![
                drag,
                control(icons::Kind::Minimize, false, WinMsg::Minimize),
                control(
                    if self.title.maximized {
                        icons::Kind::Restore
                    } else {
                        icons::Kind::Maximize
                    },
                    false,
                    WinMsg::ToggleMaximize
                ),
                control(icons::Kind::Close, true, WinMsg::Close),
            ]
            .spacing(2)
            .into()
        };
        container(bar)
            .width(Length::Fill)
            .height(HEIGHT)
            .padding(Padding {
                top: if NATIVE_BUTTONS { 0.0 } else { 2.0 },
                bottom: if NATIVE_BUTTONS { 0.0 } else { 2.0 },
                left: pad,
                right: pad,
            })
            .into()
    }

    /// Bordes invisibles para agrandar la ventana (va encima de todo). Sin
    /// decoraciones el sistema no los pone; en macOS sí, y maximizada no
    /// hacen falta. Siempre devuelve un elemento, para que el árbol no cambie
    /// de forma (ver `view`).
    pub(crate) fn view_resize_edges(&self) -> Element<'_, Message> {
        if NATIVE_BUTTONS || self.title.maximized {
            return Space::new().into();
        }
        let edge = |direction, interaction, w: Length, h: Length| -> Element<'_, Message> {
            mouse_area(container(Space::new()).width(w).height(h))
                .on_press(Message::Window(WinMsg::Resize(direction)))
                .interaction(interaction)
                .into()
        };
        let e = Length::Fixed(EDGE);
        let horizontal = |left, mid, right, li, mi| {
            row![
                edge(left, li, e, e),
                edge(mid, mi, Length::Fill, e),
                edge(right, flip(li), e, e),
            ]
        };
        column![
            horizontal(
                Direction::NorthWest,
                Direction::North,
                Direction::NorthEast,
                mouse::Interaction::ResizingDiagonallyDown,
                mouse::Interaction::ResizingVertically,
            ),
            row![
                edge(
                    Direction::West,
                    mouse::Interaction::ResizingHorizontally,
                    e,
                    Length::Fill
                ),
                Space::new().width(Length::Fill).height(Length::Fill),
                edge(
                    Direction::East,
                    mouse::Interaction::ResizingHorizontally,
                    e,
                    Length::Fill
                ),
            ]
            .height(Length::Fill),
            horizontal(
                Direction::SouthWest,
                Direction::South,
                Direction::SouthEast,
                mouse::Interaction::ResizingDiagonallyUp,
                mouse::Interaction::ResizingVertically,
            ),
        ]
        .into()
    }
}

/// La esquina de enfrente usa la diagonal contraria.
fn flip(i: mouse::Interaction) -> mouse::Interaction {
    match i {
        mouse::Interaction::ResizingDiagonallyDown => mouse::Interaction::ResizingDiagonallyUp,
        mouse::Interaction::ResizingDiagonallyUp => mouse::Interaction::ResizingDiagonallyDown,
        other => other,
    }
}
