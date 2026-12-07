//! Audio de un video con la sesión de YouTube del usuario, sin yt-dlp (para
//! el teléfono, donde no hay yt-dlp).
//!
//! Lo mismo que hace yt-dlp en la PC con una cuenta: pide el video con el
//! cliente de TV (`TVHTML5`, acepta la sesión y no pide PO token) y resuelve
//! los desafíos de JavaScript de la URL (firma `s` y parámetro `n`) con el
//! solver de yt-dlp ([`ejs`](https://github.com/yt-dlp/ejs), en
//! `src/ejs/`). El JavaScript lo corre el motor del sistema ([`JsEngine`]:
//! V8 en Android, JavaScriptCore en iPhone), que lo hace en uno o dos
//! segundos; el reproductor ya procesado queda guardado en disco y las
//! siguientes veces es más rápido.
//!
//! Solo se usa para videos con restricción de edad (ver
//! [`crate::login`]).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use sha1::{Digest, Sha1};

use crate::{Error, Result, StreamInfo};

/// `User-Agent` del cliente de TV (el mismo que usa yt-dlp).
pub const TV_USER_AGENT: &str = "Mozilla/5.0 (ChromiumStylePlatform) Cobalt/25.lts.30.1034943-gold (unlike Gecko), Unknown_TV_Unknown_0/Unknown (Unknown, Unknown)";
const TV_CLIENT_ID: &str = "7";
const ORIGIN: &str = "https://www.youtube.com";
/// Cada cuánto se vuelve a leer la configuración de la página de TV
/// (versión del cliente y reproductor actual).
const CONFIG_TTL: Duration = Duration::from_secs(60 * 60);
const TIMEOUT: Duration = Duration::from_secs(20);

const SOLVER_LIB: &str = include_str!("ejs/lib.min.js");
const SOLVER_CORE: &str = include_str!("ejs/core.min.js");

/// Motor de JavaScript del sistema. Recibe un script y devuelve el valor de
/// su última expresión (un texto). Se llama desde un hilo aparte: puede
/// bloquear.
pub trait JsEngine: Send + Sync {
    fn evaluate(&self, script: &str) -> std::result::Result<String, String>;
}

/// Las cookies de la sesión de YouTube (las de un navegador con la cuenta
/// abierta), como el encabezado `Cookie`.
pub struct Session {
    cookies: Mutex<Vec<(String, String)>>,
}

impl std::fmt::Debug for Session {
    // Nunca escribir las cookies en el log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Session(..)")
    }
}

impl Session {
    /// Desde un encabezado `Cookie` (`a=1; b=2`). `None` si no hay una
    /// sesión de YouTube abierta.
    pub fn from_header(header: &str) -> Option<Self> {
        let cookies: Vec<(String, String)> = header
            .split(';')
            .filter_map(|p| {
                let (k, v) = p.trim().split_once('=')?;
                (!k.is_empty()).then(|| (k.trim().to_owned(), v.trim().to_owned()))
            })
            .collect();
        let s = Self {
            cookies: Mutex::new(cookies),
        };
        s.is_logged_in().then_some(s)
    }

    /// El encabezado `Cookie` (también para guardarlo).
    pub fn header(&self) -> String {
        self.cookies
            .lock()
            .map(|c| {
                c.iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join("; ")
            })
            .unwrap_or_default()
    }

    fn get(&self, name: &str) -> Option<String> {
        self.cookies
            .lock()
            .ok()?
            .iter()
            .find(|(k, v)| k == name && !v.is_empty())
            .map(|(_, v)| v.clone())
    }

    /// Lo mismo que mira yt-dlp: `LOGIN_INFO` y una cookie `SAPISID`.
    pub fn is_logged_in(&self) -> bool {
        self.get("LOGIN_INFO").is_some()
            && (self.get("SAPISID").is_some() || self.get("__Secure-3PAPISID").is_some())
    }

    /// Encabezado `Authorization` de la sesión (como el de youtube.com).
    fn authorization(&self, now: u64) -> Option<String> {
        let sapisid = self
            .get("SAPISID")
            .or_else(|| self.get("__Secure-3PAPISID"));
        let parts: Vec<String> = [
            ("SAPISIDHASH", sapisid),
            ("SAPISID1PHASH", self.get("__Secure-1PAPISID")),
            ("SAPISID3PHASH", self.get("__Secure-3PAPISID")),
        ]
        .into_iter()
        .filter_map(|(scheme, sid)| Some(sid_hash(scheme, &sid?, now)))
        .collect();
        (!parts.is_empty()).then(|| parts.join(" "))
    }

    /// Toma las cookies que YouTube renovó (`Set-Cookie`). `true` si cambió
    /// alguna: hay que guardar la sesión de nuevo.
    fn absorb(&self, headers: &reqwest::header::HeaderMap) -> bool {
        let Ok(mut cookies) = self.cookies.lock() else {
            return false;
        };
        let mut changed = false;
        for value in headers.get_all(reqwest::header::SET_COOKIE) {
            let Ok(value) = value.to_str() else { continue };
            let mut attrs = value.split(';');
            let Some((name, val)) = attrs.next().and_then(|kv| kv.trim().split_once('=')) else {
                continue;
            };
            let deleting = val.is_empty()
                || attrs.any(|a| {
                    let a = a.trim().to_ascii_lowercase();
                    a == "max-age=0" || a.starts_with("expires=thu, 01 jan 1970")
                });
            // Solo se renuevan las que ya estaban; nunca se borra la sesión
            // por una respuesta.
            if deleting {
                continue;
            }
            if let Some(slot) = cookies.iter_mut().find(|(k, _)| k == name) {
                if slot.1 != val {
                    slot.1 = val.to_owned();
                    changed = true;
                }
            }
        }
        changed
    }
}

fn sid_hash(scheme: &str, sid: &str, now: u64) -> String {
    let hash = Sha1::digest(format!("{now} {sid} {ORIGIN}").as_bytes());
    let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    format!("{scheme} {now}_{hex}")
}

#[derive(Debug, Clone)]
struct TvConfig {
    version: String,
    /// URL del reproductor de JavaScript.
    player_url: String,
    visitor: Option<String>,
    at: Instant,
}

/// El reproductor de JavaScript, ya procesado por el solver si se pudo.
#[derive(Debug, Clone)]
struct Player {
    url: String,
    sts: u64,
    code: Arc<String>,
    preprocessed: bool,
}

/// Pide el audio con la sesión. Uno por app: guarda la configuración y el
/// reproductor de JavaScript.
pub struct LoggedPlayer {
    engine: Arc<dyn JsEngine>,
    cache_dir: PathBuf,
    config: Mutex<Option<TvConfig>>,
    player: tokio::sync::Mutex<Option<Player>>,
}

impl std::fmt::Debug for LoggedPlayer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoggedPlayer").finish_non_exhaustive()
    }
}

impl LoggedPlayer {
    /// `cache_dir`: donde guardar el reproductor ya procesado.
    pub fn new(engine: Arc<dyn JsEngine>, cache_dir: PathBuf) -> Self {
        Self {
            engine,
            cache_dir,
            config: Mutex::new(None),
            player: tokio::sync::Mutex::new(None),
        }
    }

    /// URL del audio de `video` con la sesión. Devuelve también si YouTube
    /// renovó cookies (hay que guardar `session.header()`).
    pub async fn stream_info(
        &self,
        client: &reqwest::Client,
        session: &Session,
        video: &str,
    ) -> Result<(StreamInfo, bool)> {
        let mut renewed = false;
        let config = self.config(client, session, &mut renewed).await?;
        let player = self.player(client, &config.player_url).await?;
        let response = self
            .request_player(client, session, &config, player.sts, video, &mut renewed)
            .await?;
        let (format, ext) = pick_format(&response)?;
        let url = match self.finish_url(&player, &format).await {
            Ok(url) => url,
            // Un reproductor procesado viejo puede fallar: se procesa de nuevo.
            Err(e) if player.preprocessed => {
                tracing::warn!(error = %e, "el reproductor guardado falló; se procesa de nuevo");
                self.forget_player(&player).await;
                let player = self.player(client, &config.player_url).await?;
                self.finish_url(&player, &format).await?
            }
            Err(e) => return Err(e),
        };
        Ok((
            StreamInfo {
                url,
                ext: ext.into(),
                title: response["videoDetails"]["title"]
                    .as_str()
                    .map(str::to_owned),
                duration: format["approxDurationMs"]
                    .as_str()
                    .and_then(|s| s.parse::<u64>().ok())
                    .filter(|ms| *ms > 0)
                    .map(Duration::from_millis),
                user_agent: Some(TV_USER_AGENT.to_owned()),
                loudness_db: format["loudnessDb"]
                    .as_f64()
                    .or_else(|| response["playerConfig"]["audioConfig"]["loudnessDb"].as_f64())
                    .filter(|db| db.is_finite())
                    .map(|db| db as f32),
            },
            renewed,
        ))
    }

    /// Versión del cliente de TV, reproductor y `visitorData`, de la página
    /// de TV de YouTube.
    async fn config(
        &self,
        client: &reqwest::Client,
        session: &Session,
        renewed: &mut bool,
    ) -> Result<TvConfig> {
        if let Some(c) = self.config.lock().ok().and_then(|c| c.clone()) {
            if c.at.elapsed() < CONFIG_TTL {
                return Ok(c);
            }
        }
        let response = client
            .get(format!("{ORIGIN}/tv"))
            .header("User-Agent", TV_USER_AGENT)
            .header("Cookie", session.header())
            .timeout(TIMEOUT)
            .send()
            .await?;
        *renewed |= session.absorb(response.headers());
        let page = response.error_for_status()?.text().await?;
        let config = parse_tv_page(&page)?;
        if let Ok(mut slot) = self.config.lock() {
            *slot = Some(config.clone());
        }
        Ok(config)
    }

    /// El reproductor de JavaScript: de memoria, del disco (ya procesado) o
    /// bajado de YouTube.
    async fn player(&self, client: &reqwest::Client, url: &str) -> Result<Player> {
        let mut slot = self.player.lock().await;
        if let Some(p) = slot.as_ref().filter(|p| p.url == url) {
            return Ok(p.clone());
        }
        let (code_path, sts_path) = self.cache_paths(url);
        if let (Ok(code), Ok(sts)) = (
            tokio::fs::read_to_string(&code_path).await,
            tokio::fs::read_to_string(&sts_path).await,
        ) {
            if let Ok(sts) = sts.trim().parse::<u64>() {
                let p = Player {
                    url: url.to_owned(),
                    sts,
                    code: Arc::new(code),
                    preprocessed: true,
                };
                *slot = Some(p.clone());
                return Ok(p);
            }
        }
        let code = client
            .get(url)
            .timeout(TIMEOUT)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        let sts = signature_timestamp(&code)
            .ok_or_else(|| Error::Parse("no se encontró el signatureTimestamp".into()))?;
        let p = Player {
            url: url.to_owned(),
            sts,
            code: Arc::new(code),
            preprocessed: false,
        };
        *slot = Some(p.clone());
        Ok(p)
    }

    async fn forget_player(&self, player: &Player) {
        let (code, sts) = self.cache_paths(&player.url);
        let _ = tokio::fs::remove_file(code).await;
        let _ = tokio::fs::remove_file(sts).await;
        let mut slot = self.player.lock().await;
        if slot.as_ref().is_some_and(|p| p.url == player.url) {
            *slot = None;
        }
    }

    fn cache_paths(&self, url: &str) -> (PathBuf, PathBuf) {
        let name: String = url
            .trim_start_matches(ORIGIN)
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        (
            self.cache_dir.join(format!("ejs{name}.js")),
            self.cache_dir.join(format!("ejs{name}.sts")),
        )
    }

    async fn request_player(
        &self,
        client: &reqwest::Client,
        session: &Session,
        config: &TvConfig,
        sts: u64,
        video: &str,
        renewed: &mut bool,
    ) -> Result<Value> {
        let mut context = json!({
            "clientName": "TVHTML5",
            "clientVersion": config.version,
            "userAgent": TV_USER_AGENT,
            "hl": "en",
            "gl": "US",
        });
        if let Some(v) = &config.visitor {
            context["visitorData"] = json!(v);
        }
        let body = json!({
            "context": {"client": context},
            "videoId": video,
            "contentCheckOk": true,
            "racyCheckOk": true,
            "playbackContext": {"contentPlaybackContext": {
                "signatureTimestamp": sts,
                "html5Preference": "HTML5_PREF_WANTS",
            }},
        });
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut req = client
            .post(format!("{ORIGIN}/youtubei/v1/player?prettyPrint=false"))
            .header("Content-Type", "application/json")
            .header("User-Agent", TV_USER_AGENT)
            .header("X-YouTube-Client-Name", TV_CLIENT_ID)
            .header("X-YouTube-Client-Version", &config.version)
            .header("Origin", ORIGIN)
            .header("X-Origin", ORIGIN)
            .header("X-Goog-AuthUser", "0")
            .header("X-Youtube-Bootstrap-Logged-In", "true")
            .header("Cookie", session.header())
            .timeout(TIMEOUT)
            .body(body.to_string());
        if let Some(auth) = session.authorization(now) {
            req = req.header("Authorization", auth);
        }
        if let Some(v) = &config.visitor {
            req = req.header("X-Goog-Visitor-Id", v);
        }
        let response = req.send().await?;
        *renewed |= session.absorb(response.headers());
        let status = response.status();
        if !status.is_success() {
            return Err(Error::Status(status.as_u16()));
        }
        let bytes = response.bytes().await?;
        let v: Value = serde_json::from_slice(&bytes).map_err(|e| Error::Parse(e.to_string()))?;
        check_playable(&v)?;
        Ok(v)
    }

    /// La URL final del formato: con la firma y el `n` resueltos.
    async fn finish_url(&self, player: &Player, format: &Value) -> Result<String> {
        let (url, sig) = match format["signatureCipher"].as_str() {
            Some(cipher) => {
                let q = query_pairs(cipher);
                let get = |k: &str| q.iter().find(|(a, _)| a == k).map(|(_, b)| b.clone());
                let url =
                    get("url").ok_or_else(|| Error::Parse("signatureCipher sin url".into()))?;
                let s = get("s").ok_or_else(|| Error::Parse("signatureCipher sin s".into()))?;
                (
                    url,
                    Some((s, get("sp").unwrap_or_else(|| "signature".into()))),
                )
            }
            None => (
                format["url"]
                    .as_str()
                    .ok_or_else(|| Error::Parse("formato sin URL".into()))?
                    .to_owned(),
                None,
            ),
        };
        let mut parsed = reqwest::Url::parse(&url).map_err(|e| Error::Parse(e.to_string()))?;
        let n = parsed
            .query_pairs()
            .find(|(k, _)| k == "n")
            .map(|(_, v)| v.into_owned());
        let mut requests = Vec::new();
        if let Some(n) = &n {
            requests.push(json!({"type": "n", "challenges": [n]}));
        }
        if let Some((s, _)) = &sig {
            requests.push(json!({"type": "sig", "challenges": [s]}));
        }
        if requests.is_empty() {
            return Ok(url);
        }
        let responses = self.solve(player, &requests).await?;
        let answer = |i: usize, challenge: &str| -> Result<String> {
            let r = responses
                .get(i)
                .ok_or_else(|| Error::Parse("el solver no contestó".into()))?;
            if r["type"] == "error" {
                return Err(Error::Parse(format!("solver: {}", r["error"])));
            }
            r["data"][challenge]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| Error::Parse("el solver no resolvió el desafío".into()))
        };
        let mut i = 0;
        let new_n = match &n {
            Some(n) => {
                i += 1;
                Some(answer(0, n)?)
            }
            None => None,
        };
        let new_sig = match &sig {
            Some((s, sp)) => Some((sp.clone(), answer(i, s)?)),
            None => None,
        };
        let pairs: Vec<(String, String)> = parsed.query_pairs().into_owned().collect();
        {
            let mut q = parsed.query_pairs_mut();
            q.clear();
            for (k, v) in &pairs {
                match (k.as_str(), &new_n) {
                    ("n", Some(n)) => q.append_pair("n", n),
                    _ => q.append_pair(k, v),
                };
            }
            if let Some((sp, sig)) = &new_sig {
                q.append_pair(sp, sig);
            }
        }
        Ok(parsed.into())
    }

    /// Corre el solver de yt-dlp con el motor del sistema.
    async fn solve(&self, player: &Player, requests: &[Value]) -> Result<Vec<Value>> {
        let script = solver_script(&player.code, player.preprocessed, requests);
        let engine = Arc::clone(&self.engine);
        let started = Instant::now();
        let out = tokio::task::spawn_blocking(move || engine.evaluate(&script))
            .await
            .map_err(|e| Error::Parse(e.to_string()))?
            .map_err(|e| Error::Parse(format!("JavaScript: {e}")))?;
        let v: Value = serde_json::from_str(&out).map_err(|e| Error::Parse(e.to_string()))?;
        if v["type"] == "error" {
            return Err(Error::Parse(format!("solver: {}", v["error"])));
        }
        tracing::info!(
            ms = started.elapsed().as_millis() as u64,
            procesado = player.preprocessed,
            "desafíos de YouTube resueltos"
        );
        if let Some(pre) = v["preprocessed_player"].as_str() {
            self.save_preprocessed(player, pre).await;
        }
        Ok(v["responses"].as_array().cloned().unwrap_or_default())
    }

    async fn save_preprocessed(&self, player: &Player, code: &str) {
        let (code_path, sts_path) = self.cache_paths(&player.url);
        let _ = tokio::fs::create_dir_all(&self.cache_dir).await;
        // Solo se guarda un reproductor: se borran los viejos.
        if let Ok(mut dir) = tokio::fs::read_dir(&self.cache_dir).await {
            while let Ok(Some(entry)) = dir.next_entry().await {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with("ejs") && entry.path() != code_path && entry.path() != sts_path
                {
                    let _ = tokio::fs::remove_file(entry.path()).await;
                }
            }
        }
        if tokio::fs::write(&code_path, code).await.is_ok() {
            let _ = tokio::fs::write(&sts_path, player.sts.to_string()).await;
        }
        let mut slot = self.player.lock().await;
        if slot.as_ref().is_some_and(|p| p.url == player.url) {
            *slot = Some(Player {
                code: Arc::new(code.to_owned()),
                preprocessed: true,
                ..player.clone()
            });
        }
    }
}

/// El script para el motor: el mismo que arma yt-dlp, pero devuelve el
/// resultado como valor de la última expresión en vez de imprimirlo.
fn solver_script(player: &str, preprocessed: bool, requests: &[Value]) -> String {
    let data = if preprocessed {
        json!({"type": "preprocessed", "preprocessed_player": player, "requests": requests})
    } else {
        json!({"type": "player", "player": player, "requests": requests, "output_preprocessed": true})
    };
    format!(
        "{SOLVER_LIB}\n\
         function require(name) {{ const r = (lib?.lib ?? lib)[name]; if (!r) {{ throw `Missing library: ${{name}}`; }} return r; }}\n\
         if (typeof structuredClone !== \"function\") {{ globalThis.structuredClone = function (x) {{ return JSON.parse(JSON.stringify(x)); }}; }}\n\
         {SOLVER_CORE}\n\
         JSON.stringify(jsc.default({data}));\n"
    )
}

fn check_playable(v: &Value) -> Result<()> {
    let status = &v["playabilityStatus"];
    let code = status["status"].as_str().unwrap_or("");
    if code == "OK" {
        return Ok(());
    }
    let reason = status["reason"].as_str().unwrap_or(code).to_owned();
    if crate::login::is_age_gate(&reason) || crate::login::is_age_gate(code) {
        return Err(Error::AgeRestricted(reason));
    }
    if code == "LOGIN_REQUIRED" {
        return Err(Error::LoginExpired(reason));
    }
    Err(Error::Parse(format!("YouTube no da el audio: {reason}")))
}

/// El mejor audio m4a, y su extensión. Si los formatos de solo audio no
/// traen URL (YouTube los da solo por SABR, que Surco no habla), queda el
/// mp4 con video que sí la trae (itag 18: 360p con audio AAC). Pesa un poco
/// más, pero AVPlayer y ExoPlayer lo reproducen igual.
fn pick_format(v: &Value) -> Result<(Value, &'static str)> {
    let has_url = |f: &&Value| f["url"].is_string() || f["signatureCipher"].is_string();
    let data = &v["streamingData"];
    let audio = data["adaptiveFormats"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| {
            f["mimeType"]
                .as_str()
                .is_some_and(|m| m.starts_with("audio/mp4"))
        })
        .filter(has_url)
        .max_by_key(|f| f["bitrate"].as_u64().unwrap_or(0));
    if let Some(f) = audio {
        return Ok((f.clone(), "m4a"));
    }
    data["formats"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| {
            f["mimeType"]
                .as_str()
                .is_some_and(|m| m.starts_with("video/mp4") && m.contains("mp4a"))
        })
        .filter(has_url)
        // El más liviano: del video solo se usa el audio.
        .min_by_key(|f| f["bitrate"].as_u64().unwrap_or(u64::MAX))
        .map(|f| (f.clone(), "mp4"))
        .ok_or_else(|| Error::Parse("YouTube no dio un audio m4a".into()))
}

fn query_pairs(q: &str) -> Vec<(String, String)> {
    reqwest::Url::parse(&format!("http://x/?{q}"))
        .map(|u| u.query_pairs().into_owned().collect())
        .unwrap_or_default()
}

/// Un texto entre comillas que sigue a `key` (`"key":"valor"`).
fn json_string_after(page: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\":\"");
    let start = page.find(&needle)? + needle.len();
    let end = page[start..].find('"')? + start;
    let raw = &page[start..end];
    // Las barras pueden venir escapadas (`\/s\/player\/…`).
    Some(raw.replace("\\/", "/").replace("\\u0026", "&"))
}

fn parse_tv_page(page: &str) -> Result<TvConfig> {
    let version = json_string_after(page, "INNERTUBE_CONTEXT_CLIENT_VERSION")
        .or_else(|| json_string_after(page, "clientVersion"))
        .ok_or_else(|| Error::Parse("la página de TV no trae la versión".into()))?;
    let js = json_string_after(page, "jsUrl")
        .or_else(|| json_string_after(page, "PLAYER_JS_URL"))
        .ok_or_else(|| Error::Parse("la página de TV no trae el reproductor".into()))?;
    let player_url = tcl_player_url(&js).unwrap_or_else(|| {
        if js.starts_with("http") {
            js
        } else {
            format!("{ORIGIN}{js}")
        }
    });
    Ok(TvConfig {
        version,
        player_url,
        visitor: json_string_after(page, "VISITOR_DATA")
            .or_else(|| json_string_after(page, "visitorData")),
        at: Instant::now(),
    })
}

/// El cliente de TV necesita el `signatureTimestamp` de 8 cifras de la
/// variante "tcl" del reproductor: con el de la página de TV
/// (`tv-player-ias`, de 5 cifras) YouTube contesta "The page needs to be
/// reloaded". Lo mismo hace yt-dlp (`FORCE_STS_V8`).
fn tcl_player_url(js: &str) -> Option<String> {
    let rest = &js[js.find("/s/player/")? + "/s/player/".len()..];
    let id = rest.split('/').next().filter(|id| {
        !id.is_empty()
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    })?;
    Some(format!(
        "{ORIGIN}/s/player/{id}/player_ias_tcl.vflset/en_US/base.js"
    ))
}

/// `signatureTimestamp` del reproductor (`signatureTimestamp:20788` o
/// `sts:20788`).
fn signature_timestamp(code: &str) -> Option<u64> {
    for key in ["signatureTimestamp", "sts"] {
        let mut from = 0;
        while let Some(i) = code[from..].find(key) {
            let at = from + i + key.len();
            from = at;
            // Que no sea parte de otro nombre (`xsts`).
            let before = code[..at - key.len()].chars().next_back();
            if before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$') {
                continue;
            }
            let rest = code[at..].trim_start();
            let Some(rest) = rest.strip_prefix(':') else {
                continue;
            };
            let digits: String = rest
                .trim_start()
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            if (5..=8).contains(&digits.len()) {
                return digits.parse().ok();
            }
        }
    }
    None
}

/// Carpeta para el reproductor procesado dentro de `dir`.
pub fn cache_dir_in(dir: &Path) -> PathBuf {
    dir.join("youtube-js")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const COOKIES: &str = "LOGIN_INFO=AFmm; SAPISID=abc/def; __Secure-3PAPISID=abc/def; SID=x";

    #[test]
    fn reads_the_session() {
        let s = Session::from_header(COOKIES).unwrap();
        assert!(s.is_logged_in());
        assert_eq!(s.header(), COOKIES);
        assert!(Session::from_header("SID=x; HSID=y").is_none());
        assert_eq!(format!("{s:?}"), "Session(..)");
    }

    #[test]
    fn builds_the_authorization_like_youtube() {
        let s = Session::from_header(COOKIES).unwrap();
        let auth = s.authorization(1_700_000_000).unwrap();
        // sha1("1700000000 abc/def https://www.youtube.com")
        let expected = {
            let h = Sha1::digest(b"1700000000 abc/def https://www.youtube.com");
            h.iter().map(|b| format!("{b:02x}")).collect::<String>()
        };
        assert_eq!(
            auth,
            format!("SAPISIDHASH 1700000000_{expected} SAPISID3PHASH 1700000000_{expected}")
        );
    }

    #[test]
    fn takes_renewed_cookies() {
        let s = Session::from_header(COOKIES).unwrap();
        let mut h = reqwest::header::HeaderMap::new();
        h.append("set-cookie", "SID=nuevo; Path=/; Secure".parse().unwrap());
        h.append("set-cookie", "OTRA=1; Path=/".parse().unwrap());
        h.append("set-cookie", "LOGIN_INFO=; Max-Age=0".parse().unwrap());
        assert!(s.absorb(&h));
        assert!(s.header().contains("SID=nuevo"));
        assert!(!s.header().contains("OTRA"));
        assert!(s.is_logged_in());
        assert!(!s.absorb(&h));
    }

    #[test]
    fn falls_back_to_the_mp4_with_video() {
        let audio = json!({"streamingData": {
            "adaptiveFormats": [
                {"itag": 140, "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "bitrate": 130000, "url": "a"},
                {"itag": 251, "mimeType": "audio/webm; codecs=\"opus\"", "bitrate": 150000, "url": "b"},
            ],
            "formats": [{"itag": 18, "mimeType": "video/mp4; codecs=\"avc1.42001E, mp4a.40.2\"", "url": "c"}],
        }});
        let (f, ext) = pick_format(&audio).unwrap();
        assert_eq!((f["itag"].as_u64(), ext), (Some(140), "m4a"));
        // Solo por SABR: los de solo audio no traen URL.
        let sabr = json!({"streamingData": {
            "adaptiveFormats": [{"itag": 140, "mimeType": "audio/mp4; codecs=\"mp4a.40.2\""}],
            "formats": [{"itag": 18, "mimeType": "video/mp4; codecs=\"avc1.42001E, mp4a.40.2\"", "signatureCipher": "s=x&url=y"}],
        }});
        let (f, ext) = pick_format(&sabr).unwrap();
        assert_eq!((f["itag"].as_u64(), ext), (Some(18), "mp4"));
        assert!(pick_format(&json!({"streamingData": {}})).is_err());
    }

    #[test]
    fn reads_the_tv_page() {
        let page = r#"x"INNERTUBE_CONTEXT_CLIENT_VERSION":"7.20261202.16.00",y"jsUrl":"\/s\/player\/05692067\/tv-player-ias.vflset\/tv-player-ias.js","VISITOR_DATA":"Cgt"#;
        let c = parse_tv_page(&format!("{page}abc\"")).unwrap();
        assert_eq!(c.version, "7.20261202.16.00");
        assert_eq!(
            c.player_url,
            "https://www.youtube.com/s/player/05692067/player_ias_tcl.vflset/en_US/base.js"
        );
        assert_eq!(c.visitor.as_deref(), Some("Cgtabc"));
    }

    #[test]
    fn finds_the_signature_timestamp() {
        assert_eq!(
            signature_timestamp("a,signatureTimestamp:20788,b"),
            Some(20788)
        );
        assert_eq!(signature_timestamp("var x={sts : 20420};"), Some(20420));
        assert_eq!(signature_timestamp("xsts:12345678901"), None);
        assert_eq!(signature_timestamp("nada"), None);
    }

    #[test]
    fn age_gate_and_expired_login() {
        let age = json!({"playabilityStatus": {"status": "LOGIN_REQUIRED", "reason": "Sign in to confirm your age"}});
        assert!(matches!(check_playable(&age), Err(Error::AgeRestricted(_))));
        let out =
            json!({"playabilityStatus": {"status": "LOGIN_REQUIRED", "reason": "Please sign in"}});
        assert!(matches!(check_playable(&out), Err(Error::LoginExpired(_))));
    }

    #[test]
    fn reads_signature_cipher() {
        let q = query_pairs("s=AB%3DC&sp=sig&url=https%3A%2F%2Fr1.googlevideo.com%2Fvideoplayback%3Fn%3Dxyz%26itag%3D140");
        assert_eq!(q[0], ("s".into(), "AB=C".into()));
        assert_eq!(q[1], ("sp".into(), "sig".into()));
        assert!(q[2].1.contains("n=xyz"));
    }

    /// Un motor que corre el script con node (solo para la prueba).
    struct Node;
    impl JsEngine for Node {
        fn evaluate(&self, script: &str) -> std::result::Result<String, String> {
            let dir = std::env::temp_dir().join(format!("surco-ejs-{}", std::process::id()));
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let path = dir.join("s.js");
            // node no imprime la última expresión de un archivo: se envuelve.
            let body = script.trim_end().trim_end_matches(';');
            let (head, last) = body.rsplit_once('\n').unwrap();
            std::fs::write(&path, format!("{head}\nconsole.log({last});"))
                .map_err(|e| e.to_string())?;
            let out = std::process::Command::new("node")
                .arg(&path)
                .output()
                .map_err(|e| e.to_string())?;
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        }
    }

    /// Contra YouTube de verdad (reproductor real) y node:
    /// `cargo test -p surco-provider logged -- --ignored`.
    #[tokio::test]
    #[ignore = "usa la red y node"]
    async fn real_solver_with_node() {
        let client = reqwest::Client::new();
        let page = client
            .get(format!("{ORIGIN}/tv"))
            .header("User-Agent", TV_USER_AGENT)
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        let config = parse_tv_page(&page).unwrap();
        let dir = std::env::temp_dir().join(format!("surco-ejs-cache-{}", std::process::id()));
        let lp = LoggedPlayer::new(Arc::new(Node), dir.clone());
        let player = lp.player(&client, &config.player_url).await.unwrap();
        // 8 cifras: la variante "tcl" (ver `tcl_player_url`).
        assert!(player.sts > 10_000_000, "{}", player.sts);
        let format = json!({"signatureCipher": "s=AOq0QJ8wRgIhAKr9d4OUXz3dbP4bqK8yWvF1eX9yQxw2b7Hj3yZ7Hk5QAiEAx9x0O6mJ3zQ3dE7ePbTmN0xBXcNfQ4Ld2B6sOeKkGgMs%3D&sp=sig&url=https%3A%2F%2Fr1.googlevideo.com%2Fvideoplayback%3Fitag%3D140%26n%3DOxD7cEfYn0g9rEf2Z"});
        let url = lp.finish_url(&player, &format).await.unwrap();
        assert!(
            url.contains("sig=") && !url.contains("n=OxD7cEfYn0g9rEf2Z"),
            "{url}"
        );
        // La segunda vez sale del reproductor ya procesado (del disco).
        let lp2 = LoggedPlayer::new(Arc::new(Node), dir.clone());
        let player2 = lp2.player(&client, &config.player_url).await.unwrap();
        assert!(player2.preprocessed);
        assert_eq!(lp2.finish_url(&player2, &format).await.unwrap(), url);
        let _ = std::fs::remove_dir_all(dir);
    }
}
