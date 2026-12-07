//! Sesión de YouTube (opcional) para escuchar videos con restricción de
//! edad. Es la cuenta de Google del usuario, no la cuenta de Surco.
//!
//! Dos formas de conectarla, las dos con el login real de Google (ver
//! [`surco_provider::login`]):
//!
//! - Desde el navegador: el usuario entra a youtube.com en su navegador y
//!   yt-dlp lee la sesión de ahí cada vez. Surco solo guarda qué navegador
//!   (ajuste `youtube_login` = `navegador:firefox`).
//! - Con un `cookies.txt`: se queda solo con las cookies de YouTube y
//!   Google y las guarda cifradas (ChaCha20-Poly1305) en
//!   `<datos>/sesion-youtube.bin`. La clave vive en el llavero del sistema
//!   (Llavero de macOS, Administrador de credenciales de Windows, Secret
//!   Service en Linux): sin el llavero el archivo no sirve de nada.
//!
//! La sesión se usa solo para los videos que YouTube no da sin cuenta.

use std::path::PathBuf;
use std::sync::Mutex;

use chacha20poly1305::aead::{Aead, AeadCore, KeyInit, OsRng, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use iced::widget::{button, column, row, text, Space};
use iced::{Alignment, Element, Task};
use surco_provider::login::{is_logged_in, youtube_only};
use surco_provider::{JarSaver, Login};

use crate::{theme, Message, Surco};

/// Ajuste con la forma de conectar: `navegador:<nombre>` o `archivo`.
const SETTING: &str = "youtube_login";
const FILE_SETTING: &str = "archivo";
const BROWSER_PREFIX: &str = "navegador:";

/// Entrada del llavero con la clave del archivo cifrado.
const KEYRING_SERVICE: &str = "Surco";
const KEYRING_USER: &str = "sesion-youtube";
/// Datos asociados del cifrado (versión del formato).
const AAD: &[u8] = b"surco-sesion-youtube-v1";
const NONCE_LEN: usize = 12;

/// Navegadores que se ofrecen en cada sistema. En Windows, Chrome y Edge
/// cifran las cookies atadas a su propio programa (desde Chrome 127) y
/// ninguna otra app puede leerlas: solo queda Firefox.
#[cfg(windows)]
const BROWSERS: &[&str] = &["firefox"];
#[cfg(target_os = "macos")]
const BROWSERS: &[&str] = &["safari", "chrome", "firefox", "brave", "edge"];
#[cfg(not(any(windows, target_os = "macos")))]
const BROWSERS: &[&str] = &["firefox", "chrome", "chromium", "brave", "edge"];

fn browser_label(b: &str) -> &'static str {
    match b {
        "firefox" => "Firefox",
        "chrome" => "Chrome",
        "chromium" => "Chromium",
        "brave" => "Brave",
        "edge" => "Edge",
        "safari" => "Safari",
        "opera" => "Opera",
        "vivaldi" => "Vivaldi",
        _ => "?",
    }
}

/// Página de Google para entrar a YouTube (vuelve a youtube.com).
const SIGN_IN_URL: &str = surco_provider::login::SIGN_IN_URL;
/// Cada cuánto se vuelve a mirar si ya entró, con el navegador abierto.
const POLL_EVERY: std::time::Duration = std::time::Duration::from_secs(4);
/// En Windows y macOS se entra en una ventana de Google dentro de Surco
/// (ver `google_login`); en Linux se busca la sesión en los navegadores.
const IN_APP: bool = cfg!(any(windows, target_os = "macos"));
/// Volver a mirar solo (en macOS no: ver `Scanned`).
const AUTO_POLL: bool = !cfg!(target_os = "macos");
/// Hasta cuándo se espera que entre.
const POLL_FOR: std::time::Duration = std::time::Duration::from_secs(5 * 60);

#[derive(Debug, Clone)]
pub enum YouTubeMsg {
    /// Se leyó la sesión guardada al abrir.
    Loaded(Result<Option<Login>, String>),
    /// "Entrar con Google".
    SignIn,
    /// Resultado de buscar la sesión en los navegadores (`u64`: qué
    /// búsqueda): el primero con sesión, si hay.
    Scanned(u64, Option<&'static str>),
    /// Volver a buscar mientras se espera que entre en el navegador.
    Poll(u64),
    /// Se cerró la ventana de Google: la sesión ya guardada cifrada, o
    /// `None` si la cerró sin entrar.
    WindowDone(Result<Option<String>, String>),
    /// Dejar de esperar.
    Cancel,
    PickFile,
    /// La sesión del `cookies.txt`, ya guardada cifrada.
    FileSaved(Result<Option<String>, String>),
    SignOut,
}

#[derive(Debug, Default)]
pub struct YouTube {
    login: Option<Login>,
    busy: bool,
    error: Option<String>,
    /// Se abrió la página de Google y se espera que entre (hasta cuándo).
    waiting: Option<std::time::Instant>,
    /// Sube con cada "Entrar con Google" o "Cancelar": las búsquedas viejas
    /// no cuentan.
    scan_gen: u64,
}

/// Abre la ventana de Google (`surco --entrar-con-google`), espera a que
/// la persona entre o la cierre, y guarda la sesión cifrada.
async fn sign_in_window() -> Result<Option<String>, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let out = tokio::process::Command::new(exe)
        .arg("--entrar-con-google")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|e| e.to_string())?;
    let jar = String::from_utf8_lossy(&out.stdout).into_owned();
    if jar.trim().is_empty() {
        // Solo lo que escribió Surco (la vista web puede escribir otras cosas).
        let err = String::from_utf8_lossy(&out.stderr);
        if let Some(last) = err.lines().rev().find_map(|l| l.strip_prefix("surco: ")) {
            return Err(last.chars().take(300).collect());
        }
        return Ok(None);
    }
    tokio::task::spawn_blocking(move || save_file(&jar))
        .await
        .map_err(|e| e.to_string())?
        .map(|saved| saved.or(Some(String::new())))
}

/// Busca en todos los navegadores a la vez cuál tiene una sesión de
/// YouTube abierta (el primero de [`BROWSERS`] que la tenga).
async fn scan(
    provider: std::sync::Arc<surco_provider::Provider>,
    dir: PathBuf,
) -> Option<&'static str> {
    let mut set = tokio::task::JoinSet::new();
    for (i, &b) in BROWSERS.iter().enumerate() {
        let p = std::sync::Arc::clone(&provider);
        let dir = dir.join(b);
        set.spawn(async move {
            let found = match p.ytdlp().browser_has_login(b, &dir).await {
                Ok(found) => found,
                Err(e) => {
                    // Lo normal si ese navegador no está instalado.
                    tracing::debug!(error = %e, browser = b, "leer la sesión del navegador");
                    false
                }
            };
            (i, found)
        });
    }
    let mut best: Option<usize> = None;
    while let Some(r) = set.join_next().await {
        if let Ok((i, true)) = r {
            best = Some(best.map_or(i, |b| b.min(i)));
        }
    }
    best.map(|i| BROWSERS[i])
}

/// Clave del archivo cifrado, leída del llavero una vez.
static KEY: Mutex<Option<[u8; 32]>> = Mutex::new(None);

fn file_path() -> Option<PathBuf> {
    crate::data_dir().map(|d| d.join("sesion-youtube.bin"))
}

/// Carpeta privada donde yt-dlp lee (y renueva) las cookies, solo mientras
/// las usa.
pub(crate) fn temp_dir() -> Option<PathBuf> {
    crate::data_dir().map(|d| d.join("sesion-tmp"))
}

/// Lo que el provider hace cuando YouTube renueva las cookies: guardarlas
/// cifradas otra vez (con la clave que ya se leyó del llavero).
pub(crate) fn jar_saver() -> JarSaver {
    JarSaver::new(|jar| {
        let key = KEY.lock().ok().and_then(|k| *k);
        let (Some(key), Some(path)) = (key, file_path()) else {
            return;
        };
        if let Err(e) = write_encrypted(&key, &path, jar) {
            tracing::warn!(error = %e, "guardar la sesión de YouTube renovada");
        }
    })
}

fn keyring_entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER).map_err(|e| e.to_string())
}

/// La clave del llavero; con `create`, la crea si no hay.
fn key(create: bool) -> Result<Option<[u8; 32]>, String> {
    if let Some(k) = KEY.lock().ok().and_then(|k| *k) {
        return Ok(Some(k));
    }
    let entry = keyring_entry()?;
    let k = match entry.get_secret() {
        Ok(bytes) => <[u8; 32]>::try_from(bytes.as_slice())
            .map_err(|_| "la clave del llavero no es válida".to_owned())?,
        Err(keyring::Error::NoEntry) if create => {
            let k: [u8; 32] = ChaCha20Poly1305::generate_key(&mut OsRng).into();
            entry.set_secret(&k).map_err(|e| e.to_string())?;
            k
        }
        Err(keyring::Error::NoEntry) => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    if let Ok(mut slot) = KEY.lock() {
        *slot = Some(k);
    }
    Ok(Some(k))
}

fn encrypt(key: &[u8; 32], plain: &str) -> Result<Vec<u8>, String> {
    let cipher = ChaCha20Poly1305::new(Key::from_slice(key));
    let nonce = ChaCha20Poly1305::generate_nonce(&mut OsRng);
    let mut out = nonce.to_vec();
    out.extend(
        cipher
            .encrypt(
                &nonce,
                Payload {
                    msg: plain.as_bytes(),
                    aad: AAD,
                },
            )
            .map_err(|_| "no se pudo cifrar".to_owned())?,
    );
    Ok(out)
}

fn decrypt(key: &[u8; 32], data: &[u8]) -> Result<String, String> {
    if data.len() <= NONCE_LEN {
        return Err("archivo de sesión dañado".into());
    }
    let (nonce, body) = data.split_at(NONCE_LEN);
    let plain = ChaCha20Poly1305::new(Key::from_slice(key))
        .decrypt(
            Nonce::from_slice(nonce),
            Payload {
                msg: body,
                aad: AAD,
            },
        )
        .map_err(|_| "no se pudo descifrar la sesión guardada".to_owned())?;
    String::from_utf8(plain).map_err(|_| "archivo de sesión dañado".into())
}

fn write_encrypted(key: &[u8; 32], path: &std::path::Path, jar: &str) -> Result<(), String> {
    let data = encrypt(key, jar)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    // Primero a un temporal y después se renombra: nunca queda a medias.
    let tmp = path.with_extension("bin.tmp");
    std::fs::write(&tmp, data).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// Lee la sesión guardada (corre fuera del hilo de la interfaz: el llavero
/// puede tardar o pedir permiso).
fn load(setting: Option<String>) -> Result<Option<Login>, String> {
    let Some(setting) = setting.filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if let Some(b) = setting.strip_prefix(BROWSER_PREFIX) {
        return Ok(surco_provider::BROWSERS
            .contains(&b)
            .then(|| Login::Browser(b.to_owned())));
    }
    if setting != FILE_SETTING {
        return Ok(None);
    }
    let Some(path) = file_path() else {
        return Ok(None);
    };
    let Ok(data) = std::fs::read(&path) else {
        return Ok(None);
    };
    let Some(key) = key(false)? else {
        return Err("falta la clave en el llavero del sistema".into());
    };
    Ok(Some(Login::Jar(decrypt(&key, &data)?)))
}

/// Guarda un `cookies.txt` cifrado. `Ok(None)`: el archivo no tiene una
/// sesión de YouTube.
fn save_file(text: &str) -> Result<Option<String>, String> {
    let Some(jar) = youtube_only(text).filter(|j| is_logged_in(j)) else {
        return Ok(None);
    };
    let path = file_path().ok_or("no hay carpeta de datos")?;
    let key = key(true)?.ok_or("no se pudo crear la clave")?;
    write_encrypted(&key, &path, &jar)?;
    Ok(Some(jar))
}

/// Borra la sesión guardada y la clave del llavero.
fn forget() {
    if let Some(p) = file_path() {
        let _ = std::fs::remove_file(p);
    }
    if let Some(dir) = temp_dir() {
        let _ = std::fs::remove_dir_all(dir);
    }
    if let Ok(mut k) = KEY.lock() {
        *k = None;
    }
    if let Ok(entry) = keyring_entry() {
        let _ = entry.delete_credential();
    }
}

impl Surco {
    /// Lee la sesión de YouTube guardada (al abrir).
    pub(crate) fn load_youtube(&self) -> Task<Message> {
        let setting = self
            .store
            .as_ref()
            .and_then(|s| s.setting(SETTING).ok().flatten());
        if setting.as_deref().is_none_or(str::is_empty) {
            return Task::none();
        }
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || load(setting))
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()))
            },
            |r| Message::YouTube(YouTubeMsg::Loaded(r)),
        )
    }

    /// Pasa la sesión al provider (también cuando se crea uno nuevo).
    pub(crate) fn apply_youtube_login(&self) {
        if let Some(p) = &self.provider {
            p.set_login(self.youtube.login.clone());
        }
    }

    pub(crate) fn youtube_update(&mut self, msg: YouTubeMsg) -> Task<Message> {
        let y = &mut self.youtube;
        match msg {
            YouTubeMsg::Loaded(Ok(login)) => {
                y.login = login;
                self.apply_youtube_login();
            }
            YouTubeMsg::Loaded(Err(e)) => {
                tracing::warn!(error = %e, "leer la sesión de YouTube");
                y.error = Some(
                    tr!(
                        "No se pudo abrir la sesión de YouTube guardada. Volvé a conectarla.",
                        "Couldn't open the saved YouTube session. Connect it again."
                    )
                    .into(),
                );
            }
            YouTubeMsg::SignIn if IN_APP => {
                y.busy = true;
                y.error = None;
                return Task::perform(sign_in_window(), |r| {
                    Message::YouTube(YouTubeMsg::WindowDone(r))
                });
            }
            YouTubeMsg::WindowDone(r) => {
                y.busy = false;
                match r {
                    Ok(Some(jar)) if !jar.is_empty() => {
                        y.login = Some(Login::Jar(jar));
                        self.save_setting(SETTING, FILE_SETTING);
                        self.apply_youtube_login();
                    }
                    // Entró pero la sesión no tenía lo de YouTube.
                    Ok(Some(_)) => {
                        y.error = Some(tr!(
                            "Entraste, pero YouTube no abrió la sesión. Probá de nuevo o cargá un cookies.txt.",
                            "You signed in, but YouTube didn't open the session. Try again or load a cookies.txt."
                        )
                        .into());
                    }
                    // Cerró la ventana sin entrar.
                    Ok(None) => {}
                    Err(e) => {
                        tracing::warn!(error = %e, "ventana para entrar con Google");
                        y.error = Some(trf!(
                            "No se pudo conectar con Google ({e}). Probá de nuevo o cargá un cookies.txt.",
                            "Couldn't connect with Google ({e}). Try again or load a cookies.txt.",
                        ));
                    }
                }
            }
            YouTubeMsg::SignIn => {
                let Some(p) = self.provider.clone() else {
                    y.error = Some(
                        tr!(
                            "Falta yt-dlp: instalalo primero (Ajustes > Sistema).",
                            "yt-dlp is missing: install it first (Settings > System)."
                        )
                        .into(),
                    );
                    return Task::none();
                };
                let Some(dir) = temp_dir() else {
                    return Task::none();
                };
                y.busy = true;
                y.error = None;
                y.waiting = None;
                y.scan_gen += 1;
                let gen = y.scan_gen;
                return Task::perform(scan(p, dir), move |found| {
                    Message::YouTube(YouTubeMsg::Scanned(gen, found))
                });
            }
            YouTubeMsg::Poll(gen) if gen == y.scan_gen && y.waiting.is_some() => {
                let (Some(p), Some(dir)) = (self.provider.clone(), temp_dir()) else {
                    return Task::none();
                };
                return Task::perform(scan(p, dir), move |found| {
                    Message::YouTube(YouTubeMsg::Scanned(gen, found))
                });
            }
            YouTubeMsg::Poll(_) => {}
            YouTubeMsg::Scanned(gen, _) if gen != y.scan_gen => {}
            YouTubeMsg::Scanned(_, Some(browser)) => {
                y.busy = false;
                y.waiting = None;
                y.login = Some(Login::Browser(browser.to_owned()));
                y.error = None;
                self.save_setting(SETTING, &format!("{BROWSER_PREFIX}{browser}"));
                // Si antes había un archivo, ya no hace falta.
                std::thread::spawn(forget_file_only);
                self.apply_youtube_login();
            }
            YouTubeMsg::Scanned(gen, None) => {
                y.busy = false;
                let now = std::time::Instant::now();
                match y.waiting {
                    // Primera búsqueda sin sesión: abrir la página de Google
                    // y esperar a que entre.
                    None => {
                        crate::updater::open_in_browser(SIGN_IN_URL);
                        y.waiting = Some(now + POLL_FOR);
                    }
                    Some(until) if now >= until => {
                        y.waiting = None;
                        y.error = Some(if cfg!(windows) {
                            tr!(
                                "No encontramos la sesión. En Windows, Surco solo puede leerla de Firefox: entrá a youtube.com en Firefox y probá de nuevo, o cargá un cookies.txt.",
                                "Couldn't find the session. On Windows, Surco can only read it from Firefox: sign in at youtube.com in Firefox and try again, or load a cookies.txt."
                            )
                        } else {
                            tr!(
                                "No encontramos la sesión. Entrá a youtube.com con tu cuenta de Google y probá de nuevo.",
                                "Couldn't find the session. Sign in at youtube.com with your Google account and try again."
                            )
                        }
                        .into());
                        return Task::none();
                    }
                    Some(_) => {}
                }
                // En macOS, leer la sesión de Chrome y compañía pide permiso
                // al Llavero cada vez: se vuelve a mirar solo con "Ya entré".
                if !AUTO_POLL {
                    return Task::none();
                }
                return Task::perform(tokio::time::sleep(POLL_EVERY), move |()| {
                    Message::YouTube(YouTubeMsg::Poll(gen))
                });
            }
            YouTubeMsg::Cancel => {
                y.scan_gen += 1;
                y.waiting = None;
                y.busy = false;
            }
            YouTubeMsg::PickFile => {
                y.error = None;
                return Task::perform(
                    async {
                        let Some(f) = rfd::AsyncFileDialog::new()
                            .set_title(tr!("Elegí el cookies.txt", "Choose the cookies.txt"))
                            .add_filter("cookies.txt", &["txt"])
                            .pick_file()
                            .await
                        else {
                            return Err(String::new());
                        };
                        let path = f.path().to_path_buf();
                        tokio::task::spawn_blocking(move || {
                            let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
                            save_file(&text)
                        })
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                    },
                    |r| Message::YouTube(YouTubeMsg::FileSaved(r)),
                );
            }
            YouTubeMsg::FileSaved(Ok(Some(jar))) => {
                // Si antes estaba conectada desde un navegador, pasa a esto.
                y.login = Some(Login::Jar(jar));
                y.error = None;
                self.save_setting(SETTING, FILE_SETTING);
                self.apply_youtube_login();
            }
            YouTubeMsg::FileSaved(Ok(None)) => {
                y.error = Some(tr!(
                    "Ese archivo no tiene una sesión de YouTube. Exportalo estando en youtube.com con tu cuenta abierta.",
                    "That file has no YouTube session. Export it from youtube.com while signed in."
                )
                .into());
            }
            // Se cerró el diálogo sin elegir.
            YouTubeMsg::FileSaved(Err(e)) if e.is_empty() => {}
            YouTubeMsg::FileSaved(Err(e)) => {
                tracing::warn!(error = %e, "guardar la sesión de YouTube");
                y.error = Some(
                    tr!(
                        "No se pudo guardar la sesión: el llavero del sistema no respondió.",
                        "Couldn't save the session: the system keyring didn't respond."
                    )
                    .into(),
                );
            }
            YouTubeMsg::SignOut => {
                y.login = None;
                y.error = None;
                self.save_setting(SETTING, "");
                std::thread::spawn(forget);
                self.apply_youtube_login();
            }
        }
        Task::none()
    }

    pub(crate) fn view_youtube(&self) -> Element<'_, Message> {
        let y = &self.youtube;
        let msg = Message::YouTube;
        let small = |s: String| text(s).size(theme::SIZE_S).style(theme::secondary_text);
        let error: Element<'_, Message> = match &y.error {
            Some(e) => text(e.clone())
                .size(theme::SIZE_S)
                .style(theme::error_text)
                .into(),
            None => Space::new().into(),
        };
        let warning = small(
            tr!(
                "Aviso: Google a veces bloquea o pide verificar las cuentas que se usan desde apps que no son suyas. Si te preocupa, usá una cuenta secundaria (mayor de edad).",
                "Heads up: Google sometimes blocks or asks to verify accounts used from apps that aren't its own. If that worries you, use a secondary (adult) account."
            )
            .into(),
        );

        if let Some(login) = &y.login {
            let status = match login {
                Login::Browser(b) => {
                    let name = browser_label(b);
                    trf!(
                        "Conectada desde {name}. Surco usa esa sesión solo para los videos con restricción de edad. Si cerrás sesión en {name}, se corta acá también.",
                        "Connected from {name}. Surco uses that session only for age-restricted videos. If you sign out in {name}, it stops working here too.",
                    )
                }
                Login::Jar(_) => tr!(
                    "Conectada con un archivo de cookies, guardado cifrado en este equipo. Surco lo usa solo para los videos con restricción de edad.",
                    "Connected with a cookies file, stored encrypted on this computer. Surco uses it only for age-restricted videos."
                )
                .into(),
            };
            return column![
                text(status).size(theme::SIZE_M),
                warning,
                button(text(tr!("Desconectar", "Disconnect")).size(theme::SIZE_S))
                    .on_press(msg(YouTubeMsg::SignOut))
                    .padding([7, 14])
                    .style(theme::ghost_button),
                error,
            ]
            .spacing(12)
            .into();
        }

        let intro = small(
            tr!(
                "Opcional. Algunas canciones solo están en videos con restricción de edad, y YouTube los da únicamente a una cuenta de Google mayor de edad. Es tu cuenta de Google, no la de Surco.",
                "Optional. Some songs are only in age-restricted videos, and YouTube only plays those for an adult Google account. This is your Google account, not your Surco account."
            )
            .into(),
        );
        let action: Element<'_, Message> = if y.waiting.is_some() {
            column![
                text(tr!(
                    "Entrá con tu cuenta de Google en el navegador que se abrió. Surco se conecta cuando termines.",
                    "Sign in with your Google account in the browser that just opened. Surco connects when you're done."
                ))
                .size(theme::SIZE_M),
                row![]
                    .push((!AUTO_POLL).then(|| {
                        button(text(tr!("Ya entré", "I'm signed in")).size(theme::SIZE_S))
                            .on_press(msg(YouTubeMsg::Poll(y.scan_gen)))
                            .padding([7, 14])
                            .style(theme::primary_button)
                    }))
                    .push(
                        button(text(tr!("Cancelar", "Cancel")).size(theme::SIZE_S))
                            .on_press(msg(YouTubeMsg::Cancel))
                            .padding([7, 14])
                            .style(theme::ghost_button)
                    )
                    .spacing(10),
            ]
            .spacing(10)
            .into()
        } else {
            row![
                button(text(tr!("Entrar con Google", "Sign in with Google")).size(theme::SIZE_S))
                    .on_press_maybe((!y.busy).then_some(msg(YouTubeMsg::SignIn)))
                    .padding([7, 14])
                    .style(theme::primary_button),
            ]
            .push(
                y.busy.then(|| {
                    small(
                        if IN_APP {
                            tr!(
                                "Entrá con tu cuenta en la ventana de Google que se abrió. Surco se conecta cuando llegues a YouTube.",
                                "Sign in with your account in the Google window that just opened. Surco connects once you reach YouTube."
                            )
                        } else {
                            tr!("Buscando tu sesión…", "Looking for your session…")
                        }
                        .into(),
                    )
                }),
            )
            .spacing(12)
            .align_y(Alignment::Center)
            .into()
        };
        let other = small(
            if IN_APP {
                tr!(
                    "¿Google no te deja entrar desde la ventana? Exportá las cookies de youtube.com a un cookies.txt con una extensión del navegador (en una ventana privada, y cerrala después) y cargalo:",
                    "Google won't let you sign in from the window? Export the youtube.com cookies to a cookies.txt with a browser extension (in a private window, then close it) and load it:"
                )
            } else if cfg!(windows) {
                tr!(
                    "En Windows, Surco lee la sesión solo de Firefox (Chrome y Edge no lo dejan). Si usás otro, exportá las cookies de youtube.com a un cookies.txt con una extensión (en una ventana privada, y cerrala después) y cargalo:",
                    "On Windows, Surco can only read the session from Firefox (Chrome and Edge don't allow it). If you use another, export the youtube.com cookies to a cookies.txt with an extension (in a private window, then close it) and load it:"
                )
            } else {
                tr!(
                    "¿No funciona con tu navegador? Exportá las cookies de youtube.com a un cookies.txt con una extensión (en una ventana privada, y cerrala después) y cargalo:",
                    "Doesn't work with your browser? Export the youtube.com cookies to a cookies.txt with an extension (in a private window, then close it) and load it:"
                )
            }
            .into(),
        );
        column![intro, warning, action, other]
            .push(column![button(
                text(tr!("Cargar cookies.txt…", "Load cookies.txt…")).size(theme::SIZE_S)
            )
            .on_press_maybe((!y.busy).then_some(msg(YouTubeMsg::PickFile)))
            .padding([7, 14])
            .style(theme::ghost_button),])
            .push(error)
            .spacing(12)
            .into()
    }
}

/// Borra solo el archivo cifrado (al pasar a usar el navegador).
fn forget_file_only() {
    if let Some(p) = file_path() {
        if p.exists() {
            forget();
        }
    }
}

/// ¿La URL es de YouTube (`youtube.com` o un subdominio)?
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub(crate) fn is_youtube(url: &str) -> bool {
    host_of(url).is_some_and(|h| h == "youtube.com" || h.ends_with(".youtube.com"))
}

fn host_of(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let host = rest.split(['/', '?', '#']).next()?;
    Some(host.split(':').next()?.to_ascii_lowercase())
}

/// Una cookie de la vista web, para pasarla a `cookies.txt`.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub(crate) struct JarCookie<'a> {
    pub name: &'a str,
    pub value: &'a str,
    pub domain: Option<&'a str>,
    pub path: Option<&'a str>,
    pub secure: bool,
    pub http_only: bool,
    /// Vencimiento (segundos Unix); `None` dura la sesión.
    pub expires: Option<i64>,
}

/// Una línea de `cookies.txt` (Netscape), el formato que lee yt-dlp.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub(crate) fn netscape_line(c: &JarCookie<'_>) -> String {
    // Una cookie con dominio (`youtube.com` o `.youtube.com`) vale también
    // para los subdominios; sin dominio, solo para la página que la puso.
    let (domain, subdomains) = match c.domain {
        Some(d) if d.starts_with('.') => (d.to_owned(), "TRUE"),
        Some(d) => (format!(".{d}"), "TRUE"),
        None => ("www.youtube.com".to_owned(), "FALSE"),
    };
    format!(
        "{}{domain}\t{subdomains}\t{}\t{}\t{}\t{}\t{}\n",
        if c.http_only { "#HttpOnly_" } else { "" },
        c.path.unwrap_or("/"),
        if c.secure { "TRUE" } else { "FALSE" },
        c.expires.unwrap_or(0).max(0),
        c.name,
        c.value,
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn encrypts_and_decrypts() {
        let key = [7u8; 32];
        let data = encrypt(&key, "secreto").unwrap();
        assert!(!data.windows(7).any(|w| w == b"secreto"));
        assert_eq!(decrypt(&key, &data).unwrap(), "secreto");
        assert!(decrypt(&[8u8; 32], &data).is_err());
        let mut broken = data.clone();
        *broken.last_mut().unwrap() ^= 1;
        assert!(decrypt(&key, &broken).is_err());
        assert!(decrypt(&key, &data[..5]).is_err());
    }

    #[test]
    fn reads_the_browser_setting() {
        assert_eq!(
            load(Some("navegador:firefox".into())).unwrap(),
            Some(Login::Browser("firefox".into()))
        );
        assert_eq!(load(Some("navegador:netscape".into())).unwrap(), None);
        assert_eq!(load(Some(String::new())).unwrap(), None);
        assert_eq!(load(None).unwrap(), None);
    }

    #[test]
    fn recognizes_youtube() {
        assert!(is_youtube("https://www.youtube.com/"));
        assert!(is_youtube("https://m.youtube.com/?app=m"));
        assert!(!is_youtube(
            "https://accounts.google.com/ServiceLogin?continue=https://www.youtube.com"
        ));
        assert!(!is_youtube("https://notyoutube.com/"));
    }

    #[test]
    fn builds_cookies_txt() {
        let line = |name, value, domain, http_only| {
            netscape_line(&JarCookie {
                name,
                value,
                domain,
                path: None,
                secure: true,
                http_only,
                expires: Some(1_900_000_000),
            })
        };
        let jar = format!(
            "{}{}",
            line("LOGIN_INFO", "abc", Some(".youtube.com"), true),
            line("SAPISID", "x/y", Some("youtube.com"), false)
        );
        assert!(
            jar.contains("#HttpOnly_.youtube.com\tTRUE\t/\tTRUE\t1900000000\tLOGIN_INFO\tabc\n")
        );
        assert!(jar.contains(".youtube.com\tTRUE\t/\tTRUE\t1900000000\tSAPISID\tx/y\n"));
        assert!(is_logged_in(&jar));
    }

    #[test]
    fn offered_browsers_are_supported() {
        for b in BROWSERS {
            assert!(surco_provider::BROWSERS.contains(b));
            assert_ne!(browser_label(b), "?");
        }
    }
}
