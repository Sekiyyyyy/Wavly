use crate::accounts::{self, SpotifyCache};
use crate::storage::{
    load_library_from_disk, save_accounts_to_disk, save_library_to_disk, AccountsStore,
    PlayerStatePayload,
};
use crate::taskbar;
use axum::body::Body;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get, post};
use axum::Router;
use serde::Deserialize;
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use url::Url;

pub const CHROME_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/136.0.0.0 Safari/537.36";

const ALLOWED_EXACT_HOSTS: &[&str] = &[
    "music.youtube.com",
    "www.youtube.com",
    "youtube.com",
    "jnn-pa.googleapis.com",
    "translate.googleapis.com",
    "clients5.google.com",
    "open.spotify.com",
    "api-partner.spotify.com",
    "music.apple.com",
    "api.deezer.com",
    "www.deezer.com",
    "deezer.com",
    "soundcloud.com",
    "api.listenbrainz.org",
    "www.last.fm",
    "ws.audioscrobbler.com",
    "lrclib.net",
    "lh3.googleusercontent.com",
    "yt3.ggpht.com",
    "i.ytimg.com",
    "wavly.kyverse.my.id",
    "wavly-web.vercel.app",
];

const HOP_BY_HOP: &[&str] = &[
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailers",
    "transfer-encoding",
    "upgrade",
    "set-cookie",
    "content-encoding",
    "content-length",
];

#[derive(Debug, Clone, Deserialize)]
pub struct SpotifyPfPacket {
    #[serde(default)]
    pub op: String,
    #[serde(default)]
    pub data: serde_json::Value,
}

pub struct ServerState {
    pub app: AppHandle,
    pub http: reqwest::Client,
    pub accounts: Arc<RwLock<AccountsStore>>,
    pub spotify_cache: Arc<RwLock<SpotifyCache>>,
    pub internal_token: String,
    pub bound_port: AtomicU16,
    pub spotify_channels: Arc<RwLock<HashMap<String, mpsc::UnboundedSender<SpotifyPfPacket>>>>,
}

fn is_allowed_host(host: &str) -> bool {
    let lower = host.to_ascii_lowercase();
    if ALLOWED_EXACT_HOSTS.iter().any(|h| *h == lower) {
        return true;
    }
    lower == "googlevideo.com" || lower.ends_with(".googlevideo.com")
}

pub fn extract_sapisid(cookie_header: &str) -> Option<String> {
    let mut sapisid = None;
    let mut p3 = None;
    let mut p1 = None;
    for part in cookie_header.split(';') {
        let Some((k, v)) = part.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        if val.is_empty() {
            continue;
        }
        match key {
            "SAPISID" => sapisid = Some(val.to_string()),
            "__Secure-3PAPISID" => p3 = Some(val.to_string()),
            "__Secure-1PAPISID" => p1 = Some(val.to_string()),
            _ => {}
        }
    }
    sapisid.or(p3).or(p1)
}

pub fn build_sapisid_hash(sapisid: &str, origin: &str) -> String {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut hasher = Sha1::new();
    hasher.update(format!("{ts} {sapisid} {origin}").as_bytes());
    let digest = hex::encode(hasher.finalize());
    format!("SAPISIDHASH {ts}_{digest}")
}

fn mime_for_path(path: &str) -> &'static str {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "json" => "application/json; charset=utf-8",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "wasm" => "application/wasm",
        "webmanifest" => "application/manifest+json",
        _ => "application/octet-stream",
    }
}

async fn handle_health() -> impl IntoResponse {
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/json"),
            (header::CACHE_CONTROL, "no-store"),
            (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
        ],
        r#"{"ok":true,"mode":"direct-proxy"}"#,
    )
}

#[derive(Deserialize)]
struct ProxyQuery {
    url: Option<String>,
}

async fn handle_proxy(
    State(state): State<Arc<ServerState>>,
    method: Method,
    Query(query): Query<ProxyQuery>,
    req_headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    if method == Method::OPTIONS {
        return Response::builder()
            .status(StatusCode::NO_CONTENT)
            .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
            .header(header::ACCESS_CONTROL_ALLOW_METHODS, "GET, POST, HEAD, OPTIONS")
            .header(header::ACCESS_CONTROL_ALLOW_HEADERS, "*")
            .header(header::ACCESS_CONTROL_EXPOSE_HEADERS, "*")
            .body(Body::empty())
            .unwrap();
    }

    let Some(raw_target) = query.url else {
        return (
            StatusCode::BAD_REQUEST,
            [(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")],
            "Missing url parameter",
        )
            .into_response();
    };

    let Ok(target_url) = Url::parse(&raw_target) else {
        return (
            StatusCode::BAD_REQUEST,
            [(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")],
            "Invalid target URL",
        )
            .into_response();
    };

    let scheme = target_url.scheme();
    let host = target_url.host_str().unwrap_or("");
    if (scheme != "https" && scheme != "http") || !is_allowed_host(host) {
        return (
            StatusCode::FORBIDDEN,
            [(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")],
            format!("Host not allowed: {host}"),
        )
            .into_response();
    }

    let req_method = match reqwest::Method::from_bytes(method.as_str().as_bytes()) {
        Ok(m) => m,
        Err(_) => reqwest::Method::GET,
    };

    let mut upstream = state.http.request(req_method, target_url.clone());

    let forward_keys = [
        "range",
        "accept",
        "accept-language",
        "content-type",
        "x-goog-api-key",
        "x-user-agent",
        "authorization",
        "app-platform",
    ];
    for key in forward_keys {
        if let Some(val) = req_headers.get(key) {
            if let Ok(s) = val.to_str() {
                if !s.is_empty() {
                    upstream = upstream.header(key, s);
                }
            }
        }
    }
    upstream = upstream.header("user-agent", CHROME_UA);

    let lower_host = host.to_ascii_lowercase();
    if lower_host == "music.youtube.com" {
        upstream = upstream
            .header("origin", "https://music.youtube.com")
            .header("referer", "https://music.youtube.com/")
            .header("x-origin", "https://music.youtube.com");

        let ytm_auth = state
            .accounts
            .read()
            .ok()
            .and_then(|g| g.youtube_music.clone());
        if let Some(auth) = ytm_auth {
            if !auth.cookie.is_empty() {
                upstream = upstream
                    .header("cookie", &auth.cookie)
                    .header("x-goog-authuser", if auth.auth_user.is_empty() { "0" } else { &auth.auth_user });
                if let Some(pid) = &auth.page_id {
                    if !pid.is_empty() {
                        upstream = upstream.header("x-goog-pageid", pid);
                    }
                }
                if let Some(sapisid) = extract_sapisid(&auth.cookie) {
                    upstream = upstream.header(
                        "authorization",
                        build_sapisid_hash(&sapisid, "https://music.youtube.com"),
                    );
                }
            }
        }
    } else if lower_host == "www.youtube.com"
        || lower_host == "youtube.com"
        || lower_host == "jnn-pa.googleapis.com"
    {
        upstream = upstream
            .header("origin", "https://www.youtube.com")
            .header("referer", "https://www.youtube.com/")
            .header("x-origin", "https://www.youtube.com");
    } else if lower_host == "googlevideo.com" || lower_host.ends_with(".googlevideo.com") {
        let is_visionos = target_url
            .query_pairs()
            .any(|(k, v)| k == "c" && v == "VISIONOS");
        if !is_visionos {
            upstream = upstream
                .header("origin", "https://www.youtube.com")
                .header("referer", "https://www.youtube.com/");
        }
    }

    if method != Method::GET && method != Method::HEAD && !body.is_empty() {
        upstream = upstream.body(body);
    }

    match upstream.send().await {
        Ok(res) => {
            let status = StatusCode::from_u16(res.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
            let mut builder = Response::builder()
                .status(status)
                .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                .header(header::ACCESS_CONTROL_ALLOW_METHODS, "GET, POST, HEAD, OPTIONS")
                .header(header::ACCESS_CONTROL_ALLOW_HEADERS, "*")
                .header(header::ACCESS_CONTROL_EXPOSE_HEADERS, "*");

            for (name, value) in res.headers().iter() {
                let lower = name.as_str().to_ascii_lowercase();
                if HOP_BY_HOP.contains(&lower.as_str()) || lower.starts_with("access-control-") {
                    continue;
                }
                if let (Ok(hn), Ok(hv)) = (
                    HeaderName::from_bytes(name.as_str().as_bytes()),
                    HeaderValue::from_bytes(value.as_bytes()),
                ) {
                    builder = builder.header(hn, hv);
                }
            }

            if method == Method::HEAD {
                return builder.body(Body::empty()).unwrap();
            }

            // Stream audio/API chunks directly without buffering entire tracks in RAM.
            let stream = res.bytes_stream();
            builder.body(Body::from_stream(stream)).unwrap()
        }
        Err(err) => (
            StatusCode::BAD_GATEWAY,
            [(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")],
            format!("Wavly proxy error: {err}"),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
struct InternalSpotifyQuery {
    token: Option<String>,
    sid: Option<String>,
}

async fn handle_spotify_internal_options(req_headers: HeaderMap) -> Response {
    let origin = req_headers
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("*");
    Response::builder()
        .status(StatusCode::NO_CONTENT)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin)
        .header(header::ACCESS_CONTROL_ALLOW_METHODS, "POST, OPTIONS")
        .header(header::ACCESS_CONTROL_ALLOW_HEADERS, "content-type")
        .header("Access-Control-Allow-Private-Network", "true")
        .body(Body::empty())
        .unwrap()
}

async fn handle_spotify_internal_post(
    State(state): State<Arc<ServerState>>,
    Query(query): Query<InternalSpotifyQuery>,
    req_headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let origin = req_headers
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("*");

    if query.token.as_deref() != Some(state.internal_token.as_str()) {
        return Response::builder()
            .status(StatusCode::FORBIDDEN)
            .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin)
            .header("Access-Control-Allow-Private-Network", "true")
            .body(Body::empty())
            .unwrap();
    }

    if let (Some(sid), Ok(pkt)) = (query.sid.as_deref(), serde_json::from_slice::<SpotifyPfPacket>(&body)) {
        if let Ok(map) = state.spotify_channels.read() {
            if let Some(tx) = map.get(sid) {
                let _ = tx.send(pkt);
            }
        }
    }

    Response::builder()
        .status(StatusCode::NO_CONTENT)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin)
        .header("Access-Control-Allow-Private-Network", "true")
        .body(Body::empty())
        .unwrap()
}

async fn handle_static(State(state): State<Arc<ServerState>>, uri: Uri) -> Response {
    let raw_path = uri.path();
    let trimmed = raw_path.trim_start_matches('/');
    let lookup = if trimmed.is_empty() {
        "index.html".to_string()
    } else {
        trimmed.to_string()
    };

    let resolver = state.app.asset_resolver();
    let (resolved_path, asset) = match resolver.get(lookup.clone()) {
        Some(a) => (lookup, a),
        None => match resolver.get("index.html".to_string()) {
            Some(a) => ("index.html".to_string(), a),
            None => {
                return (StatusCode::NOT_FOUND, "Bundled web-dist not found").into_response();
            }
        },
    };

    // IMPORTANT: Tauri's AssetResolver falls back unknown SPA routes (like `/home`)
    // straight to `index.html` while reporting `asset.mime_type == "text/html"`.
    // Trust `asset.mime_type` first so SPA routes never get served as `application/octet-stream`!
    let mime: String = if !asset.mime_type.is_empty() && asset.mime_type != "application/octet-stream" {
        if asset.mime_type == "text/html" {
            "text/html; charset=utf-8".to_string()
        } else {
            asset.mime_type
        }
    } else {
        mime_for_path(&resolved_path).to_string()
    };
    let is_html = mime.starts_with("text/html");
    let is_hashed_asset = resolved_path.starts_with("assets/");
    let cache = if is_hashed_asset && !is_html {
        "public, max-age=31536000, immutable"
    } else {
        "no-store"
    };

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CACHE_CONTROL, cache)
        .body(Body::from(asset.bytes))
        .unwrap()
}

async fn handle_rpc(
    State(state): State<Arc<ServerState>>,
    AxumPath(cmd): AxumPath<String>,
    req_headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let token = req_headers
        .get("x-wavly-token")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if token != state.internal_token {
        return (StatusCode::FORBIDDEN, "Invalid token").into_response();
    }

    let payload: Value = serde_json::from_slice(&body).unwrap_or_else(|_| json!({}));
    let port = state.bound_port.load(Ordering::Relaxed);

    let result: Value = match cmd.as_str() {
        "open_external" => {
            let url = payload.get("url").and_then(|v| v.as_str()).unwrap_or("");
            let ok = Url::parse(url)
                .ok()
                .filter(|u| u.scheme() == "https" || u.scheme() == "http")
                .map(|u| open::that(u.as_str()).is_ok())
                .unwrap_or(false);
            json!(ok)
        }
        "check_update" => {
            let res = state
                .http
                .get("https://wavly-web.vercel.app/api/download?info=1")
                .header("user-agent", "Wavly-Desktop-Rust/1.16.6")
                .header("accept", "application/json")
                .send()
                .await;
            match res {
                Ok(r) if r.status().is_success() => match r.json::<Value>().await {
                    Ok(data) => json!({
                        "ok": true,
                        "version": data.get("version").and_then(|v| v.as_str()).unwrap_or(""),
                        "publishedAt": data.get("publishedAt").cloned().unwrap_or(Value::Null),
                    }),
                    Err(e) => json!({ "ok": false, "error": e.to_string() }),
                },
                Ok(r) => json!({ "ok": false, "error": format!("HTTP {}", r.status().as_u16()) }),
                Err(e) => json!({ "ok": false, "error": e.to_string() }),
            }
        }
        "update_player_state" => {
            if let Some(st_val) = payload.get("state") {
                if let Ok(st) = serde_json::from_value::<PlayerStatePayload>(st_val.clone()) {
                    if let Some(win) = state.app.get_webview_window("main") {
                        taskbar::update_taskbar_controls(&win, &st);
                    }
                }
            }
            json!({ "ok": true })
        }
        "load_library" => match load_library_from_disk() {
            Some(data) => json!({ "ok": true, "data": data }),
            None => json!({ "ok": true, "data": Value::Null }),
        },
        "save_library" => {
            let data = payload.get("data").and_then(|v| v.as_str()).unwrap_or("");
            match save_library_to_disk(data) {
                Ok(()) => json!({ "ok": true }),
                Err(err) => json!({ "ok": false, "error": err }),
            }
        }
        "get_accounts" => {
            let summary = state.accounts.read().unwrap().summarize();
            serde_json::to_value(summary).unwrap_or_else(|_| json!({}))
        }
        "sign_in_youtube_music" => accounts::sign_in_youtube_music(&state.app, &state).await,
        "sign_out_youtube_music" => {
            if let Ok(mut guard) = state.accounts.write() {
                guard.youtube_music = None;
                save_accounts_to_disk(&guard);
            }
            json!({ "ok": true })
        }
        "fetch_youtube_playlists" => accounts::fetch_youtube_playlists(&state).await,
        "sign_in_spotify" => {
            accounts::sign_in_spotify(&state.app, &state, &state.spotify_cache, port).await
        }
        "sign_out_spotify" => {
            if let Ok(mut guard) = state.accounts.write() {
                guard.spotify = None;
                save_accounts_to_disk(&guard);
            }
            if let Ok(mut c) = state.spotify_cache.write() {
                c.items = None;
                c.fetched_at = None;
            }
            json!({ "ok": true })
        }
        "fetch_spotify_playlists" => {
            accounts::fetch_spotify_playlists(&state.app, &state, &state.spotify_cache, port).await
        }
        "fetch_spotify_playlist_tracks" => {
            let playlist_id = payload
                .get("playlistId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            accounts::fetch_spotify_playlist_tracks(&state.app, &state, port, playlist_id).await
        }
        _ => {
            return (StatusCode::NOT_FOUND, "Unknown RPC command").into_response();
        }
    };

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(result.to_string()))
        .unwrap()
}

#[derive(Deserialize)]
struct OAuthCallbackQuery {
    code: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

async fn handle_oauth_callback(
    State(state): State<Arc<ServerState>>,
    Query(q): Query<OAuthCallbackQuery>,
) -> Response {
    let (ok, message) = if let Some(code) = q.code.filter(|c| !c.is_empty()) {
        if let Some(win) = state.app.get_webview_window("main") {
            let escaped = serde_json::to_string(&code).unwrap_or_else(|_| "\"\"".to_string());
            let script = format!(
                "if (window.__wavlyOAuthCallback) {{ window.__wavlyOAuthCallback({escaped}); }}"
            );
            let _ = win.eval(&script);
            let _ = win.unminimize();
            let _ = win.show();
            let _ = win.set_focus();
        }
        (
            true,
            "Signed in to Wavly! You can close this browser tab and return to Wavly.".to_string(),
        )
    } else {
        let err = q
            .error_description
            .or(q.error)
            .unwrap_or_else(|| "Google sign-in was cancelled.".to_string());
        (false, err)
    };

    let heading = if ok {
        "Signed in to Wavly"
    } else {
        "Sign-in cancelled"
    };
    let html = format!(
        "<!doctype html><html><head><meta charset='utf-8'><title>Wavly</title>\
        <style>body{{margin:0;height:100vh;display:grid;place-items:center;background:#09090d;color:#f4f4f9;font-family:system-ui,-apple-system,sans-serif;}}\
        .card{{padding:32px 36px;border-radius:18px;background:#14141e;border:1px solid rgba(255,255,255,.1);text-align:center;max-width:420px;}}\
        h1{{margin:0 0 10px;font-size:20px;}}p{{margin:0;color:#9a9ab2;font-size:14px;line-height:1.5;}}</style>\
        </head><body><div class='card'><h1>{heading}</h1><p>{message}</p></div>\
        <script>setTimeout(function(){{window.close();}},1600);</script></body></html>"
    );
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(html))
        .unwrap()
}

/// Binds the embedded Rust server on deterministic loopback port 48219 (falling back to 48220..48229
/// then ephemeral) so Chromium/WebView2 `localStorage` and `IndexedDB` (offline audio downloads)
/// share the exact same persistent origin across launches and updates.
pub async fn start_embedded_server(state: Arc<ServerState>) -> Result<u16, String> {
    let router = Router::new()
        .route("/auth/callback", get(handle_oauth_callback))
        .route("/__wavly_proxy/health", get(handle_health))
        .route("/__wavly_proxy", any(handle_proxy))
        .route("/__wavly_rpc/{cmd}", post(handle_rpc))
        .route(
            "/__wavly_internal/spotify-pf",
            post(handle_spotify_internal_post).options(handle_spotify_internal_options),
        )
        .fallback(get(handle_static))
        .with_state(state.clone());

    let mut listener = None;
    for port in 48219u16..=48229u16 {
        if let Ok(l) = TcpListener::bind(("127.0.0.1", port)).await {
            listener = Some(l);
            break;
        }
    }
    let listener = match listener {
        Some(l) => l,
        None => TcpListener::bind(("127.0.0.1", 0))
            .await
            .map_err(|e| format!("Failed to bind local server: {e}"))?,
    };

    let port = listener
        .local_addr()
        .map_err(|e| format!("Failed to read bound port: {e}"))?
        .port();
    state.bound_port.store(port, Ordering::Relaxed);

    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });

    Ok(port)
}
