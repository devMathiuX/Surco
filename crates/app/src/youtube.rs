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

#[derive(Debug, Clone)]
pub enum YouTubeMsg {
    /// Se leyó la sesión guardada al abrir.
    Loaded(Result<Option<Login>, String>),
    UseBrowser(&'static str),
    /// `Ok(true)`: el navegador tiene una sesión de YouTube abierta.
    Checked(&'static str, Result<bool, String>),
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
            YouTubeMsg::UseBrowser(browser) => {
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
                return Task::perform(
                    async move {
                        p.ytdlp()
                            .browser_has_login(browser, &dir)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    move |r| Message::YouTube(YouTubeMsg::Checked(browser, r)),
                );
            }
            YouTubeMsg::Checked(browser, result) => {
                y.busy = false;
                let name = browser_label(browser);
                match result {
                    Ok(true) => {
                        y.login = Some(Login::Browser(browser.to_owned()));
                        y.error = None;
                        self.save_setting(SETTING, &format!("{BROWSER_PREFIX}{browser}"));
                        // Si antes había un archivo, ya no hace falta.
                        std::thread::spawn(forget_file_only);
                        self.apply_youtube_login();
                    }
                    Ok(false) => {
                        y.error = Some(trf!(
                            "En {name} no hay una sesión de YouTube abierta. Entrá a youtube.com con tu cuenta de Google y probá de nuevo.",
                            "There's no YouTube session in {name}. Sign in at youtube.com with your Google account and try again.",
                        ));
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, browser, "leer la sesión del navegador");
                        y.error = Some(trf!(
                            "No se pudo leer la sesión de {name}. Si está abierto, cerralo y probá de nuevo.",
                            "Couldn't read the session from {name}. If it's open, close it and try again.",
                        ));
                    }
                }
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
        let browsers = row(BROWSERS.iter().map(|&b| {
            button(text(browser_label(b)).size(theme::SIZE_S))
                .on_press_maybe((!y.busy).then_some(msg(YouTubeMsg::UseBrowser(b))))
                .padding([7, 14])
                .style(theme::primary_button)
                .into()
        }))
        .spacing(8)
        .align_y(Alignment::Center);
        let step1 = small(
            tr!(
                "1. Abrí youtube.com en tu navegador y entrá con tu cuenta de Google.\n2. Elegí ese navegador:",
                "1. Open youtube.com in your browser and sign in with your Google account.\n2. Pick that browser:"
            )
            .into(),
        );
        let checking = y
            .busy
            .then(|| small(tr!("Buscando la sesión…", "Looking for the session…").into()));
        let other = small(
            if cfg!(windows) {
                tr!(
                    "¿Usás Chrome o Edge? En Windows no dejan que otras apps lean la sesión. Exportá las cookies de youtube.com a un cookies.txt con una extensión (en una ventana privada, y cerrala después) y cargalo:",
                    "Using Chrome or Edge? On Windows they don't let other apps read the session. Export the youtube.com cookies to a cookies.txt with an extension (in a private window, then close it) and load it:"
                )
            } else {
                tr!(
                    "¿Otro navegador? Exportá las cookies de youtube.com a un cookies.txt con una extensión (en una ventana privada, y cerrala después) y cargalo:",
                    "Another browser? Export the youtube.com cookies to a cookies.txt with an extension (in a private window, then close it) and load it:"
                )
            }
            .into(),
        );
        column![intro, warning, step1, browsers,]
            .push(checking)
            .push(other)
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
    fn offered_browsers_are_supported() {
        for b in BROWSERS {
            assert!(surco_provider::BROWSERS.contains(b));
            assert_ne!(browser_label(b), "?");
        }
    }
}
