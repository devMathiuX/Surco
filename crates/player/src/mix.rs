//! Volumen parejo entre canciones y transición suave (crossfade).
//!
//! Los dos ajustes viven en globales, como el ecualizador: el motor y cada
//! fuente los leen sin pasar por la GUI.
//!
//! - **Volumen parejo**: YouTube dice cuánto más fuerte que su referencia
//!   (-14 LUFS) suena cada audio. Con el ajuste prendido, lo que suena más
//!   fuerte se baja hasta la referencia; lo que suena más bajo queda igual
//!   (subirlo podría saturar). Es lo mismo que hace YouTube.
//! - **Transición suave**: los últimos segundos de una canción se mezclan con
//!   los primeros de la siguiente, una bajando y la otra subiendo.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

static NORMALIZE: AtomicBool = AtomicBool::new(false);
static CROSSFADE_MS: AtomicU32 = AtomicU32::new(0);

/// Atenuación máxima, en dB (por si YouTube da un valor raro).
const MAX_CUT_DB: f32 = 20.0;

/// Transición más larga que se acepta.
pub const MAX_CROSSFADE: Duration = Duration::from_secs(12);

/// Prende o apaga el volumen parejo. Se oye en unos 100 ms.
pub fn set_normalize(on: bool) {
    NORMALIZE.store(on, Ordering::Relaxed);
}

pub fn normalize() -> bool {
    NORMALIZE.load(Ordering::Relaxed)
}

/// Largo de la transición entre canciones (cero = sin transición, pegadas).
pub fn set_crossfade(d: Duration) {
    let ms = d.min(MAX_CROSSFADE).as_millis() as u32;
    CROSSFADE_MS.store(ms, Ordering::Relaxed);
}

pub fn crossfade() -> Duration {
    Duration::from_millis(u64::from(CROSSFADE_MS.load(Ordering::Relaxed)))
}

/// Ganancia lineal para un audio que suena `loudness_db` por encima de la
/// referencia, con el volumen parejo prendido. Solo baja, nunca sube.
pub fn gain_for(loudness_db: Option<f32>) -> f32 {
    match loudness_db {
        Some(db) if normalize() && db.is_finite() && db > 0.0 => {
            10.0_f32.powf(-db.min(MAX_CUT_DB) / 20.0)
        }
        _ => 1.0,
    }
}

/// Curva de potencia constante: a mitad de la transición las dos canciones
/// suenan a ~0,7 cada una y el volumen total no baja.
pub(crate) fn fade_curve(level: f32) -> f32 {
    (level.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2).sin()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_attenuates_when_enabled() {
        set_normalize(false);
        assert_eq!(gain_for(Some(6.0)), 1.0);
        set_normalize(true);
        assert!((gain_for(Some(6.0)) - 0.501).abs() < 0.01);
        assert_eq!(gain_for(Some(-4.0)), 1.0);
        assert_eq!(gain_for(None), 1.0);
        assert!(gain_for(Some(80.0)) >= 0.09);
        set_normalize(false);
    }

    #[test]
    fn crossfade_is_capped() {
        set_crossfade(Duration::from_secs(60));
        assert_eq!(crossfade(), MAX_CROSSFADE);
        set_crossfade(Duration::ZERO);
        assert_eq!(crossfade(), Duration::ZERO);
    }

    #[test]
    fn fade_curve_keeps_power() {
        assert_eq!(fade_curve(0.0), 0.0);
        assert!((fade_curve(1.0) - 1.0).abs() < 1e-6);
        let half = fade_curve(0.5);
        assert!((half * half * 2.0 - 1.0).abs() < 0.01);
    }
}
