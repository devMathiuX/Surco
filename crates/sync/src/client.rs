//! Cliente REST de Supabase: Auth (código por mail) y PostgREST.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::{header, Method, RequestBuilder, Response, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{Error, Result};

/// Proyecto de Supabase. La clave es la pública ("publishable"/"anon"): la
/// seguridad la ponen las reglas por usuario (RLS), no la clave.
#[derive(Debug, Clone)]
pub struct Config {
    /// `https://<proyecto>.supabase.co`
    pub url: String,
    pub key: String,
}

/// Sesión abierta. `refresh_token` cambia cada vez que se renueva: hay que
/// guardar la sesión nueva.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub user_id: String,
    pub email: String,
    pub access_token: String,
    pub refresh_token: String,
    /// Segundos Unix en que vence `access_token`.
    pub expires_at: i64,
}

impl Session {
    /// Vence en menos de un minuto (o ya venció).
    pub fn expiring(&self) -> bool {
        self.expires_at - 60 <= now_secs()
    }
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[derive(Debug, Clone)]
pub struct Client {
    config: Config,
    http: reqwest::Client,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: String,
    expires_in: Option<i64>,
    expires_at: Option<i64>,
    user: User,
}

#[derive(Deserialize)]
struct User {
    id: String,
    email: Option<String>,
}

impl Client {
    pub fn new(config: Config) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .connect_timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_default();
        Self { config, http }
    }

    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        let url = format!("{}{}", self.config.url.trim_end_matches('/'), path);
        self.http
            .request(method, url)
            .header("apikey", &self.config.key)
            .header(header::CONTENT_TYPE, "application/json")
    }

    fn authed(&self, method: Method, path: &str, s: &Session) -> RequestBuilder {
        self.request(method, path)
            .header(header::AUTHORIZATION, format!("Bearer {}", s.access_token))
    }

    // ── Auth ────────────────────────────────────────────────────────────────

    /// Manda el mail para entrar (crea la cuenta si no existe). Según la
    /// plantilla del proyecto trae un código, un link o los dos; el link
    /// lleva a `redirect_to` (ver [`crate::link`]).
    pub async fn send_code(&self, email: &str, redirect_to: Option<&str>) -> Result<()> {
        let body = json!({ "email": email.trim(), "create_user": true });
        let path = match redirect_to {
            Some(r) => format!("/auth/v1/otp?redirect_to={}", encode(r)),
            None => "/auth/v1/otp".to_owned(),
        };
        let r = self
            .request(Method::POST, &path)
            .body(body.to_string())
            .send()
            .await?;
        check(r).await.map(drop)
    }

    /// Canjea el código del mail por una sesión.
    pub async fn verify_code(&self, email: &str, code: &str) -> Result<Session> {
        let code: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
        let body = json!({ "type": "email", "email": email.trim(), "token": code });
        let r = self
            .request(Method::POST, "/auth/v1/verify")
            .body(body.to_string())
            .send()
            .await?;
        session_from(check(r).await?).await
    }

    /// Sesión a partir de tokens que llegaron por otro lado (el link del mail).
    pub async fn session_from_tokens(
        &self,
        access_token: String,
        refresh_token: String,
        expires_at: i64,
    ) -> Result<Session> {
        let r = self
            .request(Method::GET, "/auth/v1/user")
            .header(header::AUTHORIZATION, format!("Bearer {access_token}"))
            .send()
            .await?;
        let user: User = serde_json::from_str(&check(r).await?.text().await?)?;
        Ok(Session {
            user_id: user.id,
            email: user.email.unwrap_or_default(),
            access_token,
            refresh_token,
            expires_at: if expires_at > 0 {
                expires_at
            } else {
                now_secs() + 3600
            },
        })
    }

    /// Entrar con contraseña (solo para tests: la app usa el código).
    pub async fn sign_in_password(&self, email: &str, password: &str) -> Result<Session> {
        let body = json!({ "email": email, "password": password });
        let r = self
            .request(Method::POST, "/auth/v1/token?grant_type=password")
            .body(body.to_string())
            .send()
            .await?;
        session_from(check(r).await?).await
    }

    /// Renueva la sesión. Un refresh token inválido es [`Error::SignedOut`].
    pub async fn refresh(&self, s: &Session) -> Result<Session> {
        let body = json!({ "refresh_token": s.refresh_token });
        let r = self
            .request(Method::POST, "/auth/v1/token?grant_type=refresh_token")
            .body(body.to_string())
            .send()
            .await?;
        match check(r).await {
            Ok(r) => session_from(r).await,
            Err(Error::Api { status, .. }) if (400..500).contains(&status) => Err(Error::SignedOut),
            Err(e) => Err(e),
        }
    }

    /// Cierra la sesión en el servidor (si falla, igual se olvida en local).
    pub async fn sign_out(&self, s: &Session) -> Result<()> {
        let r = self
            .authed(Method::POST, "/auth/v1/logout", s)
            .send()
            .await?;
        check(r).await.map(drop)
    }

    // ── Datos ───────────────────────────────────────────────────────────────

    /// Sube filas (inserta o actualiza por `user_id` + `key`).
    pub async fn upsert(
        &self,
        s: &Session,
        table: &str,
        key: &[&str],
        rows: &[Value],
    ) -> Result<()> {
        let conflict = std::iter::once("user_id")
            .chain(key.iter().copied())
            .collect::<Vec<_>>()
            .join(",");
        let r = self
            .authed(
                Method::POST,
                &format!("/rest/v1/{table}?on_conflict={conflict}"),
                s,
            )
            .header("Prefer", "resolution=merge-duplicates,return=minimal")
            .body(Value::Array(rows.to_vec()).to_string())
            .send()
            .await?;
        check(r).await.map(drop)
    }

    /// Filas cambiadas después de `since` (un `server_at`), las más viejas
    /// primero.
    pub async fn changed_since(
        &self,
        s: &Session,
        table: &str,
        since: Option<&str>,
        limit: usize,
    ) -> Result<Vec<Value>> {
        let mut path = format!("/rest/v1/{table}?select=*&order=server_at.asc&limit={limit}");
        if let Some(since) = since {
            path.push_str("&server_at=gt.");
            path.push_str(&encode(since));
        }
        let r = self.authed(Method::GET, &path, s).send().await?;
        let text = check(r).await?.text().await?;
        Ok(serde_json::from_str(&text)?)
    }

    /// Llama una función SQL sin argumentos (`/rest/v1/rpc/<name>`).
    pub async fn rpc(&self, s: &Session, name: &str) -> Result<()> {
        let r = self
            .authed(Method::POST, &format!("/rest/v1/rpc/{name}"), s)
            .body("{}")
            .send()
            .await?;
        check(r).await.map(drop)
    }

    /// Llama una función SQL con argumentos y devuelve lo que responde. Sin
    /// sesión va como anónimo (solo funciones abiertas a `anon`).
    pub async fn call(&self, s: Option<&Session>, name: &str, args: &Value) -> Result<Value> {
        let path = format!("/rest/v1/rpc/{name}");
        let req = match s {
            Some(s) => self.authed(Method::POST, &path, s),
            None => self.request(Method::POST, &path),
        };
        let r = check(req.body(args.to_string()).send().await?).await?;
        let text = r.text().await?;
        if text.trim().is_empty() {
            return Ok(Value::Null);
        }
        Ok(serde_json::from_str(&text)?)
    }
}

/// Codifica un valor para la query (los `+` de las zonas horarias, `:`…).
fn encode(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    for b in v.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Respuesta OK, o el error con el mensaje del servidor.
async fn check(r: Response) -> Result<Response> {
    let status = r.status();
    if status.is_success() {
        return Ok(r);
    }
    // Un proyecto pausado responde 540 (o 503 desde el proxy de Supabase).
    if status.as_u16() == 540 {
        return Err(Error::Paused);
    }
    let text = r.text().await.unwrap_or_default();
    if status == StatusCode::SERVICE_UNAVAILABLE && text.to_lowercase().contains("paused") {
        return Err(Error::Paused);
    }
    let message = serde_json::from_str::<Value>(&text)
        .ok()
        .and_then(|v| {
            ["msg", "message", "error_description", "error"]
                .iter()
                .find_map(|k| v.get(k).and_then(Value::as_str).map(str::to_owned))
        })
        .unwrap_or(text);
    Err(Error::Api {
        status: status.as_u16(),
        message,
    })
}

async fn session_from(r: Response) -> Result<Session> {
    let t: TokenResponse = serde_json::from_str(&r.text().await?)?;
    let expires_at = t
        .expires_at
        .unwrap_or_else(|| now_secs() + t.expires_in.unwrap_or(3600));
    Ok(Session {
        user_id: t.user.id,
        email: t.user.email.unwrap_or_default(),
        access_token: t.access_token,
        refresh_token: t.refresh_token,
        expires_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_timestamps() {
        assert_eq!(
            encode("2026-11-29T08:23:43.243961+00:00"),
            "2026-11-29T08%3A23%3A43.243961%2B00%3A00"
        );
    }
}
