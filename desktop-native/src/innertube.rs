use crate::models::{AlbumRef, ArtistRef, HomeShelf, Track};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::RwLock;

const WEB_REMIX_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/136.0.0.0 Safari/537.36";
const ANDROID_VR_UA: &str = "com.google.android.apps.youtube.vr.oculus/1.65.10 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip";
const IOS_UA: &str = "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)";

static VISITOR_DATA: RwLock<Option<String>> = RwLock::new(None);

pub struct ResolvedStream {
    pub url: String,
    pub user_agent: String,
    pub duration_sec: Option<f64>,
}

async fn get_visitor_data(http: &reqwest::Client) -> String {
    if let Ok(g) = VISITOR_DATA.read() {
        if let Some(vd) = g.as_ref() {
            return vd.clone();
        }
    }
    if let Ok(res) = http
        .get("https://www.youtube.com/sw.js_data")
        .header("user-agent", WEB_REMIX_UA)
        .send()
        .await
    {
        if let Ok(text) = res.text().await {
            // Find the `"Cg..."` visitor data token inside YouTube's sw.js_data response.
            if let Some(pos) = text.find("\"Cg") {
                let slice = &text[pos + 1..];
                if let Some(end) = slice.find('"') {
                    let candidate = &slice[..end];
                    if candidate.len() >= 16 && candidate.len() <= 512 {
                        let vd = candidate.to_string();
                        if let Ok(mut w) = VISITOR_DATA.write() {
                            *w = Some(vd.clone());
                        }
                        return vd;
                    }
                }
            }
        }
    }
    String::new()
}

fn web_remix_context(vd: &str) -> Value {
    let mut client = json!({
        "clientName": "WEB_REMIX",
        "clientVersion": "1.20260401.01.00",
        "hl": "en",
        "gl": "ID",
    });
    if !vd.is_empty() {
        client["visitorData"] = Value::String(vd.to_string());
    }
    json!({ "client": client })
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

fn parse_duration_text(text: &str) -> Option<f64> {
    let parts: Vec<u64> = text
        .trim()
        .split(':')
        .map(|p| p.trim().parse::<u64>().ok())
        .collect::<Option<Vec<_>>>()?;
    match parts.as_slice() {
        [m, s] => Some((*m * 60 + *s) as f64),
        [h, m, s] => Some((*h * 3600 + *m * 60 + *s) as f64),
        _ => None,
    }
}

fn best_thumb(val: Option<&Value>) -> Option<String> {
    let arr = val
        .and_then(|v| v.get("musicThumbnailRenderer").or(Some(v)))
        .and_then(|v| v.get("thumbnail").or(Some(v)))
        .and_then(|v| v.get("thumbnails"))
        .and_then(|v| v.as_array())?;
    let raw = arr
        .last()
        .and_then(|t| t.get("url"))
        .and_then(|u| u.as_str())?;
    // Upgrade tiny 60/120px thumbnails to crisp 240px for low-RAM sharp cards.
    Some(
        raw.replace("w60-h60", "w240-h240")
            .replace("w120-h120", "w240-h240"),
    )
}

fn parse_flex_item(item: &Value) -> Option<Track> {
    let video_id = item
        .pointer("/playlistItemData/videoId")
        .or_else(|| item.pointer("/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId"))
        .or_else(|| item.pointer("/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text/runs/0/navigationEndpoint/watchEndpoint/videoId"))
        .and_then(|v| v.as_str())?
        .to_string();
    if video_id.is_empty() {
        return None;
    }

    let cols = item.get("flexColumns").and_then(|v| v.as_array())?;
    let title = runs_text(
        cols.first()
            .and_then(|c| c.pointer("/musicResponsiveListItemFlexColumnRenderer/text")),
    );
    if title.is_empty() {
        return None;
    }

    let mut artists: Vec<ArtistRef> = Vec::new();
    let mut album: Option<AlbumRef> = None;
    let mut duration_sec: Option<f64> = None;

    if let Some(runs) = cols
        .get(1)
        .and_then(|c| c.pointer("/musicResponsiveListItemFlexColumnRenderer/text/runs"))
        .and_then(|v| v.as_array())
    {
        for r in runs {
            let txt = r.get("text").and_then(|t| t.as_str()).unwrap_or("").trim();
            if txt.is_empty() || txt == "•" || txt == "," || txt == "&" || txt == "Song" || txt == "Video" {
                continue;
            }
            if let Some(dur) = parse_duration_text(txt) {
                duration_sec = Some(dur);
                continue;
            }
            let browse_id = r
                .pointer("/navigationEndpoint/browseEndpoint/browseId")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let page_type = r
                .pointer("/navigationEndpoint/browseEndpoint/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if page_type == "MUSIC_PAGE_TYPE_ALBUM" {
                album = Some(AlbumRef {
                    name: txt.to_string(),
                    id: browse_id,
                });
            } else if page_type == "MUSIC_PAGE_TYPE_ARTIST" || artists.is_empty() {
                if !txt.contains("plays") && !txt.contains("views") {
                    artists.push(ArtistRef {
                        name: txt.to_string(),
                        id: browse_id,
                    });
                }
            }
        }
    }

    if duration_sec.is_none() {
        if let Some(fixed) = item.get("fixedColumns").and_then(|v| v.as_array()) {
            for f in fixed {
                let txt = runs_text(f.pointer("/musicResponsiveListItemFixedColumnRenderer/text"));
                if let Some(d) = parse_duration_text(&txt) {
                    duration_sec = Some(d);
                    break;
                }
            }
        }
    }

    let thumbnail = best_thumb(item.get("thumbnail"))
        .or_else(|| Some(format!("https://i.ytimg.com/vi/{video_id}/mqdefault.jpg")));

    Some(Track {
        video_id,
        title,
        artists,
        album,
        duration_sec,
        explicit: false,
        thumbnail,
        index: None,
        plays: None,
    })
}

fn parse_two_row_item(item: &Value) -> Option<Track> {
    let video_id = item
        .pointer("/navigationEndpoint/watchEndpoint/videoId")
        .or_else(|| item.pointer("/thumbnailOverlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId"))
        .and_then(|v| v.as_str())?
        .to_string();
    if video_id.is_empty() {
        return None;
    }
    let title = runs_text(item.get("title"));
    if title.is_empty() {
        return None;
    }
    let sub = runs_text(item.get("subtitle"));
    let artist_name = sub
        .split('•')
        .map(|s| s.trim())
        .find(|s| !s.is_empty() && *s != "Song" && *s != "Video")
        .unwrap_or("YouTube Music")
        .to_string();
    let thumbnail = best_thumb(item.get("thumbnailRenderer"))
        .or_else(|| Some(format!("https://i.ytimg.com/vi/{video_id}/mqdefault.jpg")));

    Some(Track {
        video_id,
        title,
        artists: vec![ArtistRef {
            name: artist_name,
            id: None,
        }],
        album: None,
        duration_sec: None,
        explicit: false,
        thumbnail,
        index: None,
        plays: None,
    })
}

fn collect_tracks(node: &Value, seen: &mut HashSet<String>, out: &mut Vec<Track>) {
    match node {
        Value::Array(arr) => {
            for item in arr {
                collect_tracks(item, seen, out);
            }
        }
        Value::Object(map) => {
            if let Some(flex) = map.get("musicResponsiveListItemRenderer") {
                if let Some(t) = parse_flex_item(flex) {
                    if seen.insert(t.video_id.clone()) {
                        out.push(t);
                    }
                }
            }
            if let Some(two) = map.get("musicTwoRowItemRenderer") {
                if let Some(t) = parse_two_row_item(two) {
                    if seen.insert(t.video_id.clone()) {
                        out.push(t);
                    }
                }
            }
            for v in map.values() {
                collect_tracks(v, seen, out);
            }
        }
        _ => {}
    }
}

pub async fn fetch_home_shelves(http: &reqwest::Client) -> Result<Vec<HomeShelf>, String> {
    let vd = get_visitor_data(http).await;
    let body = json!({
        "context": web_remix_context(&vd),
        "browseId": "FEmusic_home",
    });
    let res = http
        .post("https://music.youtube.com/youtubei/v1/browse?prettyPrint=false")
        .header("user-agent", WEB_REMIX_UA)
        .header("origin", "https://music.youtube.com")
        .header("referer", "https://music.youtube.com/")
        .header("x-youtube-client-name", "67")
        .header("x-youtube-client-version", "1.20260401.01.00")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Home fetch failed: {e}"))?;
    let data: Value = res.json().await.map_err(|e| e.to_string())?;

    let mut shelves = Vec::new();
    let sections = data
        .pointer("/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents")
        .and_then(|v| v.as_array());
    if let Some(secs) = sections {
        for sec in secs {
            let Some(carousel) = sec.get("musicCarouselShelfRenderer") else {
                continue;
            };
            let title = runs_text(
                carousel.pointer("/header/musicCarouselShelfBasicHeaderRenderer/title"),
            );
            if title.is_empty() {
                continue;
            }
            let mut seen = HashSet::new();
            let mut tracks = Vec::new();
            if let Some(contents) = carousel.get("contents") {
                collect_tracks(contents, &mut seen, &mut tracks);
            }
            if !tracks.is_empty() {
                tracks.truncate(16);
                shelves.push(HomeShelf { title, tracks });
            }
        }
    }
    if shelves.is_empty() {
        // Fallback: load trending Indonesian/Global songs via search so Home is never empty.
        if let Ok(top) = search_songs(http, "Top Hits Indonesia 2026").await {
            if !top.is_empty() {
                shelves.push(HomeShelf {
                    title: "Quick Picks".to_string(),
                    tracks: top,
                });
            }
        }
    }
    Ok(shelves)
}

pub async fn search_songs(http: &reqwest::Client, query: &str) -> Result<Vec<Track>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let vd = get_visitor_data(http).await;
    // Songs filter ("EgWKAQIIAWoKEAkQChAFEAMQBA==") gives clean official music tracks first.
    let body = json!({
        "context": web_remix_context(&vd),
        "query": q,
        "params": "EgWKAQIIAWoKEAkQChAFEAMQBA==",
    });
    let res = http
        .post("https://music.youtube.com/youtubei/v1/search?prettyPrint=false")
        .header("user-agent", WEB_REMIX_UA)
        .header("origin", "https://music.youtube.com")
        .header("referer", "https://music.youtube.com/")
        .header("x-youtube-client-name", "67")
        .header("x-youtube-client-version", "1.20260401.01.00")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Search failed: {e}"))?;
    let data: Value = res.json().await.map_err(|e| e.to_string())?;

    let mut seen = HashSet::new();
    let mut tracks = Vec::new();
    collect_tracks(&data, &mut seen, &mut tracks);
    tracks.truncate(30);
    Ok(tracks)
}

pub async fn fetch_up_next(http: &reqwest::Client, video_id: &str) -> Vec<Track> {
    let vd = get_visitor_data(http).await;
    let body = json!({
        "context": web_remix_context(&vd),
        "videoId": video_id,
        "playlistId": format!("RDAMVM{video_id}"),
        "isAudioOnly": true,
    });
    let Ok(res) = http
        .post("https://music.youtube.com/youtubei/v1/next?prettyPrint=false")
        .header("user-agent", WEB_REMIX_UA)
        .header("origin", "https://music.youtube.com")
        .header("referer", "https://music.youtube.com/")
        .header("x-youtube-client-name", "67")
        .header("x-youtube-client-version", "1.20260401.01.00")
        .json(&body)
        .send()
        .await
    else {
        return Vec::new();
    };
    let Ok(data) = res.json::<Value>().await else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    seen.insert(video_id.to_string());
    let mut tracks = Vec::new();
    if let Some(items) = data.pointer(
        "/contents/singleColumnMusicWatchNextResultsRenderer/tabbedRenderer/watchNextTabbedResultsRenderer/tabs/0/tabRenderer/content/musicQueueRenderer/content/playlistPanelRenderer/contents",
    ).and_then(|v| v.as_array()) {
        for item in items {
            let Some(pvr) = item.get("playlistPanelVideoRenderer") else {
                continue;
            };
            let vid = pvr.get("videoId").and_then(|v| v.as_str()).unwrap_or("");
            if vid.is_empty() || !seen.insert(vid.to_string()) {
                continue;
            }
            let title = runs_text(pvr.get("title"));
            if title.is_empty() {
                continue;
            }
            let artist_txt = runs_text(pvr.get("longBylineText"))
                .split('•')
                .next()
                .unwrap_or("YouTube Music")
                .trim()
                .to_string();
            let dur = parse_duration_text(&runs_text(pvr.get("lengthText")));
            let thumb = best_thumb(pvr.get("thumbnail"))
                .or_else(|| Some(format!("https://i.ytimg.com/vi/{vid}/mqdefault.jpg")));
            tracks.push(Track {
                video_id: vid.to_string(),
                title,
                artists: vec![ArtistRef {
                    name: artist_txt,
                    id: None,
                }],
                album: None,
                duration_sec: dur,
                explicit: false,
                thumbnail: thumb,
                index: None,
                plays: None,
            });
            if tracks.len() >= 15 {
                break;
            }
        }
    }
    tracks
}

/// Resolves a direct, unencrypted playable M4A (AAC-LC) audio stream URL via InnerTube
/// `ANDROID_VR` (primary) and `IOS` (fallback) — zero WebView2, zero external binaries.
pub async fn resolve_audio_stream(
    http: &reqwest::Client,
    video_id: &str,
) -> Result<ResolvedStream, String> {
    let vd = get_visitor_data(http).await;
    let attempts = [
        (
            "ANDROID_VR",
            "1.65.10",
            "28",
            ANDROID_VR_UA,
            json!({
                "clientName": "ANDROID_VR",
                "clientVersion": "1.65.10",
                "deviceMake": "Oculus",
                "deviceModel": "Quest 3",
                "osName": "Android",
                "osVersion": "12L",
                "androidSdkVersion": 32,
                "hl": "en",
                "gl": "ID",
            }),
        ),
        (
            "IOS",
            "20.10.4",
            "5",
            IOS_UA,
            json!({
                "clientName": "IOS",
                "clientVersion": "20.10.4",
                "deviceMake": "Apple",
                "deviceModel": "iPhone16,2",
                "osName": "iPhone",
                "osVersion": "18.3.2.22D82",
                "hl": "en",
                "gl": "ID",
            }),
        ),
    ];

    let mut last_err = "No playable audio stream found".to_string();

    for (name, ver, cid, ua, client_obj) in attempts {
        let body = json!({
            "videoId": video_id,
            "context": { "client": client_obj },
            "contentCheckOk": true,
            "racyCheckOk": true,
        });
        let mut req = http
            .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
            .header("user-agent", ua)
            .header("x-youtube-client-name", cid)
            .header("x-youtube-client-version", ver)
            .json(&body);
        if !vd.is_empty() {
            req = req.header("x-goog-visitor-id", &vd);
        }
        let Ok(res) = req.send().await else {
            last_err = format!("{name}: network error");
            continue;
        };
        let Ok(data) = res.json::<Value>().await else {
            last_err = format!("{name}: invalid JSON");
            continue;
        };
        let status = data
            .pointer("/playabilityStatus/status")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if status != "OK" {
            let reason = data
                .pointer("/playabilityStatus/reason")
                .and_then(|v| v.as_str())
                .unwrap_or(status);
            last_err = format!("{name}: {reason}");
            continue;
        }
        let duration_sec = data
            .pointer("/videoDetails/lengthSeconds")
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<f64>().ok());

        let Some(formats) = data
            .pointer("/streamingData/adaptiveFormats")
            .and_then(|v| v.as_array())
        else {
            continue;
        };

        // Pick best AAC/MP4 audio stream (itag 140 / 139 — natively decoded by symphonia-isomp4 + symphonia-aac).
        let mut best: Option<(u64, String)> = None;
        for f in formats {
            let mime = f.get("mimeType").and_then(|v| v.as_str()).unwrap_or("");
            let Some(url) = f.get("url").and_then(|v| v.as_str()) else {
                continue;
            };
            if mime.starts_with("audio/mp4") {
                let br = f.get("bitrate").and_then(|v| v.as_u64()).unwrap_or(0);
                if best.as_ref().map(|(b, _)| br > *b).unwrap_or(true) {
                    best = Some((br, url.to_string()));
                }
            }
        }
        if let Some((_, url)) = best {
            return Ok(ResolvedStream {
                url,
                user_agent: ua.to_string(),
                duration_sec,
            });
        }
    }

    Err(last_err)
}
