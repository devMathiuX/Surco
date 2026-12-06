//! Sesión de YouTube (la cuenta de Google del usuario) para los videos con
//! restricción de edad.
//!
//! YouTube solo da esos videos a una cuenta mayor de edad. No hay forma
//! "oficial" de entrar desde una app de terceros: lo que hace yt-dlp es usar
//! las cookies de una sesión abierta en el navegador. Surco ofrece dos
//! caminos, los dos con el login real de Google:
//!
//! - [`Login::Browser`]: el usuario entra a youtube.com en su navegador y
//!   yt-dlp lee la sesión de ahí cada vez (`--cookies-from-browser`). Surco
//!   no guarda nada: la sesión queda donde ya estaba.
//! - [`Login::Jar`]: un `cookies.txt` exportado por el usuario. Se queda
//!   solo con las cookies de YouTube y Google ([`youtube_only`]) y la app lo
//!   guarda cifrado.
//!
//! La sesión se usa solo para los videos que YouTube no da sin ella: el
//! resto sigue saliendo sin cuenta.

use std::path::{Path, PathBuf};

/// Navegadores de los que yt-dlp sabe leer la sesión.
pub const BROWSERS: &[&str] = &[
    "firefox", "chrome", "chromium", "brave", "edge", "opera", "vivaldi", "safari",
];

/// De dónde sale la sesión de YouTube.
#[derive(Clone, PartialEq, Eq)]
pub enum Login {
    /// Nombre del navegador para `--cookies-from-browser` (ver [`BROWSERS`]).
    Browser(String),
    /// Cookies en formato Netscape (`cookies.txt`), ya filtradas.
    Jar(String),
}

impl std::fmt::Debug for Login {
    // Nunca escribir las cookies en el log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Login::Browser(b) => write!(f, "Login::Browser({b})"),
            Login::Jar(_) => f.write_str("Login::Jar(..)"),
        }
    }
}

/// Dominios cuyas cookies hacen falta para la sesión de YouTube.
fn is_youtube_domain(domain: &str) -> bool {
    let d = domain.trim_start_matches('.').to_ascii_lowercase();
    ["youtube.com", "google.com"]
        .iter()
        .any(|base| d == *base || d.ends_with(&format!(".{base}")))
}

/// Una línea de `cookies.txt`: dominio, nombre y valor (si es una cookie).
fn cookie_of(line: &str) -> Option<(&str, &str, &str)> {
    // `#HttpOnly_` marca cookies HttpOnly; el resto de las `#` son comentarios.
    let line = line.strip_prefix("#HttpOnly_").unwrap_or(line);
    if line.starts_with('#') || line.trim().is_empty() {
        return None;
    }
    let f: Vec<&str> = line.trim_end_matches(['\r', '\n']).split('\t').collect();
    (f.len() == 7).then(|| (f[0], f[5], f[6]))
}

/// Deja solo las cookies de YouTube y Google de un `cookies.txt` (los
/// navegadores exportan las de todos los sitios). `None` si no queda
/// ninguna.
pub fn youtube_only(text: &str) -> Option<String> {
    let mut out = String::from("# Netscape HTTP Cookie File\n");
    let mut any = false;
    for line in text.lines() {
        if let Some((domain, _, _)) = cookie_of(line) {
            if is_youtube_domain(domain) {
                out.push_str(line.trim_end_matches('\r'));
                out.push('\n');
                any = true;
            }
        }
    }
    any.then_some(out)
}

/// Página de Google para entrar a YouTube, la misma que usa youtube.com.
/// Vuelve por `youtube.com/signin?action_handle_signin=true`, que es la que
/// pone `LOGIN_INFO`: sin ese paso hay cookies de Google pero YouTube no
/// queda con la sesión abierta.
pub const SIGN_IN_URL: &str = "https://accounts.google.com/ServiceLogin?service=youtube&uilel=3&passive=true&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26app%3Ddesktop%26next%3D%252F";

/// Lo mismo para la versión de teléfono (m.youtube.com).
pub const SIGN_IN_URL_MOBILE: &str = "https://accounts.google.com/ServiceLogin?service=youtube&uilel=3&passive=true&continue=https%3A%2F%2Fm.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26app%3Dm%26next%3D%252F";

/// ¿El `cookies.txt` tiene una sesión de YouTube abierta? (lo mismo que
/// mira yt-dlp: `LOGIN_INFO` y una cookie `SAPISID`).
pub fn is_logged_in(text: &str) -> bool {
    let mut login = false;
    let mut sid = false;
    for (domain, name, value) in text.lines().filter_map(cookie_of) {
        let d = domain.trim_start_matches('.').to_ascii_lowercase();
        if !(d == "youtube.com" || d.ends_with(".youtube.com")) || value.is_empty() {
            continue;
        }
        match name {
            "LOGIN_INFO" => login = true,
            "SAPISID" | "__Secure-3PAPISID" => sid = true,
            _ => {}
        }
    }
    login && sid
}

/// Argumentos de yt-dlp para usar la sesión, y el archivo temporal con las
/// cookies (si hizo falta uno). yt-dlp lo reescribe al terminar con las
/// cookies renovadas: leerlo con [`Prepared::finish`].
pub(crate) struct Prepared {
    pub args: Vec<String>,
    jar: Option<PathBuf>,
}

impl Prepared {
    /// Las cookies como quedaron (renovadas por YouTube) y borra el archivo.
    pub fn finish(mut self) -> Option<String> {
        let path = self.jar.take()?;
        let text = std::fs::read_to_string(&path).ok();
        let _ = std::fs::remove_file(&path);
        text.and_then(|t| youtube_only(&t))
    }
}

impl Drop for Prepared {
    fn drop(&mut self) {
        if let Some(p) = &self.jar {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// Prepara los argumentos de yt-dlp para `login`. Las cookies van a un
/// archivo en `dir` (una carpeta privada de la app) que solo puede leer el
/// usuario, y se borra después.
pub(crate) fn prepare(login: &Login, dir: &Path) -> std::io::Result<Prepared> {
    match login {
        Login::Browser(b) => Ok(Prepared {
            args: vec!["--cookies-from-browser".into(), b.clone()],
            jar: None,
        }),
        Login::Jar(text) => {
            let path = temp_jar(dir)?;
            write_private(&path, text)?;
            Ok(Prepared {
                args: vec!["--cookies".into(), path.to_string_lossy().into_owned()],
                jar: Some(path),
            })
        }
    }
}

/// Un nombre de archivo nuevo para cookies dentro de `dir` (creado privado).
pub(crate) fn temp_jar(dir: &Path) -> std::io::Result<PathBuf> {
    create_private_dir(dir)?;
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    Ok(dir.join(format!("c-{}-{n}-{nanos}.txt", std::process::id())))
}

#[cfg(unix)]
fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
}

#[cfg(not(unix))]
fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    // En Windows la carpeta de datos del usuario ya es solo suya.
    std::fs::create_dir_all(dir)
}

#[cfg(unix)]
fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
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
fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    std::fs::write(path, text)
}

/// ¿El error de YouTube (o de yt-dlp) es por la restricción de edad?
/// (las mismas razones que mira yt-dlp).
pub fn is_age_gate(text: &str) -> bool {
    let t = text.to_lowercase();
    [
        "confirm your age",
        "age-restricted",
        "age restricted",
        "inappropriate for some users",
        "age_verification_required",
        "age_check_required",
    ]
    .iter()
    .any(|w| t.contains(w))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const JAR: &str = "# Netscape HTTP Cookie File\n\
        .youtube.com\tTRUE\t/\tTRUE\t1900000000\tLOGIN_INFO\tAFmmF2sw\n\
        #HttpOnly_.youtube.com\tTRUE\t/\tTRUE\t1900000000\t__Secure-3PAPISID\tabc/def\n\
        .google.com\tTRUE\t/\tTRUE\t1900000000\tSID\tg123\n\
        .example.com\tTRUE\t/\tFALSE\t1900000000\tsession\tsecreto\n\
        accounts.google.com\tFALSE\t/\tTRUE\t1900000000\tLSID\tx\n";

    #[test]
    fn keeps_only_youtube_and_google() {
        let out = youtube_only(JAR).unwrap();
        assert!(out.contains("LOGIN_INFO"));
        assert!(out.contains("#HttpOnly_.youtube.com"));
        assert!(out.contains("accounts.google.com"));
        assert!(!out.contains("example.com"));
        assert!(!out.contains("secreto"));
        assert_eq!(
            youtube_only(".example.com\tTRUE\t/\tFALSE\t0\ta\tb\n"),
            None
        );
        // Un dominio que solo termina parecido no cuenta.
        assert_eq!(
            youtube_only(".notyoutube.com\tTRUE\t/\tFALSE\t0\ta\tb\n"),
            None
        );
    }

    #[test]
    fn detects_a_signed_in_session() {
        assert!(is_logged_in(JAR));
        let no_login: String = JAR
            .lines()
            .filter(|l| !l.contains("LOGIN_INFO"))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!is_logged_in(&no_login));
        let no_sid: String = JAR
            .lines()
            .filter(|l| !l.contains("PAPISID"))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!is_logged_in(&no_sid));
    }

    #[test]
    fn recognizes_age_gate_errors() {
        assert!(is_age_gate("ERROR: [youtube] abc: Sign in to confirm your age. This video may be inappropriate for some users."));
        assert!(is_age_gate("AGE_VERIFICATION_REQUIRED"));
        assert!(!is_age_gate("Sign in to confirm you’re not a bot"));
    }

    #[test]
    fn debug_hides_cookies() {
        assert_eq!(
            format!("{:?}", Login::Jar("secreto".into())),
            "Login::Jar(..)"
        );
    }

    #[cfg(unix)]
    #[test]
    fn jar_file_is_private_and_removed() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("surco-login-{}", std::process::id()));
        let p = prepare(&Login::Jar(JAR.into()), &dir).unwrap();
        let path = PathBuf::from(&p.args[1]);
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let dir_mode = std::fs::metadata(&dir).unwrap().permissions().mode();
        assert_eq!(dir_mode & 0o777, 0o700);
        let back = p.finish().unwrap();
        assert!(back.contains("LOGIN_INFO") && !back.contains("example.com"));
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
