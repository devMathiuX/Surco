//! Dos equipos sincronizando contra un Supabase de verdad.
//!
//! Ignorado por defecto. Para correrlo:
//! `SURCO_SUPABASE_URL=… SURCO_SUPABASE_KEY=… SURCO_SYNC_TEST_EMAIL=… \
//!  SURCO_SYNC_TEST_PASSWORD=… cargo test -p surco-storage --test cloud -- --ignored`
//! (un usuario de prueba con contraseña; la app usa el código por mail).

use surco_core::{Playlist, Track};
use surco_storage::{Store, SYNC_TABLES};
use surco_sync::{sync, Client, Config};

fn env(k: &str) -> Option<String> {
    std::env::var(k).ok().filter(|v| !v.is_empty())
}

#[test]
#[ignore = "necesita un proyecto de Supabase y un usuario de prueba"]
fn pc_and_phone_through_the_cloud() -> Result<(), Box<dyn std::error::Error>> {
    let (Some(url), Some(key), Some(email), Some(password)) = (
        env("SURCO_SUPABASE_URL"),
        env("SURCO_SUPABASE_KEY"),
        env("SURCO_SYNC_TEST_EMAIL"),
        env("SURCO_SYNC_TEST_PASSWORD"),
    ) else {
        return Ok(());
    };
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    rt.block_on(async {
        let client = Client::new(Config { url, key });
        let mut session = client.sign_in_password(&email, &password).await?;
        // Una playlist con un ID único por corrida.
        let id = format!("test:{}", surco_storage::now_ms());

        let mut pc = Store::open_in_memory()?;
        let mut phone = Store::open_in_memory()?;
        pc.sync_begin(&session.user_id)?;
        phone.sync_begin(&session.user_id)?;
        // Que el celular no traiga todo lo de corridas anteriores.
        sync(&client, &mut session, &mut phone, SYNC_TABLES).await?;

        let track = Track {
            title: "Persiana Americana".into(),
            artists: vec!["Soda Stereo".into()],
            album: None,
            duration_ms: 290_000,
            isrc: None,
            spotify_id: Some("sp-test".into()),
        };
        pc.save_playlist(
            &Playlist {
                id: id.clone(),
                name: "Prueba".into(),
                tracks: vec![track],
            },
            "propia",
        )?;
        let r = sync(&client, &mut session, &mut pc, SYNC_TABLES).await?;
        assert!(r.pushed >= 1, "{r:?}");

        let r = sync(&client, &mut session, &mut phone, SYNC_TABLES).await?;
        assert!(r.changed.contains(&"playlists"), "{r:?}");
        let got = phone.playlists()?;
        let p = got.iter().find(|p| p.playlist.id == id).ok_or("no llegó")?;
        assert_eq!(p.playlist.tracks.len(), 1);

        // Borrarla en el celular la borra en la PC.
        phone.delete_playlist(&id)?;
        sync(&client, &mut session, &mut phone, SYNC_TABLES).await?;
        sync(&client, &mut session, &mut pc, SYNC_TABLES).await?;
        assert!(pc.playlists()?.iter().all(|p| p.playlist.id != id));
        Ok::<_, Box<dyn std::error::Error>>(())
    })
}
