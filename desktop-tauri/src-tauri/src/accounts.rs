use crate::proxy::{build_sapisid_hash, extract_sapisid, ServerState, SpotifyPfPacket, CHROME_UA};
use crate::storage::{
    save_accounts_to_disk, ImportedTrackMeta, RemotePlaylist, SpotifyAuth, YoutubeMusicAuth,
};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::mpsc;
use url::Url;

const SPOTIFY_HOOK_TEMPLATE: &str = include_str!("spotify_hook.js");

/// Applies identical WebView2 browser flags to every secondary auth/sync window so
/// WebView2 reuses the main window's environment cleanly without `HRESULT(0x8007139F)`.
fn apply_shared_webview_args<'a, R: tauri::Runtime, M: Manager<R>>(
    builder: WebviewWindowBuilder<'a, R, M>,
) -> WebviewWindowBuilder<'a, R, M> {
    #[cfg(windows)]
    {
        builder.additional_browser_args(crate::WEBVIEW_BROWSER_ARGS)
    }
    #[cfg(not(windows))]
    {
        builder
    }
}

pub struct SpotifyCache {
    pub items: Option<Vec<RemotePlaylist>>,
    pub fetched_at: Option<Instant>,
}

impl Default for SpotifyCache {
    fn default() -> Self {
        Self {
            items: None,
            fetched_at: None,
        }
    }
}

fn collect_nodes<'a>(node: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    match node {
        Value::Array(arr) => {
            for item in arr {
                collect_nodes(item, key, out);
            }
        }
        Value::Object(map) => {
            if let Some(found) = map.get(key) {
                out.push(found);
            }
            for v in map.values() {
                collect_nodes(v, key, out);
            }
        }
        _ => {}
    }
}

fn runs_text(val: Option<&Value>) -> String {
    val.and_then(|v| v.get("runs"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|r| r.get("text").and_then(|t| t.as_str()))
                .collect::<String>()
        })
        .unwrap_or_default()
}

async fn fetch_ytm_profile(
    http: &reqwest::Client,
    cookie: &str,
    auth_user: &str,
    page_id: Option<&str>,
) -> (String, String, Option<String>) {
    let fallback = ("YouTube Music".to_string(), String::new(), None);
    let Some(sapisid) = extract_sapisid(cookie) else {
        return fallback;
    };

    let mut req = http
        .post("https://music.youtube.com/youtubei/v1/account/account_menu?prettyPrint=false")
        .header("content-type", "application/json")
        .header("user-agent", CHROME_UA)
        .header("origin", "https://music.youtube.com")
        .header("referer", "https://music.youtube.com/")
        .header("x-origin", "https://music.youtube.com")
        .header("x-youtube-client-name", "67")
        .header("x-youtube-client-version", "1.20260401.01.00")
        .header("x-goog-authuser", auth_user)
        .header("cookie", cookie)
        .header("authorization", build_sapisid_hash(&sapisid, "https://music.youtube.com"));

    if let Some(pid) = page_id {
        if !pid.is_empty() {
            req = req.header("x-goog-pageid", pid);
        }
    }

    let body = json!({
        "context": {
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": "1.20260401.01.00",
                "hl": "en",
                "gl": "US"
            }
        }
    });

    let Ok(res) = req.json(&body).send().await else {
        return fallback;
    };
    if !res.status().is_success() {
        return fallback;
    }
    let Ok(data) = res.json::<Value>().await else {
        return fallback;
    };

    let mut headers = Vec::new();
    collect_nodes(&data, "activeAccountHeaderRenderer", &mut headers);
    let Some(hdr) = headers.first() else {
        return fallback;
    };

    let name = runs_text(hdr.get("accountName"));
    let handle = runs_text(hdr.get("channelHandle"));
    let avatar = hdr
        .get("accountPhoto")
        .and_then(|v| v.get("thumbnails"))
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.last())
        .and_then(|t| t.get("url"))
        .and_then(|u| u.as_str())
        .map(|s| s.to_string());

    (
        if name.is_empty() { "YouTube Music".to_string() } else { name },
        handle,
        avatar,
    )
}

pub async fn sign_in_youtube_music(
    app: &AppHandle,
    server: &Arc<ServerState>,
) -> Value {
    let label = format!(
        "ytm-auth-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    );
    let login_url: Url = "https://accounts.google.com/ServiceLogin?ltmpl=music&service=youtube&prompt=select_account&continue=https%3A%2F%2Fmusic.youtube.com%2F"
        .parse()
        .unwrap();

    let win = match apply_shared_webview_args(
        WebviewWindowBuilder::new(app, &label, WebviewUrl::External(login_url))
            .title("Sign in with YouTube Music — Wavly")
            .inner_size(520.0, 700.0)
            .center(),
    )
    .build()
    {
        Ok(w) => w,
        Err(e) => return json!({ "ok": false, "error": format!("Failed to open sign-in window: {e}") }),
    };

    let music_url: Url = "https://music.youtube.com/".parse().unwrap();
    let yt_url: Url = "https://www.youtube.com/".parse().unwrap();
    let started = Instant::now();

    loop {
        tokio::time::sleep(Duration::from_millis(600)).await;
        if app.get_webview_window(&label).is_none() {
            return json!({ "ok": false, "error": "Sign-in cancelled" });
        }
        if started.elapsed() > Duration::from_secs(180) {
            let _ = win.close();
            return json!({ "ok": false, "error": "Sign-in timed out" });
        }

        let current_url = win.url().map(|u| u.to_string()).unwrap_or_default();
        if !current_url.starts_with("https://music.youtube.com") {
            continue;
        }

        let mut merged = std::collections::BTreeMap::new();
        if let Ok(cookies) = win.cookies_for_url(yt_url.clone()) {
            for c in cookies {
                merged.insert(c.name().to_string(), c.value().to_string());
            }
        }
        if let Ok(cookies) = win.cookies_for_url(music_url.clone()) {
            for c in cookies {
                merged.insert(c.name().to_string(), c.value().to_string());
            }
        }
        let cookie_header = merged
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("; ");

        if extract_sapisid(&cookie_header).is_none() {
            continue;
        }

        let (name, handle, avatar) = fetch_ytm_profile(&server.http, &cookie_header, "0", None).await;
        let auth = YoutubeMusicAuth {
            cookie: cookie_header,
            auth_user: "0".to_string(),
            page_id: None,
            name,
            handle,
            avatar,
        };

        let profile = {
            let mut guard = server.accounts.write().unwrap();
            guard.youtube_music = Some(auth);
            save_accounts_to_disk(&guard);
            guard.summarize().youtube_music
        };

        let _ = win.close();
        return json!({ "ok": true, "profile": profile });
    }
}

pub async fn fetch_youtube_playlists(server: &Arc<ServerState>) -> Value {
    let auth = server
        .accounts
        .read()
        .ok()
        .and_then(|g| g.youtube_music.clone());
    let Some(auth) = auth else {
        return json!({ "ok": false, "error": "Not signed in to YouTube Music" });
    };
    let Some(sapisid) = extract_sapisid(&auth.cookie) else {
        return json!({ "ok": false, "error": "YouTube Music session expired. Please sign in again." });
    };

    let mut req = server
        .http
        .post("https://music.youtube.com/youtubei/v1/browse?prettyPrint=false")
        .header("content-type", "application/json")
        .header("user-agent", CHROME_UA)
        .header("origin", "https://music.youtube.com")
        .header("referer", "https://music.youtube.com/")
        .header("x-origin", "https://music.youtube.com")
        .header("x-youtube-client-name", "67")
        .header("x-youtube-client-version", "1.20260401.01.00")
        .header("x-goog-authuser", if auth.auth_user.is_empty() { "0" } else { &auth.auth_user })
        .header("cookie", &auth.cookie)
        .header("authorization", build_sapisid_hash(&sapisid, "https://music.youtube.com"));

    if let Some(pid) = &auth.page_id {
        if !pid.is_empty() {
            req = req.header("x-goog-pageid", pid);
        }
    }

    let body = json!({
        "context": {
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": "1.20260401.01.00",
                "hl": "en",
                "gl": "US"
            },
            "user": { "lockedSafetyMode": false }
        },
        "browseId": "FEmusic_liked_playlists"
    });

    let res = match req.json(&body).send().await {
        Ok(r) => r,
        Err(e) => return json!({ "ok": false, "error": format!("Network error: {e}") }),
    };
    if !res.status().is_success() {
        return json!({ "ok": false, "error": format!("YouTube Music returned HTTP {}", res.status().as_u16()) });
    }
    let Ok(data) = res.json::<Value>().await else {
        return json!({ "ok": false, "error": "Invalid YouTube Music response" });
    };

    let mut items = Vec::new();
    collect_nodes(&data, "musicTwoRowItemRenderer", &mut items);
    collect_nodes(&data, "musicResponsiveListItemRenderer", &mut items);

    let mut playlists = Vec::new();
    let mut seen = HashSet::new();

    for item in items {
        let browse_id = item
            .pointer("/navigationEndpoint/browseEndpoint/browseId")
            .and_then(|v| v.as_str())
            .or_else(|| {
                item.pointer("/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchPlaylistEndpoint/playlistId")
                    .and_then(|v| v.as_str())
            });
        let Some(bid) = browse_id else {
            continue;
        };
        if !bid.starts_with("VL") && !bid.starts_with("PL") && bid != "VLLM" && bid != "LM" {
            continue;
        }
        let clean_id = bid.strip_prefix("VL").unwrap_or(bid).to_string();
        if !seen.insert(clean_id.clone()) {
            continue;
        }

        let mut title = runs_text(item.get("title"));
        if title.is_empty() {
            title = runs_text(
                item.pointer("/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text"),
            );
        }
        if title.is_empty() {
            continue;
        }

        let mut subtitle = runs_text(item.get("subtitle"));
        if subtitle.is_empty() {
            subtitle = runs_text(
                item.pointer("/flexColumns/1/musicResponsiveListItemFlexColumnRenderer/text"),
            );
        }

        let thumbnail = item
            .pointer("/thumbnailRenderer/musicThumbnailRenderer/thumbnail/thumbnails")
            .or_else(|| item.pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails"))
            .and_then(|v| v.as_array())
            .and_then(|arr| arr.last())
            .and_then(|t| t.get("url"))
            .and_then(|u| u.as_str())
            .map(|s| s.to_string());

        playlists.push(RemotePlaylist {
            id: clean_id,
            title,
            subtitle: if subtitle.is_empty() { None } else { Some(subtitle) },
            track_count: None,
            thumbnail,
            provider: "youtube-music".to_string(),
        });
    }

    json!({ "ok": true, "playlists": playlists })
}

// ---- Spotify Web Player Pathfinder Engine (100..2,000+ tracks, zero api.spotify.com 429) ----

fn update_spotify_profile(server: &Arc<ServerState>, payload: &Value) {
    let Some(profile) = payload.pointer("/data/me/profile") else {
        return;
    };
    let name = profile
        .get("name")
        .or_else(|| profile.get("username"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let handle = profile
        .get("username")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let avatar = profile
        .pointer("/avatar/sources")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.last().or_else(|| arr.first()))
        .and_then(|s| s.get("url"))
        .and_then(|u| u.as_str())
        .map(|s| s.to_string());

    if name.is_none() && avatar.is_none() {
        return;
    }

    if let Ok(mut guard) = server.accounts.write() {
        if let Some(sp) = guard.spotify.as_mut() {
            let mut changed = false;
            if let Some(n) = name {
                if !n.is_empty() && sp.name != n {
                    sp.name = n;
                    changed = true;
                }
            }
            if !handle.is_empty() && sp.handle != handle {
                sp.handle = handle;
                changed = true;
            }
            if avatar.is_some() && sp.avatar != avatar {
                sp.avatar = avatar;
                changed = true;
            }
            if changed {
                save_accounts_to_disk(&guard);
            }
        }
    }
}

fn extract_spotify_library(payload: &Value) -> Option<Vec<RemotePlaylist>> {
    let lib_items = payload
        .pointer("/data/me/libraryV3/items")
        .or_else(|| payload.pointer("/data/me/library/items"))
        .and_then(|v| v.as_array())?;

    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for entry in lib_items {
        let item = entry.get("item").unwrap_or(entry);
        let data = item.get("data").unwrap_or(item);
        let uri = item
            .get("_uri")
            .or_else(|| data.get("uri"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let type_name = data.get("__typename").and_then(|v| v.as_str()).unwrap_or("");

        if type_name == "PseudoPlaylist" || uri.ends_with(":collection") {
            if seen.insert("__liked__".to_string()) {
                out.insert(
                    0,
                    RemotePlaylist {
                        id: "__liked__".to_string(),
                        title: data
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Liked Songs")
                            .to_string(),
                        subtitle: Some("Spotify · Saved Tracks".to_string()),
                        track_count: data.get("count").and_then(|v| v.as_u64()),
                        thumbnail: None,
                        provider: "spotify".to_string(),
                    },
                );
            }
            continue;
        }

        let Some(rest) = uri.split("spotify:playlist:").nth(1) else {
            continue;
        };
        let id = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect::<String>();
        if id.is_empty() || !seen.insert(id.clone()) {
            continue;
        }
        let title = data.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
        if title.is_empty() {
            continue;
        }
        let owner = data
            .pointer("/ownerV2/data/name")
            .or_else(|| data.pointer("/ownerV2/data/username"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let thumbnail = data
            .pointer("/images/items/0/sources")
            .or_else(|| data.pointer("/coverArt/sources"))
            .and_then(|v| v.as_array())
            .and_then(|arr| arr.first().or_else(|| arr.last()))
            .and_then(|s| s.get("url"))
            .and_then(|u| u.as_str())
            .map(|s| s.to_string());
        let track_count = data
            .pointer("/content/totalCount")
            .or_else(|| data.get("totalCount"))
            .and_then(|v| v.as_u64());

        out.push(RemotePlaylist {
            id,
            title: title.to_string(),
            subtitle: Some(if owner.is_empty() {
                "Spotify Playlist".to_string()
            } else {
                format!("by {owner}")
            }),
            track_count,
            thumbnail,
            provider: "spotify".to_string(),
        });
    }

    Some(out)
}

fn strip_html_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.trim().to_string()
}

struct ExtractedTracks {
    title: Option<String>,
    description: String,
    cover_image: Option<String>,
    tracks: Vec<ImportedTrackMeta>,
}

fn extract_spotify_tracks(payload: &Value) -> ExtractedTracks {
    let mut title = None;
    let mut description = String::new();
    let mut cover_image = None;
    let mut tracks = Vec::new();

    let mut push_node = |node: &Value| {
        let t = node
            .pointer("/itemV2/data")
            .or_else(|| node.pointer("/track/data"))
            .or_else(|| node.get("data"))
            .unwrap_or(node);
        let Some(obj) = t.as_object() else {
            return;
        };
        if let Some(tn) = obj.get("__typename").and_then(|v| v.as_str()) {
            if tn != "Track" && tn != "Episode" {
                return;
            }
        }
        let name = obj
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        if name.is_empty() {
            return;
        }
        let artist_items = t
            .pointer("/artists/items")
            .or_else(|| t.pointer("/firstArtist/items"))
            .and_then(|v| v.as_array());
        let artist = artist_items
            .map(|arr| {
                arr.iter()
                    .filter_map(|a| {
                        a.pointer("/profile/name")
                            .or_else(|| a.get("name"))
                            .and_then(|v| v.as_str())
                    })
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        let album = t
            .pointer("/albumOfTrack/name")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let ms = t
            .pointer("/trackDuration/totalMilliseconds")
            .or_else(|| t.pointer("/duration/totalMilliseconds"))
            .or_else(|| t.get("duration_ms"))
            .and_then(|v| v.as_u64());
        let duration_sec = ms.filter(|&m| m > 0).map(|m| (m + 500) / 1000);

        tracks.push(ImportedTrackMeta {
            title: name.to_string(),
            artist,
            album,
            duration_sec,
        });
    };

    if let Some(pl) = payload.pointer("/data/playlistV2") {
        if let Some(n) = pl.get("name").and_then(|v| v.as_str()) {
            let trimmed = n.trim();
            if !trimmed.is_empty() {
                title = Some(trimmed.to_string());
            }
        }
        if let Some(d) = pl.get("description").and_then(|v| v.as_str()) {
            let clean = strip_html_tags(d);
            if !clean.is_empty() {
                description = clean;
            }
        }
        cover_image = pl
            .pointer("/images/items/0/sources")
            .or_else(|| pl.pointer("/coverArt/sources"))
            .and_then(|v| v.as_array())
            .and_then(|arr| arr.first().or_else(|| arr.last()))
            .and_then(|s| s.get("url"))
            .and_then(|u| u.as_str())
            .map(|s| s.to_string());
        if let Some(items) = pl.pointer("/content/items").and_then(|v| v.as_array()) {
            for entry in items {
                push_node(entry);
            }
        }
    }

    if let Some(lib_tracks) = payload.pointer("/data/me/library/tracks") {
        title = Some("Spotify Liked Songs".to_string());
        if let Some(items) = lib_tracks.get("items").and_then(|v| v.as_array()) {
            for entry in items {
                push_node(entry);
            }
        }
    }

    ExtractedTracks {
        title,
        description,
        cover_image,
        tracks,
    }
}

fn build_spotify_hook(port: u16, token: &str, sid: &str, auto_paginate: bool, is_liked: bool) -> String {
    let endpoint = format!(
        "http://127.0.0.1:{port}/__wavly_internal/spotify-pf?token={token}&sid={sid}"
    );
    SPOTIFY_HOOK_TEMPLATE
        .replace("__ENDPOINT__", &endpoint)
        .replace("__AUTO_PAGINATE__", if auto_paginate { "true" } else { "false" })
        .replace("__IS_LIKED__", if is_liked { "true" } else { "false" })
}

fn register_spotify_channel(
    server: &Arc<ServerState>,
    sid: &str,
) -> mpsc::UnboundedReceiver<SpotifyPfPacket> {
    let (tx, rx) = mpsc::unbounded_channel();
    if let Ok(mut map) = server.spotify_channels.write() {
        map.insert(sid.to_string(), tx);
    }
    rx
}

fn unregister_spotify_channel(server: &Arc<ServerState>, sid: &str) {
    if let Ok(mut map) = server.spotify_channels.write() {
        map.remove(sid);
    }
}

pub async fn sign_in_spotify(
    app: &AppHandle,
    server: &Arc<ServerState>,
    cache: &Arc<RwLock<SpotifyCache>>,
    port: u16,
) -> Value {
    let sid = format!("sp-auth-{}", rand::random::<u64>());
    let label = sid.clone();
    let mut rx = register_spotify_channel(server, &sid);
    let hook = build_spotify_hook(port, &server.internal_token, &sid, false, false);

    let login_url: Url = "https://accounts.spotify.com/en/login?continue=https%3A%2F%2Fopen.spotify.com%2F"
        .parse()
        .unwrap();

    let win = match apply_shared_webview_args(
        WebviewWindowBuilder::new(app, &label, WebviewUrl::External(login_url))
            .title("Sign in with Spotify — Wavly")
            .inner_size(520.0, 700.0)
            .center()
            .user_agent(CHROME_UA)
            .initialization_script(&hook),
    )
    .build()
    {
        Ok(w) => w,
        Err(e) => {
            unregister_spotify_channel(server, &sid);
            return json!({ "ok": false, "error": format!("Failed to open Spotify login: {e}") });
        }
    };

    let open_url: Url = "https://open.spotify.com/".parse().unwrap();
    let started = Instant::now();
    let mut sp_dc_found: Option<String> = None;
    let mut sp_dc_at: Option<Instant> = None;
    let mut profile_found: Option<(String, String, Option<String>)> = None;
    let mut library_found: Option<Vec<RemotePlaylist>> = None;

    loop {
        while let Ok(pkt) = rx.try_recv() {
            if let Some(p) = pkt.data.pointer("/data/me/profile") {
                let name = p
                    .get("name")
                    .or_else(|| p.get("username"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let handle = p.get("username").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let avatar = p
                    .pointer("/avatar/sources")
                    .and_then(|v| v.as_array())
                    .and_then(|arr| arr.last().or_else(|| arr.first()))
                    .and_then(|s| s.get("url"))
                    .and_then(|u| u.as_str())
                    .map(|s| s.to_string());
                if !name.is_empty() || avatar.is_some() {
                    profile_found = Some((name, handle, avatar));
                }
            }
            if let Some(lib) = extract_spotify_library(&pkt.data) {
                if !lib.is_empty() {
                    library_found = Some(lib);
                }
            }
        }

        if sp_dc_found.is_none() {
            let current_url = win.url().map(|u| u.to_string()).unwrap_or_default();
            if current_url.starts_with("https://open.spotify.com") {
                if let Ok(cookies) = win.cookies_for_url(open_url.clone()) {
                    if let Some(c) = cookies.iter().find(|c| c.name() == "sp_dc" && !c.value().is_empty()) {
                        sp_dc_found = Some(c.value().to_string());
                        sp_dc_at = Some(Instant::now());
                    }
                }
            }
        }

        let ready_to_finish = sp_dc_found.is_some()
            && ((profile_found.is_some() && library_found.is_some())
                || sp_dc_at
                    .map(|t| t.elapsed() > Duration::from_millis(4500))
                    .unwrap_or(false));

        if ready_to_finish {
            let sp_dc = sp_dc_found.unwrap();
            let (name, handle, avatar) = profile_found.unwrap_or_else(|| ("Spotify".into(), String::new(), None));
            let profile = {
                let mut guard = server.accounts.write().unwrap();
                guard.spotify = Some(SpotifyAuth {
                    sp_dc,
                    name: if name.is_empty() { "Spotify".into() } else { name },
                    handle,
                    avatar,
                });
                save_accounts_to_disk(&guard);
                guard.summarize().spotify
            };
            if let Some(lib) = library_found {
                if let Ok(mut c) = cache.write() {
                    c.items = Some(lib);
                    c.fetched_at = Some(Instant::now());
                }
            }
            let _ = win.close();
            unregister_spotify_channel(server, &sid);
            return json!({ "ok": true, "profile": profile });
        }

        if app.get_webview_window(&label).is_none() {
            unregister_spotify_channel(server, &sid);
            return json!({ "ok": false, "error": "Sign-in cancelled" });
        }
        if started.elapsed() > Duration::from_secs(180) {
            let _ = win.close();
            unregister_spotify_channel(server, &sid);
            return json!({ "ok": false, "error": "Sign-in timed out" });
        }

        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

pub async fn fetch_spotify_playlists(
    app: &AppHandle,
    server: &Arc<ServerState>,
    cache: &Arc<RwLock<SpotifyCache>>,
    port: u16,
) -> Value {
    let signed_in = server
        .accounts
        .read()
        .ok()
        .and_then(|g| g.spotify.as_ref().map(|s| !s.sp_dc.is_empty()))
        .unwrap_or(false);
    if !signed_in {
        return json!({ "ok": false, "error": "Not signed in to Spotify" });
    }

    if let Ok(c) = cache.read() {
        if let (Some(items), Some(at)) = (&c.items, c.fetched_at) {
            if at.elapsed() < Duration::from_secs(120) {
                return json!({ "ok": true, "playlists": items });
            }
        }
    }

    let sid = format!("sp-lib-{}", rand::random::<u64>());
    let label = sid.clone();
    let mut rx = register_spotify_channel(server, &sid);
    let hook = build_spotify_hook(port, &server.internal_token, &sid, false, false);
    let url: Url = "https://open.spotify.com/".parse().unwrap();

    let win = match apply_shared_webview_args(
        WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
            .visible(false)
            .inner_size(1280.0, 820.0)
            .user_agent(CHROME_UA)
            .initialization_script(&hook),
    )
    .build()
    {
        Ok(w) => w,
        Err(e) => {
            unregister_spotify_channel(server, &sid);
            return json!({ "ok": false, "error": format!("Could not open Spotify background sync: {e}") });
        }
    };

    let started = Instant::now();
    let mut best_list: Option<Vec<RemotePlaylist>> = None;
    let mut found_at: Option<Instant> = None;

    loop {
        while let Ok(pkt) = rx.try_recv() {
            update_spotify_profile(server, &pkt.data);
            if let Some(parsed) = extract_spotify_library(&pkt.data) {
                let non_empty = !parsed.is_empty();
                best_list = Some(parsed);
                if non_empty && found_at.is_none() {
                    found_at = Some(Instant::now());
                }
            }
        }

        if let Some(t) = found_at {
            if t.elapsed() >= Duration::from_millis(500) {
                break;
            }
        }

        let nav_url = win.url().map(|u| u.to_string()).unwrap_or_default();
        if nav_url.starts_with("https://accounts.spotify.com/") {
            let _ = win.close();
            unregister_spotify_channel(server, &sid);
            return json!({
                "ok": false,
                "error": "Spotify session expired. Please sign in to Spotify again in Settings."
            });
        }

        if started.elapsed() > Duration::from_secs(12) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(120)).await;
    }

    let _ = win.close();
    unregister_spotify_channel(server, &sid);

    let playlists = best_list.unwrap_or_default();
    if let Ok(mut c) = cache.write() {
        c.items = Some(playlists.clone());
        c.fetched_at = Some(Instant::now());
    }
    json!({ "ok": true, "playlists": playlists })
}

pub async fn fetch_spotify_playlist_tracks(
    app: &AppHandle,
    server: &Arc<ServerState>,
    port: u16,
    playlist_id: &str,
) -> Value {
    let signed_in = server
        .accounts
        .read()
        .ok()
        .and_then(|g| g.spotify.as_ref().map(|s| !s.sp_dc.is_empty()))
        .unwrap_or(false);
    if !signed_in {
        return json!({ "ok": false, "error": "Not signed in to Spotify" });
    }

    let is_liked = playlist_id == "__liked__";
    let target_str = if is_liked {
        "https://open.spotify.com/collection/tracks".to_string()
    } else {
        format!("https://open.spotify.com/playlist/{playlist_id}")
    };
    let Ok(url) = Url::parse(&target_str) else {
        return json!({ "ok": false, "error": "Invalid Spotify playlist ID" });
    };

    let sid = format!("sp-tr-{}", rand::random::<u64>());
    let label = sid.clone();
    let mut rx = register_spotify_channel(server, &sid);
    let hook = build_spotify_hook(port, &server.internal_token, &sid, true, is_liked);

    let win = match apply_shared_webview_args(
        WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
            .visible(false)
            .inner_size(1280.0, 820.0)
            .user_agent(CHROME_UA)
            .initialization_script(&hook),
    )
    .build()
    {
        Ok(w) => w,
        Err(e) => {
            unregister_spotify_channel(server, &sid);
            return json!({ "ok": false, "error": format!("Could not load Spotify playlist: {e}") });
        }
    };

    let mut playlist_title = if is_liked {
        "Spotify Liked Songs".to_string()
    } else {
        "Imported Spotify Playlist".to_string()
    };
    let mut playlist_desc = String::new();
    let mut playlist_cover: Option<String> = None;
    let mut collected: Vec<ImportedTrackMeta> = Vec::new();
    let mut seen_keys: HashSet<String> = HashSet::new();
    let mut done_received = false;
    let mut last_packet_at: Option<Instant> = None;
    let started = Instant::now();

    loop {
        while let Ok(pkt) = rx.try_recv() {
            if pkt.op == "__wavly_done__" {
                done_received = true;
                continue;
            }
            update_spotify_profile(server, &pkt.data);
            let extracted = extract_spotify_tracks(&pkt.data);
            if let Some(t) = extracted.title {
                playlist_title = t;
            }
            if !extracted.description.is_empty() && playlist_desc.is_empty() {
                playlist_desc = extracted.description;
            }
            if extracted.cover_image.is_some() && playlist_cover.is_none() {
                playlist_cover = extracted.cover_image;
            }
            for t in extracted.tracks {
                let key = format!("{}|{}", t.title.to_lowercase(), t.artist.to_lowercase());
                if seen_keys.insert(key) {
                    collected.push(t);
                    last_packet_at = Some(Instant::now());
                }
            }
        }

        if done_received {
            break;
        }
        if let Some(last) = last_packet_at {
            if last.elapsed() > Duration::from_secs(10) {
                break;
            }
        }

        let nav_url = win.url().map(|u| u.to_string()).unwrap_or_default();
        if nav_url.starts_with("https://accounts.spotify.com/") {
            let _ = win.close();
            unregister_spotify_channel(server, &sid);
            return json!({
                "ok": false,
                "error": "Spotify session expired. Please sign in to Spotify again in Settings."
            });
        }

        if started.elapsed() > Duration::from_secs(45) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(120)).await;
    }

    let _ = win.close();
    unregister_spotify_channel(server, &sid);

    if collected.is_empty() {
        return json!({
            "ok": false,
            "error": "Could not load tracks from Spotify. Click Refresh or reconnect Spotify in Settings."
        });
    }

    json!({
        "ok": true,
        "title": playlist_title,
        "description": playlist_desc,
        "coverImage": playlist_cover,
        "tracks": collected
    })
}
