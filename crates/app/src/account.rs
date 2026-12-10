//! Cuenta (opcional) para llevar playlists, favoritas, historial y gustos a
//! otros equipos. Sin cuenta Surco anda igual: todo vive en la base local.
//!
//! Se entra con un código que llega al mail (Supabase Auth). La sesión se
//! guarda en `<datos>/cuenta.json` (solo legible por el usuario en Linux y
//! macOS). Mientras hay sesión, cada [`TICK`] se mira si hay algo por subir
//! y, si no, cada [`EVERY`] se trae lo nuevo; el trabajo lo hace
//! [`surco_sync::sync`] con una conexión propia a la base.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced::widget::{button, column, container, row, text, text_input, Space};
use iced::{Alignment, Element, Length, Task};
use surco_storage::{Store, SYNC_TABLES};
use surco_sync::{Client, Config, Error, Report, Session};

use crate::playback::TrackRes;
use crate::{theme, Message, Notice, Surco};

/// Proyecto de Supabase de Surco. La clave es la pública: lo que protege
/// los datos son las reglas por usuario (RLS) del servidor.
const URL: &str = "https://toctkkrstlzzncgyvctl.supabase.co";
const KEY: &str = "sb_publishable_HZpsXBr5Mxyv1ZFnecG1QA_Q20Mlasp";

/// Cada cuánto se mira si hay algo por subir.
pub const TICK: Duration = Duration::from_secs(15);
/// Cada cuánto se trae lo nuevo aunque no haya cambios acá.
const EVERY: Duration = Duration::from_secs(5 * 60);
/// Espera máxima entre reintentos después de un error.
const MAX_BACKOFF: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, Clone)]
pub enum AccountMsg {
    Email(String),
    Code(String),
    SendCode,
    CodeSent(Result<LinkWait, String>),
    /// Se abrió el link del mail (`u64`: a qué pedido corresponde).
    Linked(u64, Result<Session, String>),
    /// Volver a escribir el mail.
    Back,
    Verify,
    Verified(Result<Session, String>),
    SyncNow,
    Tick,
    Synced(Box<SyncResult>),
    SignOut,
    AskDelete(bool),
    DeleteCloud,
    Deleted(Result<(), String>),
}

type LinkRx = tokio::sync::oneshot::Receiver<Result<Session, String>>;

/// La espera del link del mail, para recibirla una sola vez.
#[derive(Debug, Clone)]
pub struct LinkWait(std::sync::Arc<std::sync::Mutex<Option<LinkRx>>>);

#[derive(Debug, Clone)]
pub struct SyncResult {
    /// La sesión, renovada si hizo falta.
    session: Session,
    outcome: Result<Report, SyncError>,
}

#[derive(Debug, Clone)]
enum SyncError {
    SignedOut,
    Paused,
    Other(String),
}

/// Paso del login.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Step {
    #[default]
    Email,
    /// Se mandó el código; falta escribirlo.
    Code,
}

#[derive(Debug, Default)]
pub struct Account {
    session: Option<Session>,
    email: String,
    code: String,
    step: Step,
    /// Esperando al servidor (mandar código, entrar, borrar).
    busy: bool,
    error: Option<String>,
    syncing: bool,
    last_sync: Option<Instant>,
    last_attempt: Option<Instant>,
    failures: u32,
    sync_error: Option<String>,
    paused: bool,
    confirm_delete: bool,
    /// Sube con cada mail pedido: el link de un pedido viejo no cuenta.
    link_gen: u64,
}

pub(crate) fn client() -> Client {
    Client::new(Config {
        url: std::env::var("SURCO_SUPABASE_URL").unwrap_or_else(|_| URL.into()),
        key: std::env::var("SURCO_SUPABASE_KEY").unwrap_or_else(|_| KEY.into()),
    })
}

fn session_path() -> Option<PathBuf> {
    crate::data_dir().map(|d| d.join("cuenta.json"))
}

fn load_session() -> Option<Session> {
    let text = std::fs::read_to_string(session_path()?).ok()?;
    serde_json::from_str(&text).ok()
}

fn save_session(s: &Session) {
    let Some(path) = session_path() else { return };
    let Ok(json) = serde_json::to_string(s) else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = write_private(&path, &json) {
        tracing::warn!(error = %e, "guardar la sesión de la cuenta");
    }
}

#[cfg(unix)]
fn write_private(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    f.write_all(text.as_bytes())
}

#[cfg(not(unix))]
fn write_private(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    // En Windows la carpeta de datos (%APPDATA%) ya es solo del usuario.
    std::fs::write(path, text)
}

fn forget_session() {
    if let Some(p) = session_path() {
        let _ = std::fs::remove_file(p);
    }
}

fn valid_email(e: &str) -> bool {
    let e = e.trim();
    matches!(e.split_once('@'), Some((a, b)) if !a.is_empty() && b.contains('.') && !e.contains(' '))
}

/// Mensaje para el usuario a partir de un error de la nube.
pub(crate) fn human(e: &Error) -> String {
    match e {
        Error::Network(_) => tr!(
            "No hay conexión con la nube.",
            "Can't reach the cloud."
        )
        .into(),
        Error::Paused => tr!(
            "La nube está en pausa (pasó una semana sin uso). Se reactiva desde el panel de Supabase.",
            "The cloud is paused (a week without use). It can be resumed from the Supabase dashboard."
        )
        .into(),
        Error::SignedOut => tr!(
            "La sesión venció: volvé a entrar.",
            "Your session expired: sign in again."
        )
        .into(),
        Error::Api { status: 429, .. } => tr!(
            "Demasiados intentos. Probá de nuevo en unos minutos.",
            "Too many attempts. Try again in a few minutes."
        )
        .into(),
        Error::Api { message, .. } if message.to_lowercase().contains("expired")
            || message.to_lowercase().contains("invalid") =>
        {
            tr!(
                "El código no es correcto o venció.",
                "The code is wrong or expired."
            )
            .into()
        }
        e => e.to_string(),
    }
}

impl Account {
    /// Carga la sesión guardada (si hay).
    pub fn load() -> Self {
        let session = load_session();
        Self {
            email: session
                .as_ref()
                .map(|s| s.email.clone())
                .unwrap_or_default(),
            session,
            ..Self::default()
        }
    }

    pub fn signed_in(&self) -> bool {
        self.session.is_some()
    }

    /// La sesión abierta (para compartir playlists).
    pub(crate) fn session(&self) -> Option<Session> {
        self.session.clone()
    }

    /// Se renovó la sesión fuera de la sincronización: se guarda la nueva.
    pub(crate) fn renewed(&mut self, s: Session) {
        if self
            .session
            .as_ref()
            .is_some_and(|o| o.user_id == s.user_id && *o != s)
        {
            save_session(&s);
            self.session = Some(s);
        }
    }

    /// Toca sincronizar: hay cambios por subir o pasó [`EVERY`], y no se está
    /// esperando después de un error.
    fn due(&self, has_dirty: bool) -> bool {
        if self.session.is_none() || self.syncing {
            return false;
        }
        let since = |t: Option<Instant>| t.map(|t| t.elapsed());
        if self.failures > 0 {
            let wait = Duration::from_secs(30 * 2u64.pow(self.failures.min(4))).min(MAX_BACKOFF);
            return since(self.last_attempt).is_none_or(|e| e >= wait);
        }
        has_dirty || since(self.last_sync).is_none_or(|e| e >= EVERY)
    }
}

impl Surco {
    pub(crate) fn account_update(&mut self, msg: AccountMsg) -> Task<Message> {
        let a = &mut self.account;
        match msg {
            AccountMsg::Email(e) => {
                a.email = e;
                a.error = None;
            }
            AccountMsg::Code(c) => {
                a.code = c.chars().filter(|c| c.is_ascii_digit()).take(10).collect();
                a.error = None;
            }
            AccountMsg::Back => {
                a.step = Step::Email;
                a.code.clear();
                a.error = None;
            }
            AccountMsg::SendCode => {
                if !valid_email(&a.email) {
                    a.error = Some(
                        tr!(
                            "Ese mail no parece válido.",
                            "That email doesn't look right."
                        )
                        .into(),
                    );
                    return Task::none();
                }
                a.busy = true;
                a.error = None;
                let email = a.email.trim().to_owned();
                return Task::perform(
                    async move {
                        // Se escucha el link antes de mandar el mail.
                        let (listener, url) =
                            surco_sync::link::bind().await.map_err(|e| human(&e))?;
                        let c = client();
                        c.send_code(&email, Some(&url))
                            .await
                            .map_err(|e| human(&e))?;
                        let (tx, rx) = tokio::sync::oneshot::channel();
                        tokio::spawn(async move {
                            let r = surco_sync::link::wait(&c, listener)
                                .await
                                .map_err(|e| human(&e));
                            let _ = tx.send(r);
                        });
                        Ok(LinkWait(std::sync::Arc::new(std::sync::Mutex::new(Some(
                            rx,
                        )))))
                    },
                    |r| Message::Account(AccountMsg::CodeSent(r)),
                );
            }
            AccountMsg::CodeSent(r) => {
                a.busy = false;
                match r {
                    Ok(wait) => {
                        a.step = Step::Code;
                        a.code.clear();
                        a.link_gen += 1;
                        let generation = a.link_gen;
                        let rx = wait.0.lock().ok().and_then(|mut r| r.take());
                        if let Some(rx) = rx {
                            return Task::perform(
                                async move { rx.await.unwrap_or_else(|_| Err("cancelado".into())) },
                                move |r| Message::Account(AccountMsg::Linked(generation, r)),
                            );
                        }
                    }
                    Err(e) => a.error = Some(e),
                }
            }
            AccountMsg::Linked(generation, r) => {
                // Un link viejo, o ya se entró con el código.
                if generation != a.link_gen || a.session.is_some() || a.step != Step::Code {
                    return Task::none();
                }
                return self.account_update(AccountMsg::Verified(r));
            }
            AccountMsg::Verify => {
                if a.code.len() < 6 {
                    return Task::none();
                }
                a.busy = true;
                a.error = None;
                let (email, code) = (a.email.trim().to_owned(), a.code.clone());
                return Task::perform(
                    async move {
                        client()
                            .verify_code(&email, &code)
                            .await
                            .map_err(|e| human(&e))
                    },
                    |r| Message::Account(AccountMsg::Verified(r)),
                );
            }
            AccountMsg::Verified(r) => {
                a.busy = false;
                match r {
                    Ok(s) => {
                        save_session(&s);
                        a.email = s.email.clone();
                        a.session = Some(s);
                        a.step = Step::Email;
                        a.code.clear();
                        a.failures = 0;
                        a.last_sync = None;
                        let email = a.email.clone();
                        self.notice = Some(Notice {
                            error: false,
                            text: trf!("Entraste como {email}.", "Signed in as {email}."),
                        });
                        return self.start_sync();
                    }
                    Err(e) => a.error = Some(e),
                }
            }
            AccountMsg::SyncNow => {
                a.failures = 0;
                a.last_sync = None;
                return self.start_sync();
            }
            AccountMsg::Tick => {
                let dirty = self
                    .store
                    .as_ref()
                    .and_then(|s| s.has_dirty().ok())
                    .unwrap_or(false);
                if self.account.due(dirty) {
                    return self.start_sync();
                }
            }
            AccountMsg::Synced(r) => return self.on_synced(*r),
            AccountMsg::SignOut => {
                let session = a.session.take();
                *a = Account {
                    email: a.email.clone(),
                    ..Account::default()
                };
                forget_session();
                if let Some(store) = &mut self.store {
                    if let Err(e) = store.sync_end() {
                        tracing::warn!(error = %e, "olvidar el estado de sincronización");
                    }
                }
                if let Some(s) = session {
                    return Task::perform(
                        async move {
                            let _ = client().sign_out(&s).await;
                        },
                        |()| Message::Tick,
                    );
                }
            }
            AccountMsg::AskDelete(v) => a.confirm_delete = v,
            AccountMsg::DeleteCloud => {
                let Some(s) = a.session.clone() else {
                    return Task::none();
                };
                a.confirm_delete = false;
                a.busy = true;
                return Task::perform(
                    async move {
                        let c = client();
                        let s = if s.expiring() {
                            c.refresh(&s).await
                        } else {
                            Ok(s)
                        };
                        match s {
                            Ok(s) => c.rpc(&s, "delete_my_account").await.map_err(|e| human(&e)),
                            Err(e) => Err(human(&e)),
                        }
                    },
                    |r| Message::Account(AccountMsg::Deleted(r)),
                );
            }
            AccountMsg::Deleted(r) => {
                a.busy = false;
                match r {
                    Ok(()) => {
                        let task = self.account_update(AccountMsg::SignOut);
                        self.notice = Some(Notice {
                            error: false,
                            text: tr!(
                                "Se borraron tu cuenta y tus datos de la nube. Lo de este equipo quedó.",
                                "Your account and cloud data were deleted. What's on this computer stays."
                            )
                            .into(),
                        });
                        return task;
                    }
                    Err(e) => a.error = Some(e),
                }
            }
        }
        Task::none()
    }

    /// Lanza una vuelta de sincronización en segundo plano.
    fn start_sync(&mut self) -> Task<Message> {
        let Some(mut session) = self.account.session.clone() else {
            return Task::none();
        };
        let Some(path) = crate::library::db_path() else {
            return Task::none();
        };
        self.account.syncing = true;
        self.account.last_attempt = Some(Instant::now());
        Task::perform(
            async move {
                let outcome = async {
                    let mut store = Store::open(&path).map_err(|e| Error::Local(e.to_string()))?;
                    store
                        .sync_begin(&session.user_id)
                        .map_err(|e| Error::Local(e.to_string()))?;
                    surco_sync::sync(&client(), &mut session, &mut store, SYNC_TABLES).await
                }
                .await
                .map_err(|e| match e {
                    Error::SignedOut => SyncError::SignedOut,
                    Error::Paused => SyncError::Paused,
                    e => SyncError::Other(human(&e)),
                });
                SyncResult { session, outcome }
            },
            |r| Message::Account(AccountMsg::Synced(Box::new(r))),
        )
    }

    fn on_synced(&mut self, r: SyncResult) -> Task<Message> {
        let a = &mut self.account;
        a.syncing = false;
        if a.session.is_none() {
            // Se cerró la sesión mientras sincronizaba.
            return Task::none();
        }
        if a.session.as_ref() != Some(&r.session) {
            save_session(&r.session);
            a.session = Some(r.session);
        }
        match r.outcome {
            Ok(report) => {
                a.failures = 0;
                a.paused = false;
                a.sync_error = None;
                a.last_sync = Some(Instant::now());
                if report.pushed + report.pulled > 0 {
                    tracing::info!(
                        subidas = report.pushed,
                        traidas = report.pulled,
                        cambios = ?report.changed,
                        "sincronizado"
                    );
                }
                let reload = self.reload_synced(&report.changed);
                Task::batch([reload, self.reshare()])
            }
            Err(SyncError::SignedOut) => {
                let task = self.account_update(AccountMsg::SignOut);
                self.account.error = Some(
                    tr!(
                        "La sesión venció: volvé a entrar.",
                        "Your session expired: sign in again."
                    )
                    .into(),
                );
                task
            }
            Err(SyncError::Paused) => {
                a.failures += 1;
                a.paused = true;
                a.sync_error = None;
                Task::none()
            }
            Err(SyncError::Other(e)) => {
                tracing::warn!(error = %e, "sincronizar");
                a.failures += 1;
                a.sync_error = Some(e);
                Task::none()
            }
        }
    }

    /// Vuelve a leer de la base lo que cambió con la sincronización.
    fn reload_synced(&mut self, changed: &[&str]) -> Task<Message> {
        if changed.is_empty() {
            return Task::none();
        }
        if changed.contains(&"settings") {
            self.load_settings();
        }
        if changed.contains(&"manual_matches") {
            if let Some(store) = &self.store {
                for (key, m) in store.matches().unwrap_or_default() {
                    self.resolutions.insert(key, TrackRes::Done(m));
                }
            }
            self.seed_resolver();
        }
        if changed.contains(&"playlists") {
            self.reload_playlists();
        }
        // Equipo nuevo con cuenta: ya trae los gustos de los otros, la
        // bienvenida sobra (y elegir ahí pisaría el tema de la cuenta).
        if self.screen == crate::Screen::Welcome
            && (changed.contains(&"settings") || changed.contains(&"playlists"))
        {
            return Task::batch([self.finish_welcome(), self.refresh_home()]);
        }
        self.refresh_home()
    }

    /// Recarga las playlists manteniendo la abierta y la que suena.
    pub(crate) fn reload_playlists(&mut self) {
        let Some(list) = self.store.as_ref().and_then(|s| s.playlists().ok()) else {
            return;
        };
        let id_at = |i: Option<usize>| -> Option<(String, usize)> {
            let (p, _) = self.playlists.get(i?)?;
            Some((p.id.clone(), p.tracks.len()))
        };
        let selected = id_at(self.selected);
        let origin = id_at(self.active.as_ref().and_then(|a| a.origin));
        self.playlists = list.into_iter().map(|p| (p.playlist, p.source)).collect();
        let find = |want: Option<(String, usize)>, same_len: bool| {
            let (id, len) = want?;
            self.playlists
                .iter()
                .position(|(p, _)| p.id == id && (!same_len || p.tracks.len() == len))
        };
        self.selected = find(selected, false);
        let origin = find(origin, true);
        if let Some(a) = &mut self.active {
            a.origin = origin;
        }
        if self.selected.is_none() && self.screen == crate::Screen::Library {
            self.screen = crate::Screen::Home;
        }
        // Lo que apuntaba a una posición puede no ser lo mismo.
        self.choosing = None;
        self.renaming = None;
        self.song_menu = None;
        self.playlist_menu = None;
        self.confirm_remove = None;
        self.drag = None;
    }

    /// Tarjeta de la cuenta en Ajustes.
    pub(crate) fn view_account(&self) -> Element<'_, Message> {
        let a = &self.account;
        let msg = Message::Account;
        let small = |s: String| text(s).size(theme::SIZE_S).style(theme::secondary_text);
        let error: Element<'_, Message> = match &a.error {
            Some(e) => text(e.clone())
                .size(theme::SIZE_S)
                .style(theme::error_text)
                .into(),
            None => Space::new().into(),
        };
        let Some(session) = &a.session else {
            let intro = small(
                tr!(
                    "Opcional. Con una cuenta, tus playlists, favoritas, historial y gustos (tema, idioma, ecualizador) pasan a tus otros equipos. El audio no se sube. Sin cuenta, Surco anda igual.",
                    "Optional. With an account, your playlists, favorites, history and taste (theme, language, equalizer) follow you to your other devices. Audio is never uploaded. Without an account, Surco works the same."
                )
                .into(),
            );
            let form: Element<'_, Message> = match a.step {
                Step::Email => row![
                    text_input(tr!("tu@mail.com", "you@mail.com"), &a.email)
                        .on_input(move |e| msg(AccountMsg::Email(e)))
                        .on_submit(msg(AccountMsg::SendCode))
                        .padding(8)
                        .size(theme::SIZE_S)
                        .style(theme::input),
                    button(text(tr!("Mandarme un código", "Send me a code")).size(theme::SIZE_S))
                        .on_press_maybe((!a.busy).then_some(msg(AccountMsg::SendCode)))
                        .padding([7, 14])
                        .style(theme::primary_button),
                ]
                .spacing(10)
                .align_y(Alignment::Center)
                .into(),
                Step::Code => {
                    let email = a.email.trim();
                    column![
                        small(trf!(
                            "Te mandamos un mail a {email}. Abrí el link en esta computadora y Surco entra solo. Si el mail trae un código, escribilo acá. Mirá también en spam.",
                            "We sent an email to {email}. Open the link on this computer and Surco signs in by itself. If the email has a code, type it here. Check spam too."
                        )),
                        row![
                            text_input("123456", &a.code)
                                .on_input(move |c| msg(AccountMsg::Code(c)))
                                .on_submit(msg(AccountMsg::Verify))
                                .padding(8)
                                .size(theme::SIZE_M)
                                .width(160)
                                .style(theme::input),
                            button(text(tr!("Entrar", "Sign in")).size(theme::SIZE_S))
                                .on_press_maybe(
                                    (!a.busy && a.code.len() >= 6)
                                        .then_some(msg(AccountMsg::Verify))
                                )
                                .padding([7, 14])
                                .style(theme::primary_button),
                            button(text(tr!("Usar otro mail", "Use another email")).size(theme::SIZE_S))
                                .on_press(msg(AccountMsg::Back))
                                .padding([7, 14])
                                .style(theme::ghost_button),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    ]
                    .spacing(8)
                    .into()
                }
            };
            return column![intro, form, error].spacing(12).into();
        };

        let status = if a.syncing {
            tr!("Sincronizando…", "Syncing…").to_owned()
        } else if a.paused {
            tr!(
                "La nube está en pausa (pasó una semana sin uso). Tus cambios quedan en este equipo y se suben cuando vuelva.",
                "The cloud is paused (a week without use). Your changes stay here and upload when it's back."
            )
            .to_owned()
        } else if let Some(e) = &a.sync_error {
            if crate::i18n::en() {
                format!("Couldn't sync: {e} It will retry on its own.")
            } else {
                format!("No se pudo sincronizar: {e} Se reintenta solo.")
            }
        } else {
            match a.last_sync.map(|t| t.elapsed().as_secs() / 60) {
                None => tr!("Todavía no se sincronizó.", "Not synced yet.").to_owned(),
                Some(0) => tr!("Sincronizado recién.", "Synced just now.").to_owned(),
                Some(1) => tr!("Sincronizado hace 1 minuto.", "Synced 1 minute ago.").to_owned(),
                Some(m) => trf!("Sincronizado hace {m} minutos.", "Synced {m} minutes ago."),
            }
        };
        let email = session.email.clone();
        let actions = row![
            button(text(tr!("Sincronizar ahora", "Sync now")).size(theme::SIZE_S))
                .on_press_maybe((!a.syncing).then_some(msg(AccountMsg::SyncNow)))
                .padding([7, 14])
                .style(theme::ghost_button),
            button(text(tr!("Cerrar sesión", "Sign out")).size(theme::SIZE_S))
                .on_press(msg(AccountMsg::SignOut))
                .padding([7, 14])
                .style(theme::ghost_button),
        ]
        .spacing(10);
        let delete: Element<'_, Message> = if a.confirm_delete {
            container(
                column![
                    text(tr!(
                        "¿Borrar tu cuenta y todo lo guardado en la nube? Lo de este equipo queda como está. No se puede deshacer.",
                        "Delete your account and everything saved in the cloud? What's on this computer stays. This can't be undone."
                    ))
                    .size(theme::SIZE_S),
                    row![
                        button(text(tr!("Cancelar", "Cancel")).size(theme::SIZE_S))
                            .on_press(msg(AccountMsg::AskDelete(false)))
                            .padding([7, 14])
                            .style(theme::ghost_button),
                        button(text(tr!("Borrar", "Delete")).size(theme::SIZE_S))
                            .on_press_maybe((!a.busy).then_some(msg(AccountMsg::DeleteCloud)))
                            .padding([7, 14])
                            .style(theme::danger_button),
                    ]
                    .spacing(10),
                ]
                .spacing(10),
            )
            .padding(12)
            .width(Length::Fill)
            .style(theme::inset)
            .into()
        } else {
            button(
                text(tr!("Borrar mis datos de la nube", "Delete my cloud data"))
                    .size(theme::SIZE_S)
                    .style(theme::error_text),
            )
            .on_press(msg(AccountMsg::AskDelete(true)))
            .padding([7, 0])
            .style(theme::plain_button)
            .into()
        };
        column![
            column![
                text(trf!("Conectado como {email}", "Signed in as {email}")).size(theme::SIZE_M),
                small(status),
            ]
            .spacing(4),
            actions,
            delete,
            error,
        ]
        .spacing(12)
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emails() {
        assert!(valid_email("yo@mail.com"));
        assert!(valid_email("  yo@mail.com "));
        assert!(!valid_email("yo@mail"));
        assert!(!valid_email("@mail.com"));
        assert!(!valid_email("yo mail@x.com"));
    }

    #[test]
    fn waits_after_errors() {
        let mut a = Account {
            session: Some(Session {
                user_id: "u".into(),
                email: "e".into(),
                access_token: "a".into(),
                refresh_token: "r".into(),
                expires_at: 0,
            }),
            ..Account::default()
        };
        assert!(a.due(false), "primera vez");
        a.last_sync = Some(Instant::now());
        assert!(!a.due(false));
        assert!(a.due(true), "hay cambios");
        a.failures = 1;
        a.last_attempt = Some(Instant::now());
        assert!(!a.due(true), "espera después de un error");
    }
}
