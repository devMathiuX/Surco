//! Consultas directas a la API interna de YouTube (InnerTube), sin pasar por
//! yt-dlp: buscar tarda ~0,6 s en vez de ~1,5 s, porque no hay que arrancar
//! un proceso de Python. Si YouTube cambia algo y falla, quien llama vuelve a
//! yt-dlp; tras varios fallos seguidos se deja de usar en la sesión.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde_json::{json, Value};

use crate::{Error, Listing, Result, SearchResult, StreamInfo};

const API: &str = "https://www.youtube.com/youtubei/v1";
const WEB_VERSION: &str = "2.20251120.01.00";
const TIMEOUT: Duration = Duration::from_secs(8);

/// Filtros de búsqueda (`params`): solo videos, solo canales, solo playlists.
const ONLY_VIDEOS: &str = "EgIQAQ%3D%3D";
const ONLY_CHANNELS: &str = "EgIQAg%3D%3D";
const ONLY_PLAYLISTS: &str = "EgIQAw%3D%3D";

/// Cliente de YouTube para pedir el audio: el de Apple Vision Pro, el mismo
/// que yt-dlp usa cuando no hay runtime de JavaScript. No necesita resolver
/// el desafío de JavaScript ni PO token. (El de Android VR, que usaba la
/// 0.6.3, recibe 403 en todos los formatos desde agosto de 2026.)
const VR_NAME: &str = "VISIONOS";
const VR_ID: &str = "101";
const VR_VERSION: &str = "1.02";
pub(crate) const VR_USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) \
     AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";

/// Fallos seguidos tras los cuales se deja de usar en la sesión.
const MAX_FAILURES: u32 = 3;

static SEARCH_FAILURES: AtomicU32 = AtomicU32::new(0);
/// `visitorData` de la última respuesta: YouTube trata mejor a un visitante
/// conocido que a uno nuevo en cada consulta.
static VISITOR: Mutex<Option<String>> = Mutex::new(None);

fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(TIMEOUT)
            .build()
            .unwrap_or_default()
    })
}

/// La búsqueda directa sigue habilitada en esta sesión.
pub(crate) fn search_enabled() -> bool {
    SEARCH_FAILURES.load(Ordering::Relaxed) < MAX_FAILURES
}

fn search_outcome<T>(r: Result<T>) -> Result<T> {
    match &r {
        Ok(_) => SEARCH_FAILURES.store(0, Ordering::Relaxed),
        Err(e) => {
            let n = SEARCH_FAILURES.fetch_add(1, Ordering::Relaxed) + 1;
            tracing::warn!(error = %e, "falló la búsqueda directa en YouTube; se usa yt-dlp");
            if n == MAX_FAILURES {
                tracing::warn!("la búsqueda directa falló varias veces; se deja de usar");
            }
        }
    }
    r
}

async fn post(
    client: &reqwest::Client,
    endpoint: &str,
    body: Value,
    extra: &[(&str, &str)],
) -> Result<Value> {
    let mut req = client
        .post(format!("{API}/{endpoint}?prettyPrint=false"))
        .header("Content-Type", "application/json")
        .timeout(TIMEOUT);
    for (k, v) in extra {
        req = req.header(*k, *v);
    }
    let visitor = VISITOR.lock().ok().and_then(|v| v.clone());
    if let Some(v) = &visitor {
        req = req.header("X-Goog-Visitor-Id", v);
    }
    let resp = req.body(body.to_string()).send().await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(Error::Status(status.as_u16()));
    }
    let bytes = resp.bytes().await?;
    let v: Value = serde_json::from_slice(&bytes).map_err(|e| Error::Parse(e.to_string()))?;
    if let Some(new) = v["responseContext"]["visitorData"].as_str() {
        if visitor.as_deref() != Some(new) {
            if let Ok(mut slot) = VISITOR.lock() {
                *slot = Some(new.to_owned());
            }
        }
    }
    Ok(v)
}

async fn search_raw(query: &str, params: &str) -> Result<Value> {
    // `params` va sin escapar en el cuerpo JSON.
    let params = params.replace("%3D", "=");
    let body = json!({
        "context": {"client": {"clientName": "WEB", "clientVersion": WEB_VERSION, "hl": "en", "gl": "US"}},
        "query": query,
        "params": params,
    });
    post(client(), "search", body, &[]).await
}

/// Videos que coinciden con `query` (como `ytsearch` de yt-dlp).
pub async fn search(query: &str, n: usize) -> Result<Vec<SearchResult>> {
    let r = search_raw(query, ONLY_VIDEOS).await.and_then(|v| {
        let videos: Vec<_> = items(&v).filter_map(video).take(n).collect();
        if videos.is_empty() && age_gated(&v) {
            // YouTube esconde toda la búsqueda detrás de "confirmá tu edad"
            // por alguna palabra (pasa con "Arcángel - Po' encima"). No es
            // una falla: con otras palabras sí trae resultados.
            Ok(Vec::new())
        } else if videos.is_empty() {
            Err(Error::Parse("la búsqueda directa no trajo videos".into()))
        } else {
            Ok(videos)
        }
    });
    search_outcome(r)
}

/// Canales que coinciden con `query`.
pub async fn search_channels(query: &str, n: usize) -> Result<Vec<Listing>> {
    let r = search_raw(query, ONLY_CHANNELS)
        .await
        .map(|v| items(&v).filter_map(channel).take(n).collect());
    search_outcome(r)
}

/// Playlists que coinciden con `query`.
pub async fn search_playlists(query: &str, n: usize) -> Result<Vec<Listing>> {
    let r = search_raw(query, ONLY_PLAYLISTS)
        .await
        .map(|v| items(&v).filter_map(playlist).take(n).collect());
    search_outcome(r)
}

/// Videos parecidos a `video`: el "Mix" de YouTube (`list=RD<id>`), con el
/// video semilla primero. Es lo que arma la radio.
pub async fn mix(video: &str, n: usize) -> Result<Vec<SearchResult>> {
    let body = json!({
        "context": {"client": {"clientName": "WEB", "clientVersion": WEB_VERSION, "hl": "en", "gl": "US"}},
        "videoId": video,
        "playlistId": format!("RD{video}"),
    });
    let v = post(client(), "next", body, &[]).await?;
    let list: Vec<_> = mix_items(&v).take(n).collect();
    if list.is_empty() {
        return Err(Error::Parse("el Mix no trajo videos".into()));
    }
    Ok(list)
}

fn mix_items(v: &Value) -> impl Iterator<Item = SearchResult> + '_ {
    v["contents"]["twoColumnWatchNextResults"]["playlist"]["playlist"]["contents"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| {
            let r = i.get("playlistPanelVideoRenderer")?;
            let id = r["videoId"]
                .as_str()
                .filter(|id| id.len() == 11)?
                .to_owned();
            Some(SearchResult {
                id,
                title: text(&r["title"])?,
                channel: text(&r["longBylineText"]).or_else(|| text(&r["shortBylineText"])),
                duration: text(&r["lengthText"]).and_then(|t| parse_length(&t)),
                views: None,
            })
        })
}

/// Una playlist de YouTube o YouTube Music por su ID (`list=`): nombre y
/// videos, hasta `max`. Pide las páginas siguientes (de a ~100) hasta
/// completar. Los videos privados o borrados no vienen.
pub async fn playlist_videos(list_id: &str, max: usize) -> Result<(String, Vec<SearchResult>)> {
    let body = json!({
        "context": {"client": {"clientName": "WEB", "clientVersion": WEB_VERSION, "hl": "en", "gl": "US"}},
        "browseId": format!("VL{list_id}"),
    });
    let first = post(client(), "browse", body, &[]).await?;
    let title = text(&first["metadata"]["playlistMetadataRenderer"]["title"])
        .or_else(|| {
            first["metadata"]["playlistMetadataRenderer"]["title"]
                .as_str()
                .map(str::to_owned)
        })
        .or_else(|| {
            first["header"]["pageHeaderRenderer"]["pageTitle"]
                .as_str()
                .map(str::to_owned)
        })
        .ok_or_else(|| Error::Parse("no se encontró la playlist (¿es privada?)".into()))?;
    let mut videos = Vec::new();
    let mut page = first;
    for _ in 0..MAX_PAGES {
        let mut next = None;
        let before = videos.len();
        collect_playlist(&page, &mut videos, &mut next);
        // La última "página" son playlists relacionadas: sin videos, se termina.
        if videos.len() >= max || videos.len() == before {
            break;
        }
        let Some(token) = next else { break };
        let body = json!({
            "context": {"client": {"clientName": "WEB", "clientVersion": WEB_VERSION, "hl": "en", "gl": "US"}},
            "continuation": token,
        });
        page = post(client(), "browse", body, &[]).await?;
    }
    videos.truncate(max);
    let mut seen = std::collections::HashSet::new();
    videos.retain(|v: &SearchResult| seen.insert(v.id.clone()));
    Ok((title, videos))
}

/// Páginas de una playlist como máximo (~100 videos cada una).
const MAX_PAGES: usize = 60;

/// Junta los videos de una página de playlist (el diseño nuevo,
/// `lockupViewModel`, o el viejo, `playlistVideoRenderer`) y el token de la
/// página siguiente.
fn collect_playlist(v: &Value, out: &mut Vec<SearchResult>, next: &mut Option<String>) {
    match v {
        Value::Object(map) => {
            if let Some(l) = map.get("lockupViewModel") {
                if let Some(r) = lockup_video(l) {
                    out.push(r);
                }
                return;
            }
            if let Some(r) = map.get("playlistVideoRenderer") {
                if let Some(id) = r["videoId"].as_str().filter(|id| id.len() == 11) {
                    if let Some(title) = text(&r["title"]) {
                        out.push(SearchResult {
                            id: id.to_owned(),
                            title,
                            channel: text(&r["shortBylineText"]),
                            duration: r["lengthSeconds"]
                                .as_str()
                                .and_then(|s| s.parse().ok())
                                .map(Duration::from_secs),
                            views: None,
                        });
                    }
                }
                return;
            }
            // El primero que aparece es el de la lista de videos.
            if let Some(token) = map
                .get("continuationCommand")
                .and_then(|c| c["token"].as_str())
                .filter(|_| next.is_none())
            {
                *next = Some(token.to_owned());
            }
            for child in map.values() {
                collect_playlist(child, out, next);
            }
        }
        Value::Array(list) => {
            for child in list {
                collect_playlist(child, out, next);
            }
        }
        _ => {}
    }
}

fn lockup_video(l: &Value) -> Option<SearchResult> {
    if l["contentType"].as_str() != Some("LOCKUP_CONTENT_TYPE_VIDEO") {
        return None;
    }
    let id = l["contentId"]
        .as_str()
        .filter(|id| id.len() == 11)?
        .to_owned();
    let meta = &l["metadata"]["lockupMetadataViewModel"];
    let title = meta["title"]["content"].as_str()?.trim().to_owned();
    let channel = meta["metadata"]["contentMetadataViewModel"]["metadataRows"][0]["metadataParts"]
        [0]["text"]["content"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let duration = l["contentImage"]["thumbnailViewModel"]["overlays"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|o| o["thumbnailBottomOverlayViewModel"]["badges"].as_array())
        .flatten()
        .filter_map(|b| b["thumbnailBadgeViewModel"]["text"].as_str())
        .find_map(parse_length);
    Some(SearchResult {
        id,
        title,
        channel,
        duration,
        views: None,
    })
}

/// Los resultados de una respuesta de búsqueda, sin estantes de "otros
/// también miraron" ni shorts.
fn items(v: &Value) -> impl Iterator<Item = &Value> {
    v["contents"]["twoColumnSearchResultsRenderer"]["primaryContents"]["sectionListRenderer"]
        ["contents"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s["itemSectionRenderer"]["contents"].as_array())
        .flatten()
}

/// La búsqueda vino vacía con el aviso de "confirmá tu edad".
fn age_gated(v: &Value) -> bool {
    items(v).any(|i| i.get("backgroundPromoRenderer").is_some())
}

/// Título y canal de un video (para cuando se pega un link). Usa `next`,
/// que contesta aunque `player` pida confirmar que no sos un bot.
pub async fn video_info(id: &str) -> Result<SearchResult> {
    let body = json!({
        "context": {"client": {"clientName": "WEB", "clientVersion": WEB_VERSION, "hl": "en", "gl": "US"}},
        "videoId": id,
    });
    let v = post(client(), "next", body, &[]).await?;
    parse_video_info(id, &v)
        .ok_or_else(|| Error::Parse("YouTube no devolvió los datos del video".into()))
}

fn parse_video_info(id: &str, v: &Value) -> Option<SearchResult> {
    let parts =
        v["contents"]["twoColumnWatchNextResults"]["results"]["results"]["contents"].as_array()?;
    let primary = parts
        .iter()
        .find_map(|p| p.get("videoPrimaryInfoRenderer"))?;
    let channel = parts
        .iter()
        .find_map(|p| p.get("videoSecondaryInfoRenderer"))
        .and_then(|s| text(&s["owner"]["videoOwnerRenderer"]["title"]));
    Some(SearchResult {
        id: id.to_owned(),
        title: text(&primary["title"])?,
        channel,
        duration: None,
        views: None,
    })
}

/// Texto de un campo `{simpleText}` o `{runs: [{text}]}`.
fn text(v: &Value) -> Option<String> {
    let s = match v["simpleText"].as_str() {
        Some(s) => s.to_owned(),
        None => v["runs"]
            .as_array()?
            .iter()
            .filter_map(|r| r["text"].as_str())
            .collect(),
    };
    let s = s.trim().to_owned();
    (!s.is_empty()).then_some(s)
}

fn video(item: &Value) -> Option<SearchResult> {
    let v = item.get("videoRenderer")?;
    let id = v["videoId"]
        .as_str()
        .filter(|id| id.len() == 11)?
        .to_owned();
    Some(SearchResult {
        id,
        title: text(&v["title"])?,
        channel: text(&v["ownerText"]).or_else(|| text(&v["longBylineText"])),
        duration: text(&v["lengthText"]).and_then(|t| parse_length(&t)),
        views: text(&v["viewCountText"]).and_then(|t| parse_count(&t)),
    })
}

fn channel(item: &Value) -> Option<Listing> {
    let c = item.get("channelRenderer")?;
    let id = c["channelId"].as_str()?.to_owned();
    // Con el diseño actual, `videoCountText` trae los suscriptores y
    // `subscriberCountText` el @usuario; se prueba con los dos.
    let followers = [&c["videoCountText"], &c["subscriberCountText"]]
        .into_iter()
        .filter_map(text)
        .find(|t| t.contains("subscriber"))
        .and_then(|t| parse_count(&t));
    Some(Listing {
        url: format!("https://www.youtube.com/channel/{id}"),
        title: text(&c["title"])?,
        id,
        channel: None,
        followers,
    })
}

fn playlist(item: &Value) -> Option<Listing> {
    if let Some(p) = item.get("playlistRenderer") {
        let id = p["playlistId"].as_str()?.to_owned();
        return Some(Listing {
            url: format!("https://www.youtube.com/playlist?list={id}"),
            title: text(&p["title"])?,
            channel: text(&p["shortBylineText"]).or_else(|| text(&p["longBylineText"])),
            id,
            followers: None,
        });
    }
    let l = item.get("lockupViewModel")?;
    if l["contentType"].as_str() != Some("LOCKUP_CONTENT_TYPE_PLAYLIST") {
        return None;
    }
    let id = l["contentId"].as_str()?;
    // Los "Mix" son personalizados y no se pueden importar como playlist.
    if id.starts_with("RD") {
        return None;
    }
    let meta = &l["metadata"]["lockupMetadataViewModel"];
    let title = meta["title"]["content"].as_str()?.trim().to_owned();
    let owner = meta["metadata"]["contentMetadataViewModel"]["metadataRows"][0]["metadataParts"][0]
        ["text"]["content"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    Some(Listing {
        url: format!("https://www.youtube.com/playlist?list={id}"),
        id: id.to_owned(),
        title,
        channel: owner,
        followers: None,
    })
}

/// `"4:16"` o `"1:02:03"`.
fn parse_length(t: &str) -> Option<Duration> {
    let mut secs = 0u64;
    for part in t.trim().split(':') {
        secs = secs * 60 + part.trim().parse::<u64>().ok()?;
    }
    (secs > 0).then(|| Duration::from_secs(secs))
}

/// `"1,234,567 views"`, `"6.28M subscribers"`, `"152K subscribers"`.
fn parse_count(t: &str) -> Option<u64> {
    let t = t.trim();
    let end = t
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))
        .unwrap_or(t.len());
    let (num, rest) = t.split_at(end);
    let num = num.replace(',', "");
    if num.is_empty() {
        return None;
    }
    let mult = match rest.trim_start().chars().next() {
        Some('K') => 1e3,
        Some('M') => 1e6,
        Some('B') => 1e9,
        _ => 1.0,
    };
    let n: f64 = num.parse().ok()?;
    Some((n * mult).round() as u64)
}

/// Sugerencias de búsqueda de YouTube para lo que se lleva escrito.
pub async fn suggestions(query: &str, lang: &str) -> Result<Vec<String>> {
    let resp = client()
        .get("https://suggestqueries.google.com/complete/search")
        .query(&[
            ("client", "firefox"),
            ("ds", "yt"),
            ("hl", lang),
            ("q", query),
        ])
        .timeout(Duration::from_secs(3))
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(Error::Status(resp.status().as_u16()));
    }
    let bytes = resp.bytes().await?;
    parse_suggestions(&bytes)
}

fn parse_suggestions(bytes: &[u8]) -> Result<Vec<String>> {
    let v: Value = serde_json::from_slice(bytes).map_err(|e| Error::Parse(e.to_string()))?;
    Ok(v[1]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s.as_str().map(str::to_owned))
        .collect())
}

fn visitor_known() -> bool {
    VISITOR.lock().is_ok_and(|v| v.is_some())
}

/// Consigue un `visitorData` si todavía no hay. Sin él, YouTube suele
/// contestar el primer pedido del audio con "confirmá que no sos un bot"
/// (y el segundo, que ya lo lleva, anda). Conviene llamarla al arrancar:
/// además deja abierta la conexión con YouTube.
pub async fn warm_up(client: &reqwest::Client) -> Result<()> {
    if visitor_known() {
        return Ok(());
    }
    let body = json!({
        "context": {"client": {"clientName": "WEB", "clientVersion": WEB_VERSION, "hl": "en", "gl": "US"}},
    });
    post(client, "visitor_id", body, &[]).await.map(|_| ())
}

/// Cliente de YouTube con el que se pide la URL del audio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerClient {
    /// Apple Vision Pro (ver [`VR_NAME`]): el de siempre.
    VisionOs,
    /// La app YouTube Studio del iPhone: tampoco necesita JavaScript ni PO
    /// token (como en yt-dlp, `ios_producer`). Plan B cuando YouTube corta
    /// el audio del de Vision Pro.
    IosProducer,
}

const PRODUCER_NAME: &str = "IOS_PRODUCER";
const PRODUCER_ID: &str = "92";
const PRODUCER_VERSION: &str = "0.147.945";
const PRODUCER_USER_AGENT: &str =
    "com.google.ios.youtubeproducer/0.147.945 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)";

impl PlayerClient {
    fn context(self) -> Value {
        match self {
            Self::VisionOs => json!({
                "clientName": VR_NAME,
                "clientVersion": VR_VERSION,
                "deviceMake": "Apple",
                "deviceModel": "RealityDevice17,1",
                "userAgent": VR_USER_AGENT,
                "osName": "visionOS",
                "osVersion": "26.5.23O471",
                "hl": "en",
                "gl": "US",
            }),
            Self::IosProducer => json!({
                "clientName": PRODUCER_NAME,
                "clientVersion": PRODUCER_VERSION,
                "deviceMake": "Apple",
                "deviceModel": "iPhone16,2",
                "userAgent": PRODUCER_USER_AGENT,
                "osName": "iPhone",
                "osVersion": "18.3.2.22D82",
                "hl": "en",
                "gl": "US",
            }),
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::VisionOs => VR_ID,
            Self::IosProducer => PRODUCER_ID,
        }
    }

    fn version(self) -> &'static str {
        match self {
            Self::VisionOs => VR_VERSION,
            Self::IosProducer => PRODUCER_VERSION,
        }
    }

    fn user_agent(self) -> &'static str {
        match self {
            Self::VisionOs => VR_USER_AGENT,
            Self::IosProducer => PRODUCER_USER_AGENT,
        }
    }
}

/// URL del audio pedida directamente a YouTube con el cliente de Vision Pro. `client` tiene que salir por IPv4, igual que la descarga
/// (la URL queda atada a la IP que la pidió).
pub async fn player(client: &reqwest::Client, video: &str) -> Result<StreamInfo> {
    player_as(client, video, PlayerClient::VisionOs).await
}

/// Como [`player`], con otro cliente de YouTube. La descarga tiene que salir
/// por el mismo `client` HTTP (misma IP).
pub async fn player_as(
    client: &reqwest::Client,
    video: &str,
    as_client: PlayerClient,
) -> Result<StreamInfo> {
    if !visitor_known() {
        let _ = warm_up(client).await;
    }
    let had_visitor = visitor_known();
    match player_once(client, video, as_client).await {
        // La respuesta trajo un visitorData nuevo: con él suele andar.
        Err(Error::BotCheck(_)) if !had_visitor && visitor_known() => {
            player_once(client, video, as_client).await
        }
        other => other,
    }
}

async fn player_once(
    client: &reqwest::Client,
    video: &str,
    as_client: PlayerClient,
) -> Result<StreamInfo> {
    let body = json!({
        "context": {"client": as_client.context()},
        "videoId": video,
        "contentCheckOk": true,
        "racyCheckOk": true,
    });
    let v = post(
        client,
        "player",
        body,
        &[
            ("User-Agent", as_client.user_agent()),
            ("X-YouTube-Client-Name", as_client.id()),
            ("X-YouTube-Client-Version", as_client.version()),
        ],
    )
    .await?;
    let mut info = parse_player(&v)?;
    info.user_agent = Some(as_client.user_agent().to_owned());
    Ok(info)
}

fn parse_player(v: &Value) -> Result<StreamInfo> {
    let status = &v["playabilityStatus"];
    match status["status"].as_str() {
        Some("OK") => {}
        other => {
            let reason = text(&status["reason"])
                .or_else(|| status["reason"].as_str().map(str::to_owned))
                .unwrap_or_else(|| other.unwrap_or("sin estado").to_owned());
            if crate::login::is_age_gate(&reason) || other.is_some_and(crate::login::is_age_gate) {
                return Err(Error::AgeRestricted(reason));
            }
            if other == Some("LOGIN_REQUIRED") || reason.contains("bot") {
                return Err(Error::BotCheck(reason));
            }
            return Err(Error::Parse(format!("YouTube no da el audio: {reason}")));
        }
    }
    let best = v["streamingData"]["adaptiveFormats"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| {
            f["mimeType"]
                .as_str()
                .is_some_and(|m| m.starts_with("audio/mp4"))
        })
        .filter(|f| f["url"].is_string())
        .max_by_key(|f| f["bitrate"].as_u64().unwrap_or(0))
        .ok_or_else(|| Error::Parse("YouTube no dio un audio m4a con URL directa".into()))?;
    let details = &v["videoDetails"];
    // Volumen del audio respecto de la referencia de YouTube: el del formato
    // elegido o, si no viene, el del video.
    let audio = &v["playerConfig"]["audioConfig"];
    let loudness_db = best["loudnessDb"]
        .as_f64()
        .or_else(|| audio["loudnessDb"].as_f64())
        .or_else(|| {
            Some(
                audio["trackAbsoluteLoudnessLkfs"].as_f64()?
                    - audio["loudnessTargetLkfs"].as_f64()?,
            )
        })
        .filter(|db| db.is_finite())
        .map(|db| db as f32);
    Ok(StreamInfo {
        url: best["url"].as_str().unwrap_or_default().to_owned(),
        ext: "m4a".into(),
        title: details["title"].as_str().map(str::to_owned),
        // La duración exacta del audio (en ms) si viene; si no, la del video.
        duration: best["approxDurationMs"]
            .as_str()
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|ms| *ms > 0)
            .map(Duration::from_millis)
            .or_else(|| {
                details["lengthSeconds"]
                    .as_str()
                    .and_then(|s| s.parse::<u64>().ok())
                    .filter(|s| *s > 0)
                    .map(Duration::from_secs)
            }),
        user_agent: Some(VR_USER_AGENT.to_owned()),
        loudness_db,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn parses_counts_and_lengths() {
        assert_eq!(parse_count("1,234,567 views"), Some(1_234_567));
        assert_eq!(parse_count("6.28M subscribers"), Some(6_280_000));
        assert_eq!(parse_count("152K subscribers"), Some(152_000));
        assert_eq!(parse_count("No views"), None);
        assert_eq!(parse_length("4:16"), Some(Duration::from_secs(256)));
        assert_eq!(parse_length("1:02:03"), Some(Duration::from_secs(3723)));
        assert_eq!(parse_length("LIVE"), None);
    }

    #[test]
    fn parses_search_items() {
        let v = json!({"contents": {"twoColumnSearchResultsRenderer": {"primaryContents": {"sectionListRenderer": {"contents": [
            {"itemSectionRenderer": {"contents": [
                {"videoRenderer": {"videoId": "4qdBojzaKsk", "title": {"runs": [{"text": "Mar Azul"}]},
                    "ownerText": {"runs": [{"text": "Natanael Cano"}]}, "lengthText": {"simpleText": "4:16"},
                    "viewCountText": {"simpleText": "12,345 views"}}},
                {"shelfRenderer": {"content": {"videoRenderer": {"videoId": "xxxxxxxxxxx"}}}},
                {"channelRenderer": {"channelId": "UCW2", "title": {"simpleText": "Natanael Cano"},
                    "subscriberCountText": {"simpleText": "@natanaelcano777"},
                    "videoCountText": {"simpleText": "6.28M subscribers"}}},
                {"lockupViewModel": {"contentId": "PLD964", "contentType": "LOCKUP_CONTENT_TYPE_PLAYLIST",
                    "metadata": {"lockupMetadataViewModel": {"title": {"content": "Vol. 1"},
                        "metadata": {"contentMetadataViewModel": {"metadataRows": [{"metadataParts": [{"text": {"content": "Natanael Cano"}}]}]}}}}}},
                {"lockupViewModel": {"contentId": "RD4qdBojzaKsk", "contentType": "LOCKUP_CONTENT_TYPE_PLAYLIST",
                    "metadata": {"lockupMetadataViewModel": {"title": {"content": "Mix"}}}}}
            ]}}
        ]}}}}});
        let videos: Vec<_> = items(&v).filter_map(video).collect();
        assert_eq!(videos.len(), 1);
        assert_eq!(videos[0].id, "4qdBojzaKsk");
        assert_eq!(videos[0].channel.as_deref(), Some("Natanael Cano"));
        assert_eq!(videos[0].duration, Some(Duration::from_secs(256)));
        assert_eq!(videos[0].views, Some(12_345));
        let channels: Vec<_> = items(&v).filter_map(channel).collect();
        assert_eq!(channels[0].followers, Some(6_280_000));
        assert_eq!(channels[0].url, "https://www.youtube.com/channel/UCW2");
        let lists: Vec<_> = items(&v).filter_map(playlist).collect();
        assert_eq!(lists.len(), 1);
        assert_eq!(lists[0].title, "Vol. 1");
        assert_eq!(lists[0].channel.as_deref(), Some("Natanael Cano"));
    }

    #[test]
    fn parses_player_responses() {
        let ok = json!({"playabilityStatus": {"status": "OK"},
        "videoDetails": {"title": "t", "lengthSeconds": "200"},
        "streamingData": {"adaptiveFormats": [
            {"mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "bitrate": 130000, "url": "https://a/hi", "approxDurationMs": "200341", "loudnessDb": 4.5},
            {"mimeType": "audio/mp4; codecs=\"mp4a.40.5\"", "bitrate": 50000, "url": "https://a/lo"},
            {"mimeType": "audio/webm; codecs=\"opus\"", "bitrate": 160000, "url": "https://a/opus"},
            {"mimeType": "audio/mp4", "bitrate": 999999, "signatureCipher": "s=..."}
        ]}});
        let info = parse_player(&ok).unwrap();
        assert_eq!(info.url, "https://a/hi");
        assert_eq!(info.duration, Some(Duration::from_millis(200_341)));
        assert_eq!(info.user_agent.as_deref(), Some(VR_USER_AGENT));
        assert_eq!(info.loudness_db, Some(4.5));

        let bot = json!({"playabilityStatus": {"status": "LOGIN_REQUIRED", "reason": "Sign in to confirm you’re not a bot"}});
        assert!(matches!(parse_player(&bot), Err(Error::BotCheck(_))));
    }

    #[test]
    fn parses_mix_items() {
        let v = json!({"contents": {"twoColumnWatchNextResults": {"playlist": {"playlist": {"contents": [
            {"playlistPanelVideoRenderer": {"videoId": "dQw4w9WgXcQ", "title": {"simpleText": "Never Gonna"},
             "longBylineText": {"runs": [{"text": "Rick Astley"}]}, "lengthText": {"simpleText": "3:34"}}},
            {"automixPreviewVideoRenderer": {}},
            {"playlistPanelVideoRenderer": {"videoId": "djV11Xbc914", "title": {"simpleText": "Take On Me"}}}
        ]}}}}});
        let items: Vec<_> = mix_items(&v).collect();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].channel.as_deref(), Some("Rick Astley"));
        assert_eq!(items[0].duration, Some(Duration::from_secs(214)));
        assert_eq!(items[1].id, "djV11Xbc914");
    }

    #[test]
    fn parses_playlist_pages() {
        let v = json!({"contents": {"x": [
            {"lockupViewModel": {"contentId": "ekr2nIex040", "contentType": "LOCKUP_CONTENT_TYPE_VIDEO",
             "contentImage": {"thumbnailViewModel": {"overlays": [{"thumbnailBottomOverlayViewModel": {"badges": [
                 {"thumbnailBadgeViewModel": {"text": "2:54"}}]}}]}},
             "metadata": {"lockupMetadataViewModel": {"title": {"content": "ROSÉ & Bruno Mars - APT."},
                 "metadata": {"contentMetadataViewModel": {"metadataRows": [{"metadataParts": [
                     {"text": {"content": "ROSÉ and Bruno Mars"}}]}]}}}}}},
            {"lockupViewModel": {"contentId": "PLx", "contentType": "LOCKUP_CONTENT_TYPE_PLAYLIST"}},
            {"playlistVideoRenderer": {"videoId": "dQw4w9WgXcQ", "title": {"runs": [{"text": "Never"}]}, "lengthSeconds": "214"}},
            {"continuationItemViewModel": {"continuationCommand": {"innertubeCommand": {"continuationCommand": {"token": "abc"}}}}}
        ]}});
        let mut out = Vec::new();
        let mut next = None;
        collect_playlist(&v, &mut out, &mut next);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].channel.as_deref(), Some("ROSÉ and Bruno Mars"));
        assert_eq!(out[0].duration, Some(Duration::from_secs(174)));
        assert_eq!(out[1].duration, Some(Duration::from_secs(214)));
        assert_eq!(next.as_deref(), Some("abc"));
    }

    #[test]
    fn parses_suggestions() {
        let got = parse_suggestions(br#"["caf",["cafe tacvba","cafe con aroma"],[],{}]"#).unwrap();
        assert_eq!(got, ["cafe tacvba", "cafe con aroma"]);
    }

    #[tokio::test]
    #[ignore = "usa la red"]
    async fn real_parallel() {
        for q in ["cafe tacv", "soda stereo", "natanael"] {
            let (a, b, c) =
                tokio::join!(search(q, 15), search_channels(q, 6), search_playlists(q, 8));
            println!(
                "{q}: {:?} {:?} {:?}",
                a.map(|v| v.len()),
                b.map(|v| v.len()),
                c.map(|v| v.len())
            );
        }
    }

    #[tokio::test]
    #[ignore = "usa la red"]
    async fn real_playlist() {
        let (title, videos) = playlist_videos("PLGBuKfnErZlBUh0KAYO3MvJ0bGqVZkhuG", 1000)
            .await
            .unwrap();
        println!("{title}: {} videos; {:?}", videos.len(), videos.first());
        assert!(videos.len() > 100, "no pasó de la primera página");
    }

    /// Contra YouTube de verdad: `cargo test -p surco-provider innertube -- --ignored`.
    #[tokio::test]
    #[ignore = "usa la red"]
    async fn real_search() {
        let v = search("natanael cano mar azul", 10).await.unwrap();
        assert!(!v.is_empty());
        let c = search_channels("natanael cano", 5).await.unwrap();
        assert!(!c.is_empty());
        let p = search_playlists("natanael cano", 5).await.unwrap();
        assert!(!p.is_empty());
        assert!(!suggestions("natanael", "es").await.unwrap().is_empty());
    }
}
