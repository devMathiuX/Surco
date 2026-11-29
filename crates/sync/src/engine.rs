//! Una vuelta de sincronización: subir lo que cambió acá y traer lo que
//! cambió en la nube. Gana la última escritura por fila (`updated_at`).

use serde_json::Value;
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

use crate::{Client, Error, Result, Session};

/// Una tabla que se sincroniza: nombre (igual en local y en la nube) y las
/// columnas que, junto con `user_id`, identifican una fila.
#[derive(Debug, Clone, Copy)]
pub struct Table {
    pub name: &'static str,
    pub key: &'static [&'static str],
    /// Filas por pedido al subir (las playlists pesan más).
    pub batch: usize,
}

/// Lo que la app le da al motor sobre su base local.
pub trait Local {
    /// Filas por subir (como las espera la nube: columnas de la tabla más
    /// `updated_at` y `deleted`), hasta `limit`.
    fn dirty(&mut self, table: &str, limit: usize) -> std::result::Result<Vec<Value>, String>;
    /// Ya se subieron: marcarlas como limpias si no cambiaron mientras tanto
    /// (mismo `updated_at`).
    fn mark_clean(&mut self, table: &str, rows: &[Value]) -> std::result::Result<(), String>;
    /// Aplica filas de la nube; solo las que son más nuevas que la local.
    /// Devuelve si cambió algo.
    fn apply(&mut self, table: &str, rows: &[Value]) -> std::result::Result<bool, String>;
    /// Último `server_at` traído de esta tabla.
    fn cursor(&self, table: &str) -> Option<String>;
    fn set_cursor(&mut self, table: &str, cursor: &str) -> std::result::Result<(), String>;
}

/// Resultado de una vuelta.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub pushed: usize,
    pub pulled: usize,
    /// Tablas donde cambió algo en local (la app las recarga).
    pub changed: Vec<&'static str>,
}

/// Filas por pedido al traer.
const PAGE: usize = 1000;
/// Se vuelve a pedir un poco antes del cursor: una transacción que empezó
/// antes pero terminó después del último pedido tiene un `server_at` menor.
const OVERLAP_SECS: i64 = 30;

/// Sube y trae todas las tablas. Renueva la sesión si hace falta (`session`
/// queda con la nueva: guardarla).
pub async fn sync(
    client: &Client,
    session: &mut Session,
    local: &mut impl Local,
    tables: &[Table],
) -> Result<Report> {
    if session.expiring() {
        *session = client.refresh(session).await?;
    }
    let mut report = Report::default();
    for table in tables {
        report.pushed += push(client, session, local, table).await?;
    }
    for table in tables {
        let (pulled, changed) = pull(client, session, local, table).await?;
        report.pulled += pulled;
        if changed {
            report.changed.push(table.name);
        }
    }
    Ok(report)
}

/// Reintenta una vez con la sesión renovada si el token venció (401).
macro_rules! with_refresh {
    ($client:expr, $session:expr, $call:expr) => {{
        match $call {
            Err(Error::Api { status: 401, .. }) => {
                *$session = $client.refresh($session).await?;
                $call
            }
            r => r,
        }
    }};
}

async fn push(
    client: &Client,
    session: &mut Session,
    local: &mut impl Local,
    table: &Table,
) -> Result<usize> {
    let mut total = 0;
    loop {
        let rows = local.dirty(table.name, table.batch).map_err(Error::Local)?;
        if rows.is_empty() {
            return Ok(total);
        }
        with_refresh!(
            client,
            session,
            client.upsert(session, table.name, table.key, &rows).await
        )?;
        local.mark_clean(table.name, &rows).map_err(Error::Local)?;
        total += rows.len();
        if rows.len() < table.batch {
            return Ok(total);
        }
    }
}

async fn pull(
    client: &Client,
    session: &mut Session,
    local: &mut impl Local,
    table: &Table,
) -> Result<(usize, bool)> {
    let mut total = 0;
    let mut changed = false;
    let mut cursor = local.cursor(table.name);
    let mut since = cursor.as_deref().map(back_off);
    loop {
        let rows = with_refresh!(
            client,
            session,
            client
                .changed_since(session, table.name, since.as_deref(), PAGE)
                .await
        )?;
        if rows.is_empty() {
            break;
        }
        changed |= local.apply(table.name, &rows).map_err(Error::Local)?;
        total += rows.len();
        let last = rows
            .last()
            .and_then(|r| r.get("server_at"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        if rows.len() < PAGE {
            if let Some(last) = last {
                if cursor.as_deref().is_none_or(|c| newer(&last, c)) {
                    cursor = Some(last);
                }
            }
            break;
        }
        // Página llena: la próxima empieza justo después (sin solapar, o no
        // termina nunca si hay más de PAGE filas en esos 30 s).
        since = last.clone();
        cursor = last;
    }
    if let Some(c) = &cursor {
        local.set_cursor(table.name, c).map_err(Error::Local)?;
    }
    Ok((total, changed))
}

fn parse(ts: &str) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(ts, &Rfc3339).ok()
}

/// `a` es posterior a `b` (si no se pueden leer, se compara el texto).
fn newer(a: &str, b: &str) -> bool {
    match (parse(a), parse(b)) {
        (Some(a), Some(b)) => a > b,
        _ => a > b,
    }
}

/// El cursor, unos segundos antes.
fn back_off(cursor: &str) -> String {
    parse(cursor)
        .map(|t| t - time::Duration::seconds(OVERLAP_SECS))
        .and_then(|t| t.format(&Rfc3339).ok())
        .unwrap_or_else(|| cursor.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_overlap() {
        assert_eq!(
            back_off("2026-11-29T08:23:43.243961+00:00"),
            "2026-11-29T08:23:13.243961Z"
        );
        assert!(newer(
            "2026-11-29T08:23:43.5+00:00",
            "2026-11-29T08:23:43.243961+00:00"
        ));
    }
}
