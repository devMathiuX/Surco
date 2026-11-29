//! Entrar con el link del mail ("magic link") en una app de escritorio.
//!
//! El link del mail verifica en Supabase y redirige a `redirect_to` con la
//! sesión en el fragmento (`#access_token=…&refresh_token=…`). El fragmento
//! no llega a ningún servidor, así que la app escucha en `127.0.0.1` y le
//! sirve al navegador una página mínima que se lo devuelve por POST.
//!
//! En el proyecto de Supabase hay que permitir la redirección:
//! Authentication > URL Configuration > Redirect URLs: `http://127.0.0.1:*/**`.

use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::{Client, Error, Result, Session};

/// Cuánto se espera a que se abra el link (lo que dura el link de Supabase).
pub const LINK_WAIT: Duration = Duration::from_secs(60 * 60);

const PAGE: &str = r#"<!doctype html><html><head><meta charset="utf-8"><title>Surco</title>
<style>body{font:16px system-ui,sans-serif;background:#111;color:#eee;display:grid;place-items:center;height:100vh;margin:0}</style>
</head><body><p id="m">Entrando…</p><script>
const h = location.hash.slice(1);
fetch("/token", {method: "POST", body: h}).then(r => r.text()).then(t => {
  document.getElementById("m").textContent = t;
}).catch(() => {
  document.getElementById("m").textContent = "No se pudo avisar a Surco. ¿Sigue abierto?";
});
</script></body></html>"#;

/// Escucha en un puerto libre de `127.0.0.1`. Devuelve el escucha y la URL
/// para pasar como `redirect_to`.
pub async fn bind() -> Result<(TcpListener, String)> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| Error::Local(e.to_string()))?;
    let port = listener
        .local_addr()
        .map_err(|e| Error::Local(e.to_string()))?
        .port();
    Ok((listener, format!("http://127.0.0.1:{port}/surco")))
}

/// Espera a que el navegador abra el link y devuelve la sesión.
pub async fn wait(client: &Client, listener: TcpListener) -> Result<Session> {
    let fragment = tokio::time::timeout(LINK_WAIT, accept(listener))
        .await
        .map_err(|_| Error::Local("el link venció".into()))??;
    let get = |k: &str| {
        fragment
            .split('&')
            .filter_map(|kv| kv.split_once('='))
            .find(|(key, _)| *key == k)
            .map(|(_, v)| decode(v))
    };
    if let Some(e) = get("error_description").or_else(|| get("error")) {
        return Err(Error::Api {
            status: 400,
            message: e,
        });
    }
    let (Some(access), Some(refresh)) = (get("access_token"), get("refresh_token")) else {
        return Err(Error::Api {
            status: 400,
            message: "el link no trajo la sesión".into(),
        });
    };
    let expires_at = get("expires_at").and_then(|v| v.parse().ok()).unwrap_or(0);
    client
        .session_from_tokens(access, refresh, expires_at)
        .await
}

/// Atiende pedidos hasta recibir el fragmento por POST.
async fn accept(listener: TcpListener) -> Result<String> {
    loop {
        let (mut stream, _) = listener
            .accept()
            .await
            .map_err(|e| Error::Local(e.to_string()))?;
        match handle(&mut stream).await {
            Ok(Some(fragment)) => return Ok(fragment),
            Ok(None) => {}
            Err(e) => tracing::debug!(error = %e, "pedido del navegador"),
        }
    }
}

async fn handle(stream: &mut TcpStream) -> std::io::Result<Option<String>> {
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    // Leer encabezados (y el cuerpo, que es chico).
    let (head_end, len) = loop {
        let n = tokio::time::timeout(Duration::from_secs(10), stream.read(&mut chunk))
            .await
            .map_err(|_| std::io::Error::other("timeout"))??;
        if n == 0 {
            return Ok(None);
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.len() > 64 * 1024 {
            return Ok(None);
        }
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&buf[..i]).to_lowercase();
            let len = head
                .lines()
                .find_map(|l| l.strip_prefix("content-length:"))
                .and_then(|v| v.trim().parse::<usize>().ok())
                .unwrap_or(0);
            break (i + 4, len);
        }
    };
    while buf.len() < head_end + len {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let line = head.lines().next().unwrap_or_default();
    let body = String::from_utf8_lossy(&buf[head_end..]).into_owned();
    if line.starts_with("POST /token") {
        let ok = body.contains("access_token=");
        let msg = if ok {
            "Listo: ya entraste. Podés cerrar esta pestaña y volver a Surco."
        } else {
            "El link no sirvió (puede haber vencido). Pedí otro desde Surco."
        };
        respond(stream, "text/plain; charset=utf-8", msg).await?;
        return Ok(Some(body));
    }
    if line.starts_with("GET /surco") {
        respond(stream, "text/html; charset=utf-8", PAGE).await?;
    } else {
        respond(stream, "text/plain", "").await?;
    }
    Ok(None)
}

async fn respond(stream: &mut TcpStream, kind: &str, body: &str) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body.as_bytes()).await?;
    stream.flush().await
}

/// Decodifica `%XX` y `+` de un valor de formulario.
fn decode(v: &str) -> String {
    let bytes = v.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => match u8::from_str_radix(&v[i + 1..i + 3], 16) {
                Ok(b) => {
                    out.push(b);
                    i += 2;
                }
                Err(_) => out.push(b'%'),
            },
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes() {
        assert_eq!(decode("a%20b+c"), "a b c");
        assert_eq!(decode("100%"), "100%");
    }

    #[tokio::test]
    async fn gets_the_fragment_from_the_browser() -> Result<()> {
        let (listener, url) = bind().await?;
        let task = tokio::spawn(accept(listener));
        let addr = url
            .trim_start_matches("http://")
            .trim_end_matches("/surco")
            .to_owned();
        // El navegador pide la página y después manda el fragmento.
        let mut s = TcpStream::connect(&addr)
            .await
            .map_err(|e| Error::Local(e.to_string()))?;
        s.write_all(b"GET /surco HTTP/1.1\r\nHost: x\r\n\r\n")
            .await
            .map_err(|e| Error::Local(e.to_string()))?;
        let mut page = String::new();
        s.read_to_string(&mut page)
            .await
            .map_err(|e| Error::Local(e.to_string()))?;
        assert!(page.contains("fetch(\"/token\""));
        let body = "access_token=a&refresh_token=b&expires_at=9";
        let mut s = TcpStream::connect(&addr)
            .await
            .map_err(|e| Error::Local(e.to_string()))?;
        s.write_all(
            format!(
                "POST /token HTTP/1.1\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        )
        .await
        .map_err(|e| Error::Local(e.to_string()))?;
        let got = task.await.map_err(|e| Error::Local(e.to_string()))??;
        assert_eq!(got, body);
        Ok(())
    }
}
