//! Íconos de los controles, dibujados con canvas: no dependen de qué fuentes
//! tenga instaladas el sistema (los glifos ⏮ ⏯ 🔀 no existen en todas).

use iced::widget::canvas::{self, path, stroke, Frame, Geometry, Path, Stroke};
use iced::widget::{button, Canvas};
use iced::{mouse, Color, Element, Length, Point, Rectangle, Renderer, Theme};

use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Play,
    Pause,
    Previous,
    Next,
    Shuffle,
    Repeat,
    RepeatOne,
    Volume,
    Search,
    /// Radio: canciones parecidas.
    Radio,
    Settings,
    /// Cola de reproducción (lista con una nota).
    Queue,
    /// Agregar (+).
    Add,
    /// Cerrar / quitar (×).
    Close,
    /// Agarre para arrastrar (tres rayas).
    Grip,
    /// Inicio (casita).
    Home,
    /// Importar (flecha hacia una bandeja).
    Import,
    /// Volumen apagado (parlante con una cruz).
    Muted,
    /// Editar (lápiz).
    Edit,
    /// Cambiar el video (pantalla con flechas de cambio alrededor).
    SwapVideo,
    /// Favorita (corazón vacío) y ya favorita (lleno).
    Heart,
    HeartOn,
    /// Compartir (tres puntos unidos).
    Share,
    /// Temporizador para dormir (luna).
    Sleep,
}

#[derive(Debug, Clone, Copy)]
pub struct Icon {
    kind: Kind,
    color: Color,
}

impl<Message> canvas::Program<Message> for Icon {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        // Todo se dibuja en una grilla de 24×24 y se escala.
        let s = bounds.width.min(bounds.height) / 24.0;
        let p = |x: f32, y: f32| Point::new(x * s, y * s);
        let line = |w: f32| {
            Stroke::default()
                .with_color(self.color)
                .with_width(w * s)
                .with_line_cap(stroke::LineCap::Round)
                .with_line_join(stroke::LineJoin::Round)
        };
        let poly = |pts: &[(f32, f32)]| {
            Path::new(|b| {
                if let Some(&(x, y)) = pts.first() {
                    b.move_to(p(x, y));
                }
                for &(x, y) in &pts[1..] {
                    b.line_to(p(x, y));
                }
                b.close();
            })
        };

        match self.kind {
            Kind::Play => frame.fill(&poly(&[(7.0, 4.5), (19.5, 12.0), (7.0, 19.5)]), self.color),
            Kind::Pause => {
                frame.fill(&rect(p(6.0, 5.0), 4.0 * s, 14.0 * s), self.color);
                frame.fill(&rect(p(14.0, 5.0), 4.0 * s, 14.0 * s), self.color);
            }
            Kind::Previous => {
                frame.fill(&rect(p(5.0, 6.0), 2.5 * s, 12.0 * s), self.color);
                frame.fill(&poly(&[(19.0, 6.0), (8.5, 12.0), (19.0, 18.0)]), self.color);
            }
            Kind::Next => {
                frame.fill(&rect(p(16.5, 6.0), 2.5 * s, 12.0 * s), self.color);
                frame.fill(&poly(&[(5.0, 6.0), (15.5, 12.0), (5.0, 18.0)]), self.color);
            }
            Kind::Shuffle => {
                let st = line(1.8);
                frame.stroke(
                    &Path::new(|b| {
                        b.move_to(p(4.0, 7.0));
                        b.line_to(p(8.0, 7.0));
                        b.line_to(p(15.0, 17.0));
                        b.line_to(p(19.5, 17.0));
                        b.move_to(p(4.0, 17.0));
                        b.line_to(p(8.0, 17.0));
                        b.line_to(p(15.0, 7.0));
                        b.line_to(p(19.5, 7.0));
                        // Puntas de flecha.
                        b.move_to(p(17.0, 4.5));
                        b.line_to(p(19.5, 7.0));
                        b.line_to(p(17.0, 9.5));
                        b.move_to(p(17.0, 14.5));
                        b.line_to(p(19.5, 17.0));
                        b.line_to(p(17.0, 19.5));
                    }),
                    st,
                );
            }
            Kind::Repeat | Kind::RepeatOne => {
                let st = line(1.8);
                frame.stroke(
                    &Path::new(|b| {
                        b.move_to(p(5.0, 11.0));
                        b.line_to(p(5.0, 8.0));
                        b.line_to(p(18.0, 8.0));
                        b.move_to(p(15.5, 5.5));
                        b.line_to(p(18.0, 8.0));
                        b.line_to(p(15.5, 10.5));
                        b.move_to(p(19.0, 13.0));
                        b.line_to(p(19.0, 16.0));
                        b.line_to(p(6.0, 16.0));
                        b.move_to(p(8.5, 13.5));
                        b.line_to(p(6.0, 16.0));
                        b.line_to(p(8.5, 18.5));
                    }),
                    st,
                );
                if self.kind == Kind::RepeatOne {
                    // Un "1" chico en el centro.
                    frame.stroke(
                        &Path::new(|b| {
                            b.move_to(p(11.0, 11.0));
                            b.line_to(p(12.5, 10.0));
                            b.line_to(p(12.5, 14.0));
                        }),
                        line(1.5),
                    );
                }
            }
            Kind::Muted => {
                frame.fill(
                    &poly(&[
                        (4.0, 9.5),
                        (8.0, 9.5),
                        (12.5, 5.5),
                        (12.5, 18.5),
                        (8.0, 14.5),
                        (4.0, 14.5),
                    ]),
                    self.color,
                );
                frame.stroke(&Path::line(p(15.0, 9.5), p(20.0, 14.5)), line(1.8));
                frame.stroke(&Path::line(p(20.0, 9.5), p(15.0, 14.5)), line(1.8));
            }
            Kind::SwapVideo => {
                // Pantalla con un triángulo de play.
                frame.stroke(
                    &Path::rounded_rectangle(
                        p(7.0, 8.0),
                        iced::Size::new(10.0 * s, 8.0 * s),
                        (1.5 * s).into(),
                    ),
                    line(1.6),
                );
                frame.fill(
                    &poly(&[(10.8, 10.2), (14.2, 12.0), (10.8, 13.8)]),
                    self.color,
                );
                // Flechas de cambio: arco arriba hacia la derecha y abajo hacia la izquierda.
                frame.stroke(
                    &Path::new(|b| {
                        b.arc(path::Arc {
                            center: p(12.0, 12.0),
                            radius: 9.0 * s,
                            start_angle: iced::Radians(-2.6),
                            end_angle: iced::Radians(-0.55),
                        });
                    }),
                    line(1.6),
                );
                frame.stroke(
                    &Path::new(|b| {
                        b.arc(path::Arc {
                            center: p(12.0, 12.0),
                            radius: 9.0 * s,
                            start_angle: iced::Radians(0.55),
                            end_angle: iced::Radians(2.6),
                        });
                    }),
                    line(1.6),
                );
                // Puntas.
                frame.fill(&poly(&[(17.3, 4.0), (20.6, 7.8), (16.0, 8.4)]), self.color);
                frame.fill(&poly(&[(6.7, 20.0), (3.4, 16.2), (8.0, 15.6)]), self.color);
            }
            Kind::Heart | Kind::HeartOn => {
                let heart = Path::new(|b| {
                    b.move_to(p(12.0, 20.0));
                    b.bezier_curve_to(p(5.5, 15.5), p(3.0, 12.0), p(3.0, 8.75));
                    b.bezier_curve_to(p(3.0, 6.0), p(5.2, 4.0), p(7.75, 4.0));
                    b.bezier_curve_to(p(9.6, 4.0), p(11.1, 5.0), p(12.0, 6.6));
                    b.bezier_curve_to(p(12.9, 5.0), p(14.4, 4.0), p(16.25, 4.0));
                    b.bezier_curve_to(p(18.8, 4.0), p(21.0, 6.0), p(21.0, 8.75));
                    b.bezier_curve_to(p(21.0, 12.0), p(18.5, 15.5), p(12.0, 20.0));
                    b.close();
                });
                if self.kind == Kind::HeartOn {
                    frame.fill(&heart, self.color);
                } else {
                    frame.stroke(&heart, line(1.8));
                }
            }
            Kind::Sleep => {
                // Luna creciente: el borde de un círculo grande y, por dentro,
                // el de uno más chico corrido arriba a la derecha.
                use iced::widget::canvas::path::Arc;
                use iced::Radians;
                frame.fill(
                    &Path::new(|b| {
                        b.arc(Arc {
                            center: p(12.0, 12.0),
                            radius: 9.0 * s,
                            start_angle: Radians(0.0875),
                            end_angle: Radians(4.625),
                        });
                        b.arc(Arc {
                            center: p(16.85, 7.15),
                            radius: 7.0 * s,
                            start_angle: Radians(3.776),
                            end_angle: Radians(0.936),
                        });
                        b.close();
                    }),
                    self.color,
                );
            }
            Kind::Share => {
                frame.stroke(
                    &Path::new(|b| {
                        b.move_to(p(8.3, 10.9));
                        b.line_to(p(15.7, 6.6));
                        b.move_to(p(8.3, 13.1));
                        b.line_to(p(15.7, 17.4));
                    }),
                    line(1.7),
                );
                for (x, y) in [(6.0, 12.0), (18.0, 5.3), (18.0, 18.7)] {
                    frame.fill(&Path::circle(p(x, y), 2.6 * s), self.color);
                }
            }
            Kind::Edit => {
                // Lápiz en diagonal: cuerpo, punta y una raya abajo.
                frame.stroke(
                    &Path::new(|b| {
                        b.move_to(p(15.5, 4.5));
                        b.line_to(p(19.5, 8.5));
                        b.line_to(p(9.0, 19.0));
                        b.line_to(p(4.5, 19.5));
                        b.line_to(p(5.0, 15.0));
                        b.close();
                        b.move_to(p(13.0, 7.0));
                        b.line_to(p(17.0, 11.0));
                    }),
                    line(1.7),
                );
            }
            Kind::Volume => {
                frame.fill(
                    &poly(&[
                        (4.0, 9.5),
                        (8.0, 9.5),
                        (12.5, 5.5),
                        (12.5, 18.5),
                        (8.0, 14.5),
                        (4.0, 14.5),
                    ]),
                    self.color,
                );
                frame.stroke(
                    &Path::new(|b| {
                        b.arc(path::Arc {
                            center: p(13.0, 12.0),
                            radius: 4.5 * s,
                            start_angle: iced::Radians(-0.9),
                            end_angle: iced::Radians(0.9),
                        });
                    }),
                    line(1.8),
                );
            }
            Kind::Search => {
                frame.stroke(&Path::circle(p(10.5, 10.5), 5.5 * s), line(2.0));
                frame.stroke(&Path::line(p(14.8, 14.8), p(19.5, 19.5)), line(2.0));
            }
            Kind::Radio => {
                // Un punto con ondas a cada lado.
                frame.fill(&Path::circle(p(12.0, 12.0), 2.2 * s), self.color);
                for (r, w) in [(5.0, 1.8), (8.5, 1.8)] {
                    for (a, b) in [
                        (-0.8_f32, 0.8_f32),
                        (std::f32::consts::PI - 0.8, std::f32::consts::PI + 0.8),
                    ] {
                        frame.stroke(
                            &Path::new(|bld| {
                                bld.arc(path::Arc {
                                    center: p(12.0, 12.0),
                                    radius: r * s,
                                    start_angle: iced::Radians(a),
                                    end_angle: iced::Radians(b),
                                });
                            }),
                            line(w),
                        );
                    }
                }
            }
            Kind::Queue => {
                let st = line(1.8);
                for y in [6.0, 11.0] {
                    frame.stroke(&Path::line(p(4.0, y), p(15.0, y)), st);
                }
                frame.stroke(&Path::line(p(4.0, 16.0), p(10.0, 16.0)), st);
                // Nota musical.
                frame.stroke(&Path::line(p(18.5, 7.0), p(18.5, 16.5)), line(1.8));
                frame.fill(&Path::circle(p(16.5, 17.0), 2.3 * s), self.color);
            }
            Kind::Add => {
                frame.stroke(&Path::line(p(12.0, 5.0), p(12.0, 19.0)), line(2.0));
                frame.stroke(&Path::line(p(5.0, 12.0), p(19.0, 12.0)), line(2.0));
            }
            Kind::Close => {
                frame.stroke(&Path::line(p(6.0, 6.0), p(18.0, 18.0)), line(2.0));
                frame.stroke(&Path::line(p(18.0, 6.0), p(6.0, 18.0)), line(2.0));
            }
            Kind::Grip => {
                for y in [8.0, 12.0, 16.0] {
                    frame.stroke(&Path::line(p(6.0, y), p(18.0, y)), line(1.6));
                }
            }
            Kind::Home => {
                let st = line(1.9);
                frame.stroke(
                    &Path::new(|b| {
                        b.move_to(p(3.5, 11.5));
                        b.line_to(p(12.0, 4.5));
                        b.line_to(p(20.5, 11.5));
                        b.move_to(p(6.0, 9.5));
                        b.line_to(p(6.0, 19.5));
                        b.line_to(p(18.0, 19.5));
                        b.line_to(p(18.0, 9.5));
                    }),
                    st,
                );
                frame.fill(&rect(p(10.0, 13.5), 4.0 * s, 6.0 * s), self.color);
            }
            Kind::Import => {
                let st = line(1.9);
                frame.stroke(
                    &Path::new(|b| {
                        b.move_to(p(12.0, 4.0));
                        b.line_to(p(12.0, 14.5));
                        b.move_to(p(7.5, 10.5));
                        b.line_to(p(12.0, 15.0));
                        b.line_to(p(16.5, 10.5));
                        b.move_to(p(4.5, 15.0));
                        b.line_to(p(4.5, 19.5));
                        b.line_to(p(19.5, 19.5));
                        b.line_to(p(19.5, 15.0));
                    }),
                    st,
                );
            }
            Kind::Settings => {
                // Engranaje: contorno de 8 dientes trapezoidales y agujero.
                const TEETH: usize = 8;
                let (inner, outer) = (6.6, 9.4);
                let at = |deg: f32, r: f32| {
                    let (sin, cos) = deg.to_radians().sin_cos();
                    p(12.0 + r * cos, 12.0 + r * sin)
                };
                let step = 360.0 / TEETH as f32;
                let gear = Path::new(|b| {
                    for i in 0..TEETH {
                        let c = i as f32 * step;
                        let start = at(c - 13.0, inner);
                        if i == 0 {
                            b.move_to(start);
                        } else {
                            b.line_to(start);
                        }
                        b.line_to(at(c - 8.0, outer));
                        b.line_to(at(c + 8.0, outer));
                        b.line_to(at(c + 13.0, inner));
                        // Tramo del aro hasta el diente siguiente.
                        b.line_to(at(c + step / 2.0, inner));
                    }
                    b.close();
                });
                let mut st = line(1.8);
                st.line_join = stroke::LineJoin::Round;
                frame.stroke(&gear, st);
                frame.stroke(&Path::circle(p(12.0, 12.0), 2.8 * s), line(1.8));
            }
        }
        vec![frame.into_geometry()]
    }
}

fn rect(top_left: Point, w: f32, h: f32) -> Path {
    Path::rounded_rectangle(top_left, iced::Size::new(w, h), (1.0_f32).into())
}

/// Ícono suelto de `size` px.
pub fn icon<'a, Message: 'a>(kind: Kind, color: Color, size: f32) -> Element<'a, Message> {
    Canvas::new(Icon { kind, color })
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .into()
}

/// Botón con ícono.
pub fn icon_button<'a, Message: Clone + 'a>(
    kind: Kind,
    size: f32,
    on_press: Message,
) -> Element<'a, Message> {
    button(icon(kind, theme::colors().text, size))
        .on_press(on_press)
        .padding(6)
        .style(theme::icon_button)
        .into()
}

/// Botón de un modo que se prende y apaga (shuffle, repetir): acento si está prendido.
pub fn toggle_button<'a, Message: Clone + 'a>(
    kind: Kind,
    size: f32,
    on: bool,
    on_press: Message,
) -> Element<'a, Message> {
    let color = if on {
        theme::colors().accent
    } else {
        theme::colors().text_secondary
    };
    button(icon(kind, color, size))
        .on_press(on_press)
        .padding(6)
        .style(theme::icon_button)
        .into()
}

/// Ícono como texto, para filas dentro de listas con scroll.
///
/// El renderer por CPU (tiny-skia) de iced 0.14 a veces no repinta la zona de
/// un `canvas` que salió de la vista al hacer scroll y deja "fantasmas"; con
/// texto no pasa. Son caracteres que traen las fuentes de todos los sistemas.
pub fn glyph<'a, Message: 'a>(kind: Kind, color: Color, size: f32) -> Element<'a, Message> {
    let c = match kind {
        Kind::Add => "+",
        Kind::Close => "×",
        Kind::Grip => "≡",
        Kind::Volume => "♪",
        Kind::Repeat => "↻",
        _ => "•",
    };
    iced::widget::text(c)
        .size(size)
        .color(color)
        .width(Length::Fixed(size))
        .align_x(iced::alignment::Horizontal::Center)
        .into()
}

/// Tres puntos (más opciones). Son rectángulos redondeados, no un `canvas`,
/// para que no dejen restos al hacer scroll.
pub fn dots<'a, Message: 'a>(color: Color) -> Element<'a, Message> {
    let dot = || {
        iced::widget::container(iced::widget::Space::new())
            .width(3.5)
            .height(3.5)
            .style(move |_: &Theme| iced::widget::container::Style {
                background: Some(color.into()),
                border: iced::border::rounded(2),
                ..Default::default()
            })
            .into()
    };
    iced::widget::Row::with_children([dot(), dot(), dot()])
        .spacing(2.5)
        .height(14)
        .align_y(iced::Alignment::Center)
        .into()
}

/// Ondas quietas de la canción que suena: barritas de distinto alto. Son
/// rectángulos (no un `canvas`) para que no dejen restos al hacer scroll.
pub fn waves<'a, Message: 'a>() -> Element<'a, Message> {
    const HEIGHTS: [f32; 9] = [5.0, 9.0, 13.0, 8.0, 16.0, 11.0, 14.0, 7.0, 4.0];
    let c = theme::colors();
    let (from, to) = match c.look {
        theme::Look::Glass => (
            Color::from_rgb8(0x9F, 0xC2, 0xFF),
            Color::from_rgb8(0xC6, 0x9C, 0xFF),
        ),
        theme::Look::Glow => (Color::from_rgb8(0x6E, 0x9B, 0xFF), c.accent),
        _ => (c.accent, c.accent),
    };
    let n = HEIGHTS.len() as f32;
    let bars = HEIGHTS.iter().enumerate().map(|(i, &h)| {
        let t = i as f32 / (n - 1.0);
        let color = Color {
            r: from.r + (to.r - from.r) * t,
            g: from.g + (to.g - from.g) * t,
            b: from.b + (to.b - from.b) * t,
            a: 1.0,
        };
        iced::widget::container(iced::widget::Space::new())
            .width(2)
            .height(h)
            .style(move |_: &Theme| iced::widget::container::Style {
                background: Some(color.into()),
                border: iced::border::rounded(1),
                ..Default::default()
            })
            .into()
    });
    iced::widget::Row::with_children(bars)
        .spacing(2)
        .height(18)
        .align_y(iced::Alignment::Center)
        .into()
}

/// [`waves`] si `playing`; si no, nada.
pub fn waves_if<'a, Message: 'a>(playing: bool) -> Element<'a, Message> {
    if playing {
        waves()
    } else {
        iced::widget::Space::new().width(0).into()
    }
}

/// Logo de Surco en vectorial: la forma negra irregular con borde, el
/// vinilo y el brazo, con el acento del tema (el celeste del original es el
/// acento aclarado; sin degradados en Minimal). Es el mismo dibujo que
/// `packaging/icons/surco-logo.png`, en coordenadas de esa imagen
/// (1024×1024), así se ve nítido en cualquier tamaño.
struct Logo {
    accent: Color,
    /// Sin degradados (tema Minimal).
    flat: bool,
}

/// Borde de la forma (línea central del trazo), en coordenadas de 1024.
const LOGO_SHAPE: [(f32, f32); 12] = [
    (876.0, 107.0),
    (548.0, 214.0),
    (490.0, 196.0),
    (432.0, 183.0),
    (340.0, 170.0),
    (247.0, 172.0),
    (157.0, 190.0),
    (186.0, 319.0),
    (128.0, 891.0),
    (516.0, 895.0),
    (879.0, 749.0),
    (819.0, 573.0),
];

impl<Message> canvas::Program<Message> for Logo {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        use canvas::gradient::Linear;
        use iced::Radians;
        let mut frame = Frame::new(renderer, bounds.size());
        // Cuadrado de 870 alrededor de la forma (como los íconos).
        let k = bounds.width.min(bounds.height) / 870.0;
        let p = |x: f32, y: f32| Point::new((x - 71.5) * k, (y - 66.0) * k);
        let c = p(512.0, 512.0);
        let a = self.accent;
        let light = Color {
            r: a.r + (1.0 - a.r) * 0.35,
            g: a.g + (1.0 - a.g) * 0.35,
            b: a.b + (1.0 - a.b) * 0.35,
            a: 1.0,
        };
        let mix = |t: f32| {
            if self.flat {
                a
            } else {
                Color {
                    r: a.r + (light.r - a.r) * t,
                    g: a.g + (light.g - a.g) * t,
                    b: a.b + (light.b - a.b) * t,
                    a: 1.0,
                }
            }
        };
        let gradient = |x1: f32, y1: f32, x2: f32, y2: f32| {
            if self.flat {
                return canvas::Style::Solid(a);
            }
            canvas::Style::Gradient(canvas::Gradient::Linear(
                Linear::new(p(x1, y1), p(x2, y2))
                    .add_stop(0.0, light)
                    .add_stop(1.0, a),
            ))
        };
        // En tamaños chicos los trazos no bajan de un mínimo visible.
        let line = |style: canvas::Style, w: f32, min: f32| Stroke {
            style,
            width: (w * k).max(min),
            line_cap: stroke::LineCap::Round,
            line_join: stroke::LineJoin::Round,
            ..Stroke::default()
        };
        let fill = Color::from_rgb8(0x13, 0x17, 0x1C);
        let shape = Path::new(|b| {
            let (x, y) = LOGO_SHAPE[0];
            b.move_to(p(x, y));
            for &(x, y) in &LOGO_SHAPE[1..] {
                b.line_to(p(x, y));
            }
            b.close();
        });
        frame.fill(&shape, fill);

        let arc = |r: f32, from: f32, to: f32| {
            Path::new(|b| {
                b.arc(path::Arc {
                    center: c,
                    radius: r * k,
                    start_angle: Radians(from.to_radians()),
                    end_angle: Radians(to.to_radians()),
                });
            })
        };
        let groove = canvas::Style::Solid(mix(0.5));
        // En tamaños chicos (la barra lateral) van menos surcos: con todos,
        // las líneas se pegan y el disco se ve sucio.
        let small = k < 0.05;
        if !small {
            // Surco de afuera: solo lo que cae adentro de la forma.
            frame.stroke(&arc(328.0, 15.5, 260.5), line(groove, 8.0, 0.7));
            frame.stroke(&arc(328.0, 286.0, 349.5), line(groove, 8.0, 0.7));
        }
        frame.stroke(&Path::circle(c, 272.0 * k), line(groove, 7.0, 0.7));
        if !small {
            let short = canvas::Style::Solid(Color { a: 0.8, ..a });
            frame.stroke(&arc(216.0, 0.0, 58.0), line(short, 6.0, 0.6));
            frame.stroke(&arc(216.0, 180.0, 236.0), line(short, 6.0, 0.6));
        }
        // Etiqueta y eje.
        frame.stroke(
            &Path::circle(c, 144.0 * k),
            line(gradient(400.0, 400.0, 624.0, 624.0), 13.0, 1.0),
        );
        frame.stroke(
            &Path::circle(c, 32.0 * k),
            line(canvas::Style::Solid(mix(0.3)), 10.0, 0.8),
        );
        // Brazo y cápsula.
        let arm = Path::new(|b| {
            b.move_to(p(798.0, 132.0));
            b.line_to(p(758.0, 290.0));
            b.quadratic_curve_to(p(750.0, 330.0), p(700.0, 378.0));
        });
        frame.stroke(&arm, line(gradient(800.0, 130.0, 700.0, 380.0), 16.0, 1.1));
        let head = Path::new(|b| {
            b.move_to(p(615.0, 384.0));
            b.line_to(p(674.0, 328.0));
            b.line_to(p(706.0, 361.0));
            b.line_to(p(647.0, 417.0));
            b.close();
        });
        frame.fill(&head, fill);
        frame.stroke(
            &head,
            Stroke {
                line_join: stroke::LineJoin::Miter,
                ..line(canvas::Style::Solid(mix(0.85)), 10.0, 0.8)
            },
        );
        // El borde va arriba, así tapa las puntas de los surcos.
        frame.stroke(&shape, line(canvas::Style::Solid(a), 21.0, 1.2));
        vec![frame.into_geometry()]
    }
}

/// Logo de Surco de `size` px, con el acento del tema.
pub fn logo<'a, Message: 'a>(size: f32) -> Element<'a, Message> {
    Canvas::new(Logo {
        accent: theme::colors().accent,
        flat: theme::minimal(),
    })
    .width(Length::Fixed(size))
    .height(Length::Fixed(size))
    .into()
}
