//! Sincronización con la cuenta: la base local como [`surco_sync::Local`].
//!
//! Tablas de la nube (ver `supabase/migrations/`): `playlists` (con las
//! canciones adentro como JSON), `manual_matches` (videos elegidos a mano),
//! `history` y `settings` (solo [`SYNCED_SETTINGS`]).

use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use surco_core::Track;
use surco_resolver::Match;
use surco_sync::{Local, Table};

use crate::{now, Result, Store, HISTORY_LIMIT, SYNCED_SETTINGS};

/// Las tablas que viajan, en el orden en que se suben.
pub const TABLES: &[Table] = &[
    Table {
        name: "settings",
        key: &["key"],
        batch: 200,
    },
    Table {
        name: "playlists",
        key: &["id"],
        batch: 20,
    },
    Table {
        name: "manual_matches",
        key: &["key"],
        batch: 500,
    },
    Table {
        name: "history",
        key: &["uid"],
        batch: 500,
    },
];

const USER: &str = "user";

type Res<T> = std::result::Result<T, String>;

fn s<T>(r: Result<T>) -> Res<T> {
    r.map_err(|e| e.to_string())
}

fn str_of<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(Value::as_str)
}

fn i64_of(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(Value::as_i64).unwrap_or(0)
}

fn deleted(v: &Value) -> bool {
    v.get("deleted").and_then(Value::as_bool).unwrap_or(false)
}

impl Store {
    /// Hay algo por subir.
    pub fn has_dirty(&self) -> Result<bool> {
        let n: i64 = self.conn.query_row(
            "SELECT (SELECT COUNT(*) FROM playlists WHERE dirty = 1)
                  + (SELECT COUNT(*) FROM matches WHERE dirty = 1)
                  + (SELECT COUNT(*) FROM history WHERE dirty = 1)
                  + (SELECT COUNT(*) FROM settings WHERE dirty = 1)",
            [],
            |r| r.get(0),
        )?;
        Ok(n > 0)
    }

    /// Prepara la base para la cuenta `user_id`. Si es otra que la última
    /// (o la primera vez), se olvidan los cursores y todo queda para subir:
    /// lo del equipo se junta con lo de la nube.
    pub fn sync_begin(&mut self, user_id: &str) -> Result<()> {
        let last: Option<String> = self
            .conn
            .query_row("SELECT value FROM sync_state WHERE key = ?1", [USER], |r| {
                r.get(0)
            })
            .optional()?;
        if last.as_deref() == Some(user_id) {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM sync_state", [])?;
        tx.execute(
            "INSERT INTO sync_state (key, value) VALUES (?1, ?2)",
            params![USER, user_id],
        )?;
        tx.execute("UPDATE playlists SET dirty = 1", [])?;
        tx.execute("UPDATE matches SET dirty = manual", [])?;
        tx.execute("UPDATE history SET dirty = 1", [])?;
        let keys = SYNCED_SETTINGS
            .iter()
            .map(|k| format!("'{k}'"))
            .collect::<Vec<_>>()
            .join(",");
        tx.execute(
            &format!("UPDATE settings SET dirty = (key IN ({keys}))"),
            [],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Se cerró la sesión: la próxima cuenta vuelve a juntar todo.
    pub fn sync_end(&mut self) -> Result<()> {
        self.conn.execute("DELETE FROM sync_state", [])?;
        Ok(())
    }

    fn dirty_rows(&self, table: &str, limit: usize) -> Result<Vec<Value>> {
        let limit = limit as i64;
        let mut out = Vec::new();
        match table {
            "settings" => {
                let mut st = self
                    .conn
                    .prepare("SELECT key, value, mtime FROM settings WHERE dirty = 1 LIMIT ?1")?;
                let rows = st.query_map([limit], |r| {
                    Ok(json!({
                        "key": r.get::<_, String>(0)?,
                        "value": r.get::<_, String>(1)?,
                        "updated_at": r.get::<_, i64>(2)?,
                        "deleted": false,
                    }))
                })?;
                for r in rows {
                    let r = r?;
                    // Un ajuste que no viaja no debería estar marcado.
                    if str_of(&r, "key").is_some_and(|k| SYNCED_SETTINGS.contains(&k)) {
                        out.push(r);
                    } else if let Some(k) = str_of(&r, "key") {
                        self.conn
                            .execute("UPDATE settings SET dirty = 0 WHERE key = ?1", [k])?;
                    }
                }
            }
            "playlists" => {
                let mut st = self.conn.prepare(
                    "SELECT id, name, source, position, mtime, deleted
                     FROM playlists WHERE dirty = 1 LIMIT ?1",
                )?;
                let heads = st
                    .query_map([limit], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, String>(2)?,
                            r.get::<_, i64>(3)?,
                            r.get::<_, i64>(4)?,
                            r.get::<_, bool>(5)?,
                        ))
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                for (id, name, source, position, mtime, del) in heads {
                    let tracks = if del {
                        Vec::new()
                    } else {
                        self.tracks_of(&id)?
                    };
                    out.push(json!({
                        "id": id,
                        "name": name,
                        "source": source,
                        "position": position,
                        "tracks": tracks,
                        "updated_at": mtime,
                        "deleted": del,
                    }));
                }
            }
            "manual_matches" => {
                let mut st = self.conn.prepare(
                    "SELECT key, youtube_id, manual, data, mtime
                     FROM matches WHERE dirty = 1 LIMIT ?1",
                )?;
                let rows = st
                    .query_map([limit], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, bool>(2)?,
                            r.get::<_, String>(3)?,
                            r.get::<_, i64>(4)?,
                        ))
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                for (key, youtube_id, manual, data, mtime) in rows {
                    let data: Value = serde_json::from_str(&data).unwrap_or(Value::Null);
                    out.push(json!({
                        "key": key,
                        "youtube_id": youtube_id,
                        "data": data,
                        "updated_at": mtime,
                        // Dejó de ser elegido a mano: se borra de la nube.
                        "deleted": !manual,
                    }));
                }
            }
            "history" => {
                let mut st = self.conn.prepare(
                    "SELECT uid, played_at, playlist_id, title, artists, album,
                            duration_ms, spotify_id, youtube_id
                     FROM history WHERE dirty = 1 LIMIT ?1",
                )?;
                let rows = st.query_map([limit], |r| {
                    let artists: String = r.get(4)?;
                    let played_at: i64 = r.get(1)?;
                    Ok(json!({
                        "uid": r.get::<_, String>(0)?,
                        "played_at": played_at,
                        "playlist_id": r.get::<_, Option<String>>(2)?,
                        "track": {
                            "title": r.get::<_, String>(3)?,
                            "artists": serde_json::from_str::<Value>(&artists)
                                .unwrap_or(Value::Array(Vec::new())),
                            "album": r.get::<_, Option<String>>(5)?,
                            "duration_ms": r.get::<_, Option<i64>>(6)?.unwrap_or(0),
                            "isrc": null,
                            "spotify_id": r.get::<_, Option<String>>(7)?,
                        },
                        "youtube_id": r.get::<_, Option<String>>(8)?,
                        "updated_at": played_at * 1000,
                        "deleted": false,
                    }))
                })?;
                for r in rows {
                    out.push(r?);
                }
            }
            _ => {}
        }
        Ok(out)
    }

    fn tracks_of(&self, id: &str) -> Result<Vec<Track>> {
        let mut st = self.conn.prepare(
            "SELECT title, artists, album, duration_ms, isrc, spotify_id
             FROM tracks WHERE playlist_id = ?1 ORDER BY idx",
        )?;
        let rows = st
            .query_map([id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, Option<String>>(5)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.into_iter()
            .map(|(title, artists, album, ms, isrc, spotify_id)| {
                Ok(Track {
                    title,
                    artists: serde_json::from_str(&artists)?,
                    album,
                    duration_ms: ms.max(0) as u64,
                    isrc,
                    spotify_id,
                })
            })
            .collect()
    }

    fn clean(&mut self, table: &str, rows: &[Value]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for r in rows {
            let at = i64_of(r, "updated_at");
            match table {
                "settings" => tx.execute(
                    "UPDATE settings SET dirty = 0 WHERE key = ?1 AND mtime = ?2",
                    params![str_of(r, "key"), at],
                )?,
                "playlists" => tx.execute(
                    "UPDATE playlists SET dirty = 0 WHERE id = ?1 AND mtime = ?2",
                    params![str_of(r, "id"), at],
                )?,
                "manual_matches" => tx.execute(
                    "UPDATE matches SET dirty = 0 WHERE key = ?1 AND mtime = ?2",
                    params![str_of(r, "key"), at],
                )?,
                "history" => tx.execute(
                    "UPDATE history SET dirty = 0 WHERE uid = ?1",
                    params![str_of(r, "uid")],
                )?,
                _ => 0,
            };
        }
        tx.commit()?;
        Ok(())
    }

    fn apply_rows(&mut self, table: &str, rows: &[Value]) -> Result<bool> {
        let tx = self.conn.transaction()?;
        let mut changed = false;
        for r in rows {
            let at = i64_of(r, "updated_at");
            match table {
                "settings" => {
                    let (Some(key), Some(value)) = (str_of(r, "key"), str_of(r, "value")) else {
                        continue;
                    };
                    if deleted(r) || !SYNCED_SETTINGS.contains(&key) {
                        continue;
                    }
                    changed |= tx.execute(
                        "INSERT INTO settings (key, value, mtime, dirty) VALUES (?1, ?2, ?3, 0)
                         ON CONFLICT(key) DO UPDATE SET value = excluded.value,
                           mtime = excluded.mtime, dirty = 0
                         WHERE settings.mtime < excluded.mtime",
                        params![key, value, at],
                    )? > 0;
                }
                "playlists" => {
                    let Some(id) = str_of(r, "id") else { continue };
                    let local: Option<i64> = tx
                        .query_row("SELECT mtime FROM playlists WHERE id = ?1", [id], |x| {
                            x.get(0)
                        })
                        .optional()?;
                    if local.is_some_and(|m| m >= at) {
                        continue;
                    }
                    changed = true;
                    tx.execute("DELETE FROM tracks WHERE playlist_id = ?1", [id])?;
                    let del = deleted(r);
                    tx.execute(
                        "INSERT INTO playlists
                           (id, name, source, position, imported_at, mtime, deleted, dirty)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0)
                         ON CONFLICT(id) DO UPDATE SET name = excluded.name,
                           source = excluded.source, position = excluded.position,
                           mtime = excluded.mtime, deleted = excluded.deleted, dirty = 0",
                        params![
                            id,
                            str_of(r, "name").unwrap_or_default(),
                            str_of(r, "source").unwrap_or_default(),
                            i64_of(r, "position"),
                            now(),
                            at,
                            del,
                        ],
                    )?;
                    if del {
                        continue;
                    }
                    let tracks: Vec<Track> = r
                        .get("tracks")
                        .cloned()
                        .map(serde_json::from_value)
                        .transpose()?
                        .unwrap_or_default();
                    let mut st = tx.prepare(
                        "INSERT INTO tracks
                         (playlist_id, idx, title, artists, album, duration_ms, isrc, spotify_id)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    )?;
                    for (i, t) in tracks.iter().enumerate() {
                        st.execute(params![
                            id,
                            i as i64,
                            t.title,
                            serde_json::to_string(&t.artists)?,
                            t.album,
                            t.duration_ms as i64,
                            t.isrc,
                            t.spotify_id,
                        ])?;
                    }
                }
                "manual_matches" => {
                    let Some(key) = str_of(r, "key") else {
                        continue;
                    };
                    let local: Option<(i64, bool)> = tx
                        .query_row(
                            "SELECT mtime, manual FROM matches WHERE key = ?1",
                            [key],
                            |x| Ok((x.get(0)?, x.get(1)?)),
                        )
                        .optional()?;
                    if local.is_some_and(|(m, _)| m >= at) {
                        continue;
                    }
                    if deleted(r) {
                        // Ya no está elegido a mano: se olvida y se vuelve a buscar.
                        if local.is_some_and(|(_, manual)| manual) {
                            tx.execute("DELETE FROM matches WHERE key = ?1", [key])?;
                            changed = true;
                        }
                        continue;
                    }
                    let Ok(mut m) = serde_json::from_value::<Match>(
                        r.get("data").cloned().unwrap_or(Value::Null),
                    ) else {
                        continue;
                    };
                    m.manual = true;
                    tx.execute(
                        "INSERT INTO matches (key, youtube_id, score, manual, data, updated_at, mtime, dirty)
                         VALUES (?1, ?2, ?3, 1, ?4, ?5, ?6, 0)
                         ON CONFLICT(key) DO UPDATE SET youtube_id = excluded.youtube_id,
                           score = excluded.score, manual = 1, data = excluded.data,
                           updated_at = excluded.updated_at, mtime = excluded.mtime, dirty = 0",
                        params![key, m.youtube_id, m.score, serde_json::to_string(&m)?, now(), at],
                    )?;
                    changed = true;
                }
                "history" => {
                    let Some(uid) = str_of(r, "uid") else {
                        continue;
                    };
                    if deleted(r) {
                        continue;
                    }
                    let Ok(t) = serde_json::from_value::<Track>(
                        r.get("track").cloned().unwrap_or(Value::Null),
                    ) else {
                        continue;
                    };
                    changed |= tx.execute(
                        "INSERT OR IGNORE INTO history
                         (played_at, playlist_id, title, artists, youtube_id, album,
                          duration_ms, spotify_id, uid, dirty)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0)",
                        params![
                            i64_of(r, "played_at"),
                            str_of(r, "playlist_id"),
                            t.title,
                            serde_json::to_string(&t.artists)?,
                            str_of(r, "youtube_id"),
                            t.album,
                            t.duration_ms as i64,
                            t.spotify_id,
                            uid,
                        ],
                    )? > 0;
                }
                _ => {}
            }
        }
        if table == "history" && changed {
            tx.execute(
                "DELETE FROM history WHERE id IN (
                   SELECT id FROM history ORDER BY played_at DESC, id DESC
                   LIMIT -1 OFFSET ?1)",
                [HISTORY_LIMIT],
            )?;
        }
        tx.commit()?;
        Ok(changed)
    }
}

impl Local for Store {
    fn dirty(&mut self, table: &str, limit: usize) -> Res<Vec<Value>> {
        s(self.dirty_rows(table, limit))
    }

    fn mark_clean(&mut self, table: &str, rows: &[Value]) -> Res<()> {
        s(self.clean(table, rows))
    }

    fn apply(&mut self, table: &str, rows: &[Value]) -> Res<bool> {
        s(self.apply_rows(table, rows))
    }

    fn cursor(&self, table: &str) -> Option<String> {
        self.conn
            .query_row(
                "SELECT value FROM sync_state WHERE key = ?1",
                [format!("cursor:{table}")],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
    }

    fn set_cursor(&mut self, table: &str, cursor: &str) -> Res<()> {
        self.conn
            .execute(
                "INSERT INTO sync_state (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![format!("cursor:{table}"), cursor],
            )
            .map(drop)
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use surco_core::Playlist;

    fn track(t: &str) -> Track {
        Track {
            title: t.into(),
            artists: vec!["Cerati".into()],
            album: None,
            duration_ms: 200_000,
            isrc: None,
            spotify_id: Some(format!("sp-{t}")),
        }
    }

    fn ok<T>(r: Res<T>) -> Result<T> {
        r.map_err(|e| crate::Error::Io(std::io::Error::other(e)))
    }

    /// Lleva todo lo marcado de `a` a `b`, como haría la nube.
    fn carry(a: &mut Store, b: &mut Store) -> Result<bool> {
        let mut changed = false;
        for t in TABLES {
            let rows = ok(a.dirty(t.name, 10_000))?;
            ok(a.mark_clean(t.name, &rows))?;
            changed |= ok(b.apply(t.name, &rows))?;
        }
        Ok(changed)
    }

    #[test]
    fn two_devices_converge() -> Result<()> {
        let mut pc = Store::open_in_memory()?;
        let mut phone = Store::open_in_memory()?;
        pc.sync_begin("u1")?;
        phone.sync_begin("u1")?;

        pc.save_playlist(
            &Playlist {
                id: "p".into(),
                name: "Rock".into(),
                tracks: vec![track("a"), track("b")],
            },
            "propia",
        )?;
        pc.set_setting("theme", "4")?;
        pc.set_setting("ui_scale", "130")?;
        pc.record_play(&track("a"), Some("p"), Some("vid"))?;
        let mut m = Match {
            youtube_id: "yyyyyyyyyyy".into(),
            score: 50,
            manual: true,
            candidates: Vec::new(),
        };
        pc.save_match("sp-a", &m)?;
        assert!(pc.has_dirty()?);
        assert!(carry(&mut pc, &mut phone)?);
        assert!(!pc.has_dirty()?);

        assert_eq!(phone.playlists()?, pc.playlists()?);
        assert_eq!(phone.setting("theme")?.as_deref(), Some("4"));
        assert_eq!(phone.setting("ui_scale")?, None);
        assert_eq!(phone.recent(5)?, pc.recent(5)?);
        assert_eq!(phone.matches()?, pc.matches()?);
        // Lo que llegó no vuelve a subir.
        assert!(!phone.has_dirty()?);
        // Traerlo de nuevo no cambia nada.
        assert!(!carry(&mut pc, &mut phone)?);

        // El celular borra la playlist y el video deja de ser a mano.
        std::thread::sleep(std::time::Duration::from_millis(5));
        phone.delete_playlist("p")?;
        m.manual = false;
        phone.save_match("sp-a", &m)?;
        assert!(carry(&mut phone, &mut pc)?);
        assert!(pc.playlists()?.is_empty());
        assert!(pc.matches()?.is_empty());

        // Una versión vieja no pisa la nueva.
        let old = json!({"id": "p", "name": "Vieja", "source": "propia",
                         "position": 0, "tracks": [], "updated_at": 1, "deleted": false});
        assert!(!ok(pc.apply("playlists", &[old]))?);
        assert!(pc.playlists()?.is_empty());
        Ok(())
    }

    #[test]
    fn new_account_marks_everything() -> Result<()> {
        let mut s = Store::open_in_memory()?;
        s.save_playlist(
            &Playlist {
                id: "p".into(),
                name: "P".into(),
                tracks: vec![],
            },
            "CSV",
        )?;
        s.record_play(&track("a"), None, None)?;
        for t in TABLES {
            let rows = ok(s.dirty(t.name, 100))?;
            ok(s.mark_clean(t.name, &rows))?;
        }
        assert!(!s.has_dirty()?);
        s.sync_begin("u1")?;
        assert!(s.has_dirty()?);
        ok(s.set_cursor("history", "x"))?;
        s.sync_begin("u1")?; // misma cuenta: no cambia nada
        assert_eq!(s.cursor("history").as_deref(), Some("x"));
        s.sync_begin("u2")?;
        assert_eq!(s.cursor("history"), None);
        Ok(())
    }
}
