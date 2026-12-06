//! Cuenta de Google (opcional) para los videos con restricción de edad.
//!
//! La app abre la página de Google en una vista web, el usuario entra con
//! su cuenta y la app pasa las cookies de youtube.com a
//! [`Core::set_youtube_session`]. La app las guarda en el almacenamiento
//! seguro del sistema (Keystore en Android, Llavero en iPhone); el núcleo
//! no las escribe en disco.
//!
//! Solo se usan para los videos que YouTube no da sin una cuenta mayor de
//! edad (ver [`surco_provider::logged`]).

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use surco_provider::logged::{JsEngine, LoggedPlayer, Session};
use surco_provider::StreamInfo;

use crate::{Core, Result, SurcoError};

/// Lo que el núcleo necesita de la app para la cuenta de Google.
#[uniffi::export(callback_interface)]
pub trait YoutubeBridge: Send + Sync {
    /// Corre `script` en el motor de JavaScript del sistema y devuelve el
    /// valor de su última expresión (un texto). Si falla, devuelve
    /// `{"type":"error","error":"<detalle>"}`. Se llama desde un hilo
    /// aparte: puede bloquear.
    fn evaluate_js(&self, script: String) -> String;
    /// YouTube renovó las cookies: guardarlas en lugar de las anteriores.
    fn save_session(&self, cookies: String);
}

struct Engine(Arc<dyn YoutubeBridge>);

impl JsEngine for Engine {
    fn evaluate(&self, script: &str) -> std::result::Result<String, String> {
        Ok(self.0.evaluate_js(script.to_owned()))
    }
}

/// Estado de la cuenta de Google dentro del núcleo.
#[derive(Default)]
pub(crate) struct Youtube {
    session: Mutex<Option<Arc<Session>>>,
    bridge: Mutex<Option<Arc<dyn YoutubeBridge>>>,
    player: Mutex<Option<Arc<LoggedPlayer>>>,
    /// Videos que YouTube solo da con una cuenta mayor de edad.
    age_gated: Mutex<HashSet<String>>,
}

/// ¿Las cookies (`a=1; b=2`) traen una sesión de YouTube abierta? La app
/// lo mira al terminar el login en la vista web.
#[uniffi::export]
pub fn youtube_session_valid(cookies: String) -> bool {
    Session::from_header(&cookies).is_some()
}

/// Página de Google para entrar a YouTube (vuelve a youtube.com).
#[uniffi::export]
pub fn youtube_sign_in_url() -> String {
    "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fwww.youtube.com%2F".into()
}

const NO_SESSION: &str = "Video con restricción de edad: entrá con Google en Ajustes";

impl Youtube {
    pub(crate) fn is_age_gated(&self, video: &str) -> bool {
        self.age_gated.lock().is_ok_and(|s| s.contains(video))
    }

    pub(crate) fn mark_age_gated(&self, video: &str, reason: &str) {
        tracing::info!(video, reason, "video con restricción de edad");
        if let Ok(mut s) = self.age_gated.lock() {
            s.insert(video.to_owned());
        }
    }
}

#[uniffi::export]
impl Core {
    /// Conecta el motor de JavaScript y el guardado de la sesión. La app la
    /// llama una vez al abrir.
    pub fn set_youtube_bridge(&self, bridge: Box<dyn YoutubeBridge>) {
        let bridge: Arc<dyn YoutubeBridge> = Arc::from(bridge);
        let player = LoggedPlayer::new(
            Arc::new(Engine(Arc::clone(&bridge))),
            surco_provider::logged::cache_dir_in(&self.dir),
        );
        if let Ok(mut b) = self.youtube.bridge.lock() {
            *b = Some(bridge);
        }
        if let Ok(mut p) = self.youtube.player.lock() {
            *p = Some(Arc::new(player));
        }
    }

    /// Pone (o saca, con `None`) la sesión de YouTube. Devuelve `true` si
    /// las cookies traen una sesión abierta.
    pub fn set_youtube_session(&self, cookies: Option<String>) -> bool {
        let session = cookies
            .as_deref()
            .and_then(Session::from_header)
            .map(Arc::new);
        let ok = session.is_some();
        tracing::info!(conectada = ok, "sesión de YouTube");
        if let Ok(mut s) = self.youtube.session.lock() {
            *s = session;
        }
        // Las URLs de los videos +18 eran de la sesión anterior.
        if let (Ok(gated), Ok(mut urls)) = (self.youtube.age_gated.lock(), self.urls.lock()) {
            urls.retain(|k, _| !gated.contains(k));
        }
        ok
    }

    /// ¿Hay una sesión de YouTube puesta?
    pub fn youtube_signed_in(&self) -> bool {
        self.youtube.session.lock().is_ok_and(|s| s.is_some())
    }
}

impl Core {
    /// URL del audio de un video con restricción de edad, con la sesión.
    pub(crate) async fn logged_stream(&self, video: &str) -> Result<StreamInfo> {
        let session = self.youtube.session.lock().ok().and_then(|s| s.clone());
        let player = self.youtube.player.lock().ok().and_then(|p| p.clone());
        let (Some(session), Some(player)) = (session, player) else {
            return Err(SurcoError::Network(NO_SESSION.into()));
        };
        let (info, renewed) = player
            .stream_info(&self.stream_http, &session, video)
            .await?;
        tracing::info!(video, "URL del audio con la sesión de YouTube");
        if renewed {
            let bridge = self.youtube.bridge.lock().ok().and_then(|b| b.clone());
            if let Some(bridge) = bridge {
                let cookies = session.header();
                // Que la app guarde fuera de este hilo de tokio.
                let _ = tokio::task::spawn_blocking(move || bridge.save_session(cookies)).await;
            }
        }
        Ok(info)
    }
}
