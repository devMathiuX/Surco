//! Avisos de error cortos y claros.
//!
//! Los errores de red llegan con toda la cadena de causas ("error sending
//! request for url (…): client error (Connect): dns error: …"). Al usuario
//! le alcanza con "Sin conexión a internet"; el detalle va al log. El tipo
//! lo decide [`surco_core::errors`], igual que en Android y el iPhone.

use surco_core::errors::{classify, is_readable, ErrorKind};

/// El error en pocas palabras: el tipo si se reconoce, el texto tal cual si
/// se entiende, o un "algo salió mal".
pub fn short(raw: &str) -> String {
    match kind_text(raw) {
        Some(t) => t,
        None if is_readable(raw) => raw.to_owned(),
        None => tr!(
            "Algo salió mal. Probá de nuevo.",
            "Something went wrong. Try again."
        )
        .into(),
    }
}

/// El aviso para algo que falló (`context`: "No se pudo importar"). Si el
/// tipo se reconoce, alcanza con él ("Sin conexión a internet"); si no,
/// `context: detalle` cuando el detalle se entiende, o solo `context`.
pub fn notice(context: &str, raw: &str) -> String {
    tracing::warn!(error = raw, "{context}");
    match kind_text(raw) {
        Some(t) => t,
        None if is_readable(raw) => format!("{context}: {raw}"),
        None => format!("{context}."),
    }
}

/// ¿El error es por falta de internet?
pub fn offline(raw: &str) -> bool {
    classify(raw) == ErrorKind::Offline
}

fn kind_text(raw: &str) -> Option<String> {
    let t = match classify(raw) {
        ErrorKind::Offline => tr!("Sin conexión a internet", "No internet connection"),
        ErrorKind::Timeout => tr!(
            "La conexión está muy lenta. Probá de nuevo.",
            "The connection is too slow. Try again."
        ),
        ErrorKind::Blocked => tr!(
            "YouTube frenó el pedido. Probá en un rato.",
            "YouTube blocked the request. Try again later."
        ),
        ErrorKind::Server => tr!(
            "El servicio no responde. Probá en un rato.",
            "The service isn't responding. Try again later."
        ),
        ErrorKind::AgeRestricted => tr!(
            "Este video tiene restricción de edad. Conectá una cuenta de Google mayor de edad en Ajustes > Cuenta.",
            "This video is age-restricted. Connect an adult Google account in Settings > Account."
        ),
        ErrorKind::NotFound => tr!(
            "No encontramos esta canción en YouTube",
            "We couldn't find this song on YouTube"
        ),
        ErrorKind::Other => return None,
    };
    Some(t.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn avisos_cortos() {
        let raw = "red: error sending request for url (https://www.youtube.com/youtubei/v1/search): client error (Connect): dns error: failed to lookup address information";
        assert_eq!(notice("No se pudo buscar", raw), "Sin conexión a internet");
        assert_eq!(
            notice("No se pudo abrir", "Este link no existe"),
            "No se pudo abrir: Este link no existe"
        );
        assert_eq!(
            notice("No se pudo abrir", &"x://".repeat(50)),
            "No se pudo abrir."
        );
    }
}
