//! Transición suave: con el ajuste prendido, la siguiente entra antes de que
//! termine la actual. Va en su propio archivo porque el ajuste es global y
//! cambiaría las otras pruebas del motor.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use surco_core::PlayerState;
use surco_player::{mix, Command, Options, Source};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

#[test]
fn next_song_starts_before_the_end_and_without_gap() {
    mix::set_crossfade(Duration::from_secs(2));
    let rt = tokio::runtime::Runtime::new().unwrap();
    let p = surco_player::spawn(None, rt.handle().clone(), Options { null_output: true }).unwrap();
    let first = Source::File(fixture("tone.m4a"));
    let second = Source::File(fixture("tone.m4a").with_file_name("tone-dash.m4a"));
    p.send(Command::Load(first));
    let start = Instant::now();
    while p.status().state != PlayerState::Playing {
        assert!(start.elapsed() < Duration::from_secs(5), "no arrancó");
        std::thread::sleep(Duration::from_millis(20));
    }
    p.send(Command::Preload(Some(second.clone())));
    std::thread::sleep(Duration::from_millis(500));
    let duration = p.status().duration.expect("duración");
    // A 3 s del final: la transición (2 s) arranca en ~1 s.
    p.send(Command::Seek(duration - Duration::from_secs(3)));

    let start = Instant::now();
    let mut rx = p.subscribe();
    loop {
        let s = rx.borrow_and_update().clone();
        assert_ne!(s.state, PlayerState::Idle, "pasó por Idle: hubo corte");
        assert!(!matches!(s.state, PlayerState::Error(_)), "{s:?}");
        if s.auto_advances == 1 {
            assert_eq!(s.source.as_ref(), Some(&second));
            // Sin transición tardaría ~3 s (lo que le quedaba a la primera).
            assert!(
                start.elapsed() < Duration::from_millis(2500),
                "{:?}",
                start.elapsed()
            );
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "no avanzó: {s:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    // La siguiente sigue sonando después de que la primera se calla.
    std::thread::sleep(Duration::from_millis(2500));
    let s = p.status();
    assert_eq!(s.state, PlayerState::Playing, "{s:?}");
    assert!(s.position >= Duration::from_secs(2), "{:?}", s.position);
}
