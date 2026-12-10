//! Elegir a mano el video de una canción: buscar con otras palabras o pegar
//! el link de YouTube. Sirve sobre todo para las que quedaron "sin match",
//! pero va en el mismo selector que "cambiar el video".

use iced::widget::{button, row, text, text_input, Id};
use iced::{Alignment, Element, Length, Task};
use surco_core::Track;
use surco_resolver::{cache_key, rank, Candidate, Scored};

use crate::playback::TrackRes;
use crate::{theme, Message, Surco, RUNTIME};

/// Campo de búsqueda del selector (para ponerle el foco al abrirlo).
pub const PICK_INPUT: &str = "pick-input";

/// Estado de la búsqueda a mano.
#[derive(Debug, Default)]
pub struct Pick {
    /// Lo escrito: palabras o un link de YouTube.
    pub query: String,
    /// Resultado de la última búsqueda (`Err`: texto para mostrar).
    pub results: Option<Result<Vec<Scored>, String>>,
    /// Hay una búsqueda andando.
    pub busy: bool,
    /// Se volvieron a buscar los candidatos de la canción y no hubo suerte.
    pub research_failed: bool,
}

/// Mensajes del selector.
#[derive(Debug, Clone)]
pub enum PickMsg {
    Query(String),
    Search,
    /// Resultados de la búsqueda de `query`.
    Found(String, Result<Vec<Scored>, String>),
}

impl Surco {
    /// Se abrió el selector para la canción `at`: empieza con la búsqueda
    /// armada (título y artistas) y sin resultados.
    pub(crate) fn reset_pick(&mut self, at: (usize, usize)) -> Task<Message> {
        self.pick = Pick {
            query: self
                .track(at)
                .map(surco_resolver::manual_query)
                .unwrap_or_default(),
            ..Pick::default()
        };
        iced::widget::operation::focus(Id::new(PICK_INPUT))
    }

    pub(crate) fn on_pick(&mut self, msg: PickMsg) -> Task<Message> {
        match msg {
            PickMsg::Query(q) => {
                self.pick.query = q;
                Task::none()
            }
            PickMsg::Search => self.pick_search(),
            PickMsg::Found(query, result) => {
                if query == self.pick.query.trim() {
                    self.pick.busy = false;
                    self.pick.results = Some(result);
                }
                Task::none()
            }
        }
    }

    fn pick_search(&mut self) -> Task<Message> {
        let query = self.pick.query.trim().to_owned();
        let track = self.choosing.and_then(|at| self.track(at)).cloned();
        let (false, Some(track), Some(resolver), Some(rt)) = (
            query.is_empty(),
            track,
            self.resolver.clone(),
            RUNTIME.get(),
        ) else {
            return Task::none();
        };
        self.pick.busy = true;
        self.pick.results = None;
        let q = query.clone();
        let job = rt.spawn(async move {
            if let Some(id) = surco_provider::youtube_video_id(&q) {
                return Ok(rank(&track, vec![video_from_link(&id).await]));
            }
            resolver.search_for(&track, &q).await.map_err(|e| match e {
                surco_resolver::Error::NoResults => tr!(
                    "No encontramos nada con eso. Probá con otras palabras.",
                    "Nothing found. Try other words."
                )
                .to_owned(),
                e => crate::errors::short(&e.to_string()),
            })
        });
        Task::perform(
            async move {
                job.await
                    .unwrap_or_else(|e| Err(crate::errors::short(&e.to_string())))
            },
            move |r| Message::Pick(PickMsg::Found(query.clone(), r)),
        )
    }

    /// Candidato elegido en el selector: de la búsqueda a mano o de los que
    /// encontró Surco.
    pub(crate) fn picked_candidate(&self, track: &Track, id: &str) -> Option<Candidate> {
        let from_search = self
            .pick
            .results
            .as_ref()
            .and_then(|r| r.as_ref().ok())
            .and_then(|list| list.iter().find(|c| c.candidate.id == id));
        let from_match = match self.resolutions.get(&cache_key(track)) {
            Some(TrackRes::Done(m)) => m.candidates.iter().find(|c| c.candidate.id == id),
            _ => None,
        };
        from_search.or(from_match).map(|c| c.candidate.clone())
    }

    /// Campo para buscar a mano, con su botón.
    pub(crate) fn pick_field(&self) -> Element<'_, Message> {
        let ready = !self.pick.busy && !self.pick.query.trim().is_empty();
        row![
            text_input(
                tr!(
                    "Buscá con otras palabras o pegá un link de YouTube",
                    "Search with other words or paste a YouTube link"
                ),
                &self.pick.query,
            )
            .id(Id::new(PICK_INPUT))
            .on_input(|q| Message::Pick(PickMsg::Query(q)))
            .on_submit(Message::Pick(PickMsg::Search))
            .padding([6, 10])
            .size(theme::SIZE_S)
            .style(theme::input),
            button(text(tr!("Buscar", "Search")).size(theme::SIZE_S))
                .on_press_maybe(ready.then_some(Message::Pick(PickMsg::Search)))
                .padding([6, 14])
                .style(theme::primary_button),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
    }

    /// Texto bajo el campo cuando no hay lista para mostrar.
    pub(crate) fn pick_status(
        &self,
        failed: bool,
        researching: bool,
    ) -> Option<Element<'_, Message>> {
        let line = |s: String, error: bool| -> Element<'_, Message> {
            text(s)
                .size(theme::SIZE_S)
                .style(if error {
                    theme::error_text
                } else {
                    theme::secondary_text
                })
                .width(Length::Fill)
                .into()
        };
        if self.pick.busy {
            return Some(line(tr!("Buscando…", "Searching…").into(), false));
        }
        match &self.pick.results {
            Some(Err(e)) => return Some(line(e.clone(), true)),
            Some(Ok(_)) => return None,
            None => {}
        }
        if researching {
            return Some(line(
                tr!("Buscando otros videos…", "Looking for other videos…").into(),
                false,
            ));
        }
        (failed || self.pick.research_failed).then(|| {
            line(
                tr!(
                    "No la encontramos en YouTube. Buscala con otras palabras o pegá el link del video.",
                    "We couldn't find it on YouTube. Search with other words or paste the video's link."
                )
                .into(),
                false,
            )
        })
    }
}

/// Candidato para un link pegado. Si YouTube no da el título, igual sirve:
/// lo que importa es el ID.
async fn video_from_link(id: &str) -> Candidate {
    match surco_provider::innertube::video_info(id).await {
        Ok(r) => Candidate {
            id: r.id,
            title: r.title,
            channel: r.channel,
            duration_secs: r.duration.map(|d| d.as_secs_f64()),
            views: r.views,
        },
        Err(e) => {
            tracing::warn!(error = %e, "no pude leer los datos del video del link");
            Candidate {
                id: id.to_owned(),
                title: format!("youtu.be/{id}"),
                channel: None,
                duration_secs: None,
                views: None,
            }
        }
    }
}
