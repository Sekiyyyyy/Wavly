//! The sound of a track: where YouTube has it, and how it gets here.

use crate::cache::AudioCache;
use crate::client::{ApiClient, Identity};
use crate::error::CoreError;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use wavly_audio::{Download, StreamDecoder};

/// googlevideo slows down requests for much more than this.
const CHUNK: usize = 1 << 20;
/// About fifteen seconds of music: enough to start with.
const FIRST: usize = 1 << 18;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioQuality {
    #[default]
    High,
    Low,
}

impl AudioQuality {
    pub const ALL: [Self; 2] = [Self::High, Self::Low];
    pub fn index(self) -> usize {
        self as usize
    }
    pub fn from_index(i: usize) -> Self {
        Self::ALL.get(i).copied().unwrap_or_default()
    }
    pub fn cache_tag(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Low => "low",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::High => "High",
            Self::Low => "Data saver",
        }
    }
}

static QUALITY: AtomicU8 = AtomicU8::new(0);
pub fn audio_quality() -> AudioQuality {
    AudioQuality::from_index(QUALITY.load(Ordering::Relaxed) as usize)
}
pub fn set_audio_quality(quality: AudioQuality) {
    QUALITY.store(quality as u8, Ordering::Relaxed)
}

#[derive(Clone, Debug, PartialEq)]
struct Source {
    url: String,
    len: usize,
    /// YouTube's number for codec and bit rate. 140 is AAC at 128 kbit/s.
    format: u32,
}

/// The best AAC stream there is, or the smallest one.
fn pick(player: &Value, quality: AudioQuality) -> Option<Source> {
    let formats = player.pointer("/streamingData/adaptiveFormats")?.as_array()?;
    let usable = formats.iter().filter(|f| f["mimeType"].as_str().is_some_and(|m| m.starts_with("audio/mp4")) && f["url"].is_string());
    let rate = |f: &&Value| f["bitrate"].as_u64().unwrap_or(0);
    let best = match quality {
        AudioQuality::High => usable.max_by_key(rate),
        AudioQuality::Low => usable.min_by_key(rate),
    }?;
    Some(Source {
        url: best["url"].as_str()?.into(),
        len: best["contentLength"].as_str()?.parse().ok()?,
        format: best["itag"].as_u64()? as u32,
    })
}

async fn resolve(api: &ApiClient, id: &str, quality: AudioQuality) -> Result<Source, CoreError> {
    let mut last = None;
    for who in [Identity::Vision, Identity::VisionOld] {
        let body = json!({ "videoId": id, "contentCheckOk": true, "racyCheckOk": true });
        match api.call("player", who, body).await {
            Ok(v) => {
                if let Some(source) = pick(&v, quality) {
                    return Ok(source);
                }
                let status = &v["playabilityStatus"];
                let why = status["reason"].as_str().or(status["status"].as_str()).unwrap_or("no audio stream");
                last = Some(CoreError::Unplayable(why.into()))
            }
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap())
}

async fn range(api: &ApiClient, source: &Source, from: usize, size: usize) -> Result<Vec<u8>, CoreError> {
    let to = (from + size).min(source.len) - 1;
    let response = api.http().get(&source.url).header("Range", format!("bytes={from}-{to}")).send().await?;
    if response.status().as_u16() != 206 && !(from == 0 && to + 1 == source.len && response.status().is_success()) {
        return Err(CoreError::Status { status: response.status().as_u16(), body: "audio".into() });
    }
    let bytes = response.bytes().await?.to_vec();
    if bytes.len() != to + 1 - from {
        return Err(CoreError::Status { status: 206, body: "short answer".into() });
    }
    Ok(bytes)
}

/// Fetches what is missing. An address that is refused is asked for once more, as they expire.
async fn fetch(api: &ApiClient, id: &str, quality: AudioQuality, mut source: Source, file: &Download) -> Result<u32, CoreError> {
    let mut tries = 3;
    while !file.is_complete() {
        let at = file.received();
        match range(api, &source, at, if at == 0 { FIRST } else { CHUNK }).await {
            Ok(bytes) => {
                file.push(&bytes);
                tries = 3
            }
            Err(e) if tries == 0 => return Err(e),
            Err(_) => {
                tries -= 1;
                tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                // The rest must come from the same file, or its parts do not fit together.
                if let Ok(next) = resolve(api, id, quality).await {
                    if (next.len, next.format) == (source.len, source.format) {
                        source = next
                    }
                }
            }
        }
    }
    Ok(source.format)
}

/// Starts to load a track and returns with its beginning. The rest arrives while it plays and
/// is then kept in the cache.
pub async fn open(api: &ApiClient, uri: &str, cache: &AudioCache) -> Result<(u32, Arc<Download>), CoreError> {
    let id = uri.strip_prefix("wavly:track:").ok_or_else(|| CoreError::Unplayable("not a track of YouTube Music".into()))?;
    let quality = audio_quality();
    let source = resolve(api, id, quality).await?;
    let (format, file) = (source.format, Download::new(source.len));
    let (api, id, uri, cache, out) = (api.clone(), id.to_owned(), uri.to_owned(), cache.clone(), file.clone());
    tokio::spawn(async move {
        match fetch(&api, &id, quality, source, &file).await {
            Ok(format) => {
                let _ = tokio::task::spawn_blocking(move || file.whole(|data| cache.put(&uri, format, data))).await;
            }
            Err(e) => file.fail(e.to_string()),
        }
    });
    Ok((format, out))
}

/// The whole file, for downloads and to have the next song ready.
pub async fn load(api: &ApiClient, uri: &str) -> Result<(u32, Vec<u8>), CoreError> {
    let id = uri.strip_prefix("wavly:track:").ok_or_else(|| CoreError::Unplayable("not a track of YouTube Music".into()))?;
    let quality = audio_quality();
    let source = resolve(api, id, quality).await?;
    let file = Download::new(source.len);
    let format = fetch(api, id, quality, source, &file).await?;
    Ok((format, file.whole(<[u8]>::to_vec).unwrap_or_default()))
}

/// Opens the decoder of a file that is still arriving. Blocks until its beginning is here.
pub fn decoder(file: &Arc<Download>) -> Result<StreamDecoder, String> {
    StreamDecoder::arriving(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_aac_only() {
        let f = |itag: u64, mime: &str, rate: u64, url: bool| {
            let mut f = json!({"itag": itag, "mimeType": mime, "bitrate": rate, "contentLength": "10"});
            if url { f["url"] = "https://x".into() }
            f
        };
        let v = json!({"streamingData": {"adaptiveFormats": [
            f(251, "audio/webm; codecs=\"opus\"", 160, true), f(141, "audio/mp4", 256, false),
            f(139, "audio/mp4", 48, true), f(140, "audio/mp4", 130, true), f(137, "video/mp4", 4000, true)]}});
        assert_eq!(pick(&v, AudioQuality::High).unwrap().format, 140);
        assert_eq!(pick(&v, AudioQuality::Low).unwrap().format, 139);
        assert!(pick(&json!({"playabilityStatus": {"status": "LOGIN_REQUIRED"}}), AudioQuality::High).is_none());
    }

    /// Talks to YouTube: `cargo test -p wavly-core -- --ignored`.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "needs the network"]
    async fn a_song_starts_early_and_is_whole_in_the_end() {
        let dir = tempfile::tempdir().unwrap();
        let api = ApiClient::with_library(Arc::new(crate::library::Library::open(&dir.path().join("l.json"), None)));
        let cache = AudioCache::new(dir.path(), 1 << 30);
        let uri = "wavly:track:lYBUbBu4W08";
        let started = std::time::Instant::now();
        let (format, file) = open(&api, uri, &cache).await.unwrap();
        let f = file.clone();
        let first = tokio::task::spawn_blocking(move || decoder(&f).map(|d| d.sample_rate())).await.unwrap().unwrap();
        println!("first sound after {:?}, {} bytes here", started.elapsed(), file.received());
        assert_eq!((format, first), (140, 44_100));
        tokio::task::spawn_blocking(move || file.wait_complete()).await.unwrap().unwrap();
        println!("whole after {:?}", started.elapsed());
        for _ in 0..50 {
            if cache.open(uri).is_some() { break }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        let (_, saved) = cache.open(uri).unwrap();
        let sound = tokio::task::spawn_blocking(move || {
            // Every second of the song is there, and it is not silence.
            let bytes = { use std::io::Read; let mut b = Vec::new(); let mut s = saved; s.read_to_end(&mut b).unwrap(); b };
            wavly_audio::decode_file_bytes(bytes, "m4a").unwrap()
        }).await.unwrap();
        assert!((sound.duration_ms() as i64 - 213_000).abs() < 3_000, "{}", sound.duration_ms());
        assert!(sound.samples.iter().any(|s| s.abs() > 0.1));
    }
}
