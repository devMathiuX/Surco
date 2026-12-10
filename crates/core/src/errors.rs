//! Errores que entiende cualquiera.
//!
//! Los errores de red llegan con toda la cadena de causas ("error sending
//! request for url (…): client error (Connect): dns error: …"), que sirve
//! para el log pero no para el usuario. [`classify`] los agrupa en pocos
//! tipos y cada app (PC, Android, iPhone) muestra un aviso corto y propio
//! para cada uno, como "Sin conexión a internet".

/// Qué tipo de problema hubo, a grandes rasgos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// No hay internet (o no se llega a ningún servidor).
    Offline,
    /// Hay red pero tardó demasiado.
    Timeout,
    /// YouTube o Spotify frenaron el pedido (403, 429, "no sos un bot").
    Blocked,
    /// El servidor contestó con un error suyo (5xx).
    Server,
    /// YouTube da el video solo a una cuenta mayor de edad.
    AgeRestricted,
    /// No se encontró la canción en YouTube (hay que elegir el video a mano).
    NotFound,
    /// Otra cosa.
    Other,
}

/// Agrupa un error por su texto (el de Rust, el de yt-dlp o el del
/// sistema: Android e iPhone pasan también los suyos).
pub fn classify(text: &str) -> ErrorKind {
    let t = text.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| t.contains(w));
    if has(&[
        "timed out",
        "timeout",
        "tiempo de espera",
        "-1001",
        "sockettimeout",
    ]) {
        return ErrorKind::Timeout;
    }
    if has(&[
        // Sin red o sin DNS: Rust (hyper/reqwest), yt-dlp (Python), Windows,
        // Android (Java) e iPhone (NSURLError -1009 y compañía).
        "dns error",
        "failed to lookup address",
        "name or service not known",
        "nodename nor servname",
        "no such host",
        "temporary failure in name resolution",
        "getaddrinfo",
        "failed to resolve",
        "name resolution",
        "network is unreachable",
        "network unreachable",
        "no route to host",
        "connection refused",
        "tcp connect error",
        "failed to establish a new connection",
        "network_connection_failed",
        "client error (connect)",
        "error sending request",
        "unable to resolve host",
        "unknownhostexception",
        "connectexception",
        "failed to connect to",
        "not connected to the internet",
        "internet connection appears to be offline",
        "no hay conexión a internet",
        "sin conexión",
        "-1009",
        "-1004",
        "-1005",
        "-1020",
        "os error 10051",
        "os error 10060",
        "os error 10061",
        "os error 10065",
        "os error 11001",
        "unable to download webpage",
        "urlopen error",
    ]) {
        return ErrorKind::Offline;
    }
    if has(&[
        "restricción de edad",
        "confirm your age",
        "age-restricted",
        "inappropriate for some users",
        "age_verification_required",
        "age_check_required",
    ]) {
        return ErrorKind::AgeRestricted;
    }
    if has(&[
        "403",
        "429",
        "forbidden",
        "too many requests",
        "not a bot",
        "sign in to confirm",
        "login_required",
        "bot check",
    ]) {
        return ErrorKind::Blocked;
    }
    if has(&[
        " 500",
        " 502",
        " 503",
        " 504",
        "500 ",
        "502 ",
        "503 ",
        "504 ",
        "internal server error",
        "bad gateway",
        "service unavailable",
    ]) {
        return ErrorKind::Server;
    }
    if has(&["no encontramos esta canción"]) {
        return ErrorKind::NotFound;
    }
    ErrorKind::Other
}

/// ¿El texto se puede mostrar tal cual? Los errores propios de Surco
/// ("Eso no parece un link…") sí; las cadenas técnicas largas, no.
pub fn is_readable(text: &str) -> bool {
    let t = text.to_lowercase();
    text.chars().count() <= 90
        && ![
            "://",
            "os error",
            "error sending",
            "(connect)",
            "panicked",
            "errno",
            "exception",
        ]
        .iter()
        .any(|w| t.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancion_no_encontrada() {
        assert_eq!(
            classify("resolver: No encontramos esta canción en YouTube"),
            ErrorKind::NotFound
        );
    }

    #[test]
    fn sin_internet() {
        for text in [
            "red: error sending request for url (https://www.youtube.com/youtubei/v1/search?prettyPrint=false): client error (Connect): tcp connect error: Connection refused (os error 111)",
            "red: error sending request for url (https://www.youtube.com/youtubei/v1/search): client error (Connect): dns error: failed to lookup address information: nodename nor servname provided, or not known",
            "no se pudo importar (reproductor web de Spotify: red: error sending request for url (https://open.spotify.com/embed/playlist/x))",
            "ERROR: [youtube] abc: Unable to download webpage: <urlopen error [Errno -3] Temporary failure in name resolution>",
            "Unable to resolve host \"www.youtube.com\": No address associated with hostname",
            "The Internet connection appears to be offline.",
            "Parece que no hay conexión a Internet.",
        ] {
            assert_eq!(classify(text), ErrorKind::Offline, "{text}");
        }
    }

    #[test]
    fn otros() {
        assert_eq!(classify("operation timed out"), ErrorKind::Timeout);
        assert_eq!(
            classify("ERROR: Sign in to confirm you're not a bot"),
            ErrorKind::Blocked
        );
        assert_eq!(
            classify("YouTube contestó 403 Forbidden"),
            ErrorKind::Blocked
        );
        assert_eq!(
            classify("YouTube contestó 503 Service Unavailable"),
            ErrorKind::Server
        );
        assert_eq!(
            classify("ERROR: [youtube] x: Sign in to confirm your age"),
            ErrorKind::AgeRestricted
        );
        assert_eq!(
            classify("Este video tiene restricción de edad"),
            ErrorKind::AgeRestricted
        );
        assert_eq!(classify("Este link no existe"), ErrorKind::Other);
    }

    #[test]
    fn legible() {
        assert!(is_readable("Eso no parece un link de playlist de Spotify."));
        assert!(!is_readable(
            "red: error sending request for url (https://x)"
        ));
        assert!(!is_readable(&"a".repeat(200)));
    }
}
