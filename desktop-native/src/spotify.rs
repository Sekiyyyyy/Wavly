use crate::innertube;
use crate::models::Track;
use serde_json::Value;

pub struct ImportedSpotifyPlaylist {
    pub title: String,
    pub cover_image: Option<String>,
    pub tracks: Vec<Track>,
}

fn extract_playlist_id(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if let Some(pos) = trimmed.find("/playlist/") {
        let rest = &trimmed[pos + 10..];
        let id: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        if !id.is_empty() {
            return Some(id);
        }
    }
    if trimmed.len() == 22 && trimmed.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Some(trimmed.to_string());
    }
    None
}

/// Imports any public Spotify playlist URL by reading Spotify's public embed page
/// (`open.spotify.com/embed/playlist/<id>`) and resolving every track directly to
/// playable YouTube Music tracks — zero WebView2 needed.
pub async fn import_spotify_playlist(
    http: &reqwest::Client,
    raw_url: &str,
) -> Result<ImportedSpotifyPlaylist, String> {
    let id = extract_playlist_id(raw_url)
        .ok_or_else(|| "Paste a valid Spotify playlist link (open.spotify.com/playlist/...)".to_string())?;
    let embed_url = format!("https://open.spotify.com/embed/playlist/{id}");
    let html = http
        .get(&embed_url)
        .header(
            "user-agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/136.0.0.0 Safari/537.36",
        )
        .send()
        .await
        .map_err(|e| format!("Failed to fetch Spotify playlist: {e}"))?
        .text()
        .await
        .map_err(|e| e.to_string())?;

    let marker = "<script id=\"__NEXT_DATA__\" type=\"application/json\">";
    let start = html
        .find(marker)
        .ok_or_else(|| "Could not read Spotify playlist metadata (ensure playlist is Public)".to_string())?
        + marker.len();
    let rest = &html[start..];
    let end = rest
        .find("</script>")
        .ok_or_else(|| "Malformed Spotify embed payload".to_string())?;
    let data: Value = serde_json::from_str(&rest[..end]).map_err(|e| e.to_string())?;

    let entity = data
        .pointer("/props/pageProps/state/data/entity")
        .ok_or_else(|| "Spotify playlist entity not found".to_string())?;
    let title = entity
        .get("name")
        .or_else(|| entity.get("title"))
        .and_then(|v| v.as_str())
        .unwrap_or("Imported Spotify Playlist")
        .to_string();
    let cover_image = entity
        .pointer("/coverArt/sources/0/url")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let track_list = entity
        .get("trackList")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "No tracks found in Spotify playlist".to_string())?;

    let mut resolved = Vec::new();
    for item in track_list.iter().take(100) {
        let t_name = item.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
        let t_artist = item
            .get("subtitle")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        if t_name.is_empty() {
            continue;
        }
        let q = format!("{t_name} {t_artist}");
        if let Ok(found) = innertube::search_songs(http, &q).await {
            if let Some(first) = found.into_iter().next() {
                resolved.push(first);
            }
        }
    }

    if resolved.is_empty() {
        return Err("No playable tracks could be matched from that playlist.".to_string());
    }

    Ok(ImportedSpotifyPlaylist {
        title,
        cover_image,
        tracks: resolved,
    })
}
