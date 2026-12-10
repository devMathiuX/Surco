//! Saludo del inicio: una frase al azar de la franja horaria (mañana,
//! tarde, noche o madrugada), elegida cada vez que se abre Surco.

use std::sync::OnceLock;

use time::{OffsetDateTime, UtcOffset};

/// Diferencia con UTC, leída al arrancar (`None`: no se pudo saber).
static OFFSET: OnceLock<Option<UtcOffset>> = OnceLock::new();
/// Número al azar elegido al arrancar: la frase no cambia mientras la app
/// está abierta (salvo que cambie la franja).
static PICK: OnceLock<usize> = OnceLock::new();

/// Lee la zona horaria y sortea la frase. Va al principio de `main`, con un
/// solo hilo.
pub fn init() {
    let _ = OFFSET.set(UtcOffset::current_local_offset().ok());
    let _ = PICK.set(seed());
}

/// Algo distinto en cada arranque, sin sumar dependencias.
fn seed() -> usize {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(OffsetDateTime::now_utc().unix_timestamp_nanos() as u128);
    h.write_u32(std::process::id());
    h.finish() as usize
}

/// Hora local (0-23), si se conoce la zona horaria.
fn local_hour() -> Option<u8> {
    let offset = (*OFFSET.get()?)?;
    Some(OffsetDateTime::now_utc().to_offset(offset).hour())
}

const MORNING_ES: &[&str] = &[
    "Buenos días, oyente",
    "Buen día, melómano",
    "Arriba, que suena la primera",
    "Lado A: arrancamos",
    "Café y canciones",
    "Primera pasada del día",
];
const MORNING_EN: &[&str] = &[
    "Good morning, listener",
    "Morning, music lover",
    "Up you get, first song's on",
    "Side A: here we go",
    "Coffee and songs",
    "First spin of the day",
];
const AFTERNOON_ES: &[&str] = &[
    "Dale vuelta al disco",
    "Buenas tardes, oyente",
    "La tarde pide otro tema",
    "Una más y seguimos",
    "Sobremesa con música",
    "Mitad del disco, lo mejor",
];
const AFTERNOON_EN: &[&str] = &[
    "Flip the record",
    "Good afternoon, listener",
    "The afternoon wants another song",
    "One more and we keep going",
    "After-lunch tunes",
    "Mid-record, the best part",
];
const NIGHT_ES: &[&str] = &[
    "Buenas noches, oyente",
    "Lado B, el mejor",
    "Bajá las luces, subí el volumen",
    "La noche tiene su playlist",
    "Última vuelta antes de dormir",
];
const NIGHT_EN: &[&str] = &[
    "Good evening, listener",
    "Side B, the best one",
    "Dim the lights, turn it up",
    "The night has its playlist",
    "One last spin before bed",
];
const LATE_ES: &[&str] = &[
    "Canciones para insomnes",
    "¿Todavía despierto? Te acompaño",
    "El surco no duerme",
    "Radio de madrugada",
    "Para los que siguen en vela",
];
const LATE_EN: &[&str] = &[
    "Songs for insomniacs",
    "Still up? I'll keep you company",
    "The groove never sleeps",
    "Late-night radio",
    "For those still awake",
];

/// Frases para la hora `hour`: mañana 6-12, tarde 12-19, noche 19-24,
/// madrugada 0-6.
fn phrases(hour: u8) -> &'static [&'static str] {
    match hour {
        6..=11 => tr!(MORNING_ES, MORNING_EN),
        12..=18 => tr!(AFTERNOON_ES, AFTERNOON_EN),
        19..=23 => tr!(NIGHT_ES, NIGHT_EN),
        _ => tr!(LATE_ES, LATE_EN),
    }
}

/// La frase número `pick` (vuelve a empezar si se pasa) para la hora `hour`.
fn for_hour(hour: u8, pick: usize) -> &'static str {
    let list = phrases(hour);
    list[pick % list.len()]
}

/// Saludo de ahora. `SURCO_GREETING=<hora>:<n>` fija la frase (capturas).
pub fn now() -> &'static str {
    if let Some((h, n)) = std::env::var("SURCO_GREETING").ok().and_then(|v| {
        v.split_once(':')
            .and_then(|(h, n)| Some((h.parse().ok()?, n.parse().ok()?)))
    }) {
        return for_hour(h, n);
    }
    match local_hour() {
        Some(h) => for_hour(h, PICK.get().copied().unwrap_or(0)),
        None => tr!("¡Hola de nuevo!", "Welcome back!"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_from_the_time_slot() {
        crate::i18n::set(crate::i18n::Lang::Es);
        assert_eq!(for_hour(7, 0), "Buenos días, oyente");
        assert_eq!(for_hour(11, 2), "Arriba, que suena la primera");
        assert_eq!(for_hour(12, 0), "Dale vuelta al disco");
        assert_eq!(for_hour(19, 1), "Lado B, el mejor");
        assert_eq!(for_hour(3, 0), "Canciones para insomnes");
        assert_eq!(for_hour(5, 6), "¿Todavía despierto? Te acompaño");
        crate::i18n::set(crate::i18n::Lang::En);
        assert_eq!(for_hour(15, 0), "Flip the record");
        crate::i18n::set(crate::i18n::Lang::Es);
    }

    #[test]
    fn same_count_in_both_languages() {
        for (es, en) in [
            (MORNING_ES, MORNING_EN),
            (AFTERNOON_ES, AFTERNOON_EN),
            (NIGHT_ES, NIGHT_EN),
            (LATE_ES, LATE_EN),
        ] {
            assert_eq!(es.len(), en.len());
        }
    }
}
