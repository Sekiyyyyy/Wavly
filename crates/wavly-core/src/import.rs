//! Playlists of other services: what a link points to, what is in it, and the same songs on
//! YouTube Music. Only public pages are read, nobody has to sign in. From `playlistImporter.ts`.

use crate::catalog::{load_playlist, search_songs, Track};
use crate::client::ApiClient;
use crate::error::CoreError;
use crate::matching::{best, Wanted};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// YouTube takes a few hundred searches in a few minutes for a robot, and then answers none for a
/// while. So this is slower than it could be.
const AT_ONCE: usize = 2;
const PAUSE: Duration = Duration::from_millis(250);
/// Spotify's own web player asks for longer playlists under this name.
const SPOTIFY_QUERY: &str = "19ff1327c29e99c208c86d7a9d8f1929cfdf3d3202a0ff4253c821f1901aa94d";

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Spotify { album: bool, id: String },
    Deezer { album: bool, id: String },
    YouTube(String),
    AppleMusic(String),
    SoundCloud(String),
}

impl Source {
    /// The playlist or album a link points to.
    pub fn of(input: &str) -> Option<Self> {
        let input = input.trim();
        let spotify = |kind: &str, id: &str| {
            let id = id.split('?').next().unwrap_or_default();
            let ok = id.len() == 22 && id.bytes().all(|b| b.is_ascii_alphanumeric()) && matches!(kind, "playlist" | "album");
            ok.then(|| Self::Spotify { album: kind == "album", id: id.into() })
        };
        if let Some((kind, id)) = input.strip_prefix("spotify:").and_then(|r| r.split_once(':')) {
            return spotify(kind, id);
        }
        let url = reqwest::Url::parse(input).ok().filter(|u| matches!(u.scheme(), "http" | "https"))?;
        let path: Vec<&str> = url.path_segments()?.filter(|s| !s.is_empty()).collect();
        let of = |host: &str| url.host_str().is_some_and(|h| h == host || h.strip_suffix(host).is_some_and(|h| h.ends_with('.')));
        let page = || { let mut u = url.clone(); let _ = u.set_scheme("https"); u.set_query(None); u.set_fragment(None); String::from(u) };
        let after = |kind: &str| path.iter().position(|s| *s == kind).and_then(|i| path.get(i + 1)).copied();
        let either = |make: &dyn Fn(&str, &str) -> Option<Self>| ["playlist", "album"].iter().find_map(|kind| make(kind, after(kind)?));
        if of("spotify.com") {
            either(&spotify)
        } else if of("deezer.com") {
            either(&|kind, id| (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).then(|| Self::Deezer { album: kind == "album", id: id.into() }))
        } else if of("youtube.com") {
            let id = url.query_pairs().find(|q| q.0 == "list")?.1.trim().to_owned();
            (id.len() >= 8 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))).then_some(Self::YouTube(id))
        } else if url.host_str() == Some("music.apple.com") {
            path.iter().any(|s| matches!(*s, "playlist" | "album")).then(|| Self::AppleMusic(page()))
        } else if of("soundcloud.com") {
            (path.len() >= 3 && path.contains(&"sets")).then(|| Self::SoundCloud(page()))
        } else {
            None
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::Spotify { .. } => "Spotify",
            Self::Deezer { .. } => "Deezer",
            Self::YouTube(_) => "YouTube Music",
            Self::AppleMusic(_) => "Apple Music",
            Self::SoundCloud(_) => "SoundCloud",
        }
    }
}

/// What a link or a file has in it.
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub name: String,
    pub cover: Option<String>,
    /// Songs that are on YouTube Music already.
    pub ready: Vec<Track>,
    /// Songs to look for there.
    pub wanted: Vec<Wanted>,
    /// Songs the page only gives a number for.
    pub unread: usize,
}

#[derive(Debug, PartialEq)]
pub enum Trouble {
    /// Private, deleted, or not what the link says.
    Closed,
    /// It is there, but no song in it can be read.
    Empty,
    /// The service did not answer.
    Offline,
}
impl From<CoreError> for Trouble {
    fn from(e: CoreError) -> Self {
        match e {
            CoreError::Status { status: 400..=499, .. } => Self::Closed,
            _ => Self::Offline,
        }
    }
}

fn string(v: &Value) -> String {
    v.as_str().unwrap_or_default().trim().to_owned()
}
/// The text of the page between two marks.
fn between<'a>(page: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let rest = &page[page.find(start)? + start.len()..];
    Some(&rest[..rest.find(end)?])
}
async fn page(api: &ApiClient, url: &str) -> Result<String, Trouble> {
    Ok(String::from_utf8_lossy(&api.get_public_bytes(url).await?).into_owned())
}
async fn answer(api: &ApiClient, url: &str) -> Result<Value, Trouble> {
    serde_json::from_slice(&api.get_public_bytes(url).await?).map_err(|_| Trouble::Offline)
}

pub async fn read(api: &ApiClient, source: &Source) -> Result<Found, Trouble> {
    let mut found = match source {
        Source::Spotify { album, id } => spotify(api, *album, id).await?,
        Source::Deezer { album, id } => deezer(api, *album, id).await?,
        Source::YouTube(id) => {
            let list = load_playlist(api, &format!("wavly:playlist:VL{}", id.trim_start_matches("VL"))).await?;
            Found { name: list.title, ready: list.tracks, ..Default::default() }
        }
        Source::AppleMusic(url) => apple(&page(api, url).await?).ok_or(Trouble::Closed)?,
        Source::SoundCloud(url) => soundcloud(&page(api, url).await?).ok_or(Trouble::Closed)?,
    };
    if found.ready.is_empty() && found.wanted.is_empty() {
        return Err(Trouble::Empty);
    }
    if found.name.is_empty() {
        found.name = source.name().into()
    }
    Ok(found)
}

async fn spotify(api: &ApiClient, album: bool, id: &str) -> Result<Found, Trouble> {
    let kind = if album { "album" } else { "playlist" };
    let html = page(api, &format!("https://open.spotify.com/embed/{kind}/{id}")).await?;
    let data: Value = between(&html, "<script id=\"__NEXT_DATA__\" type=\"application/json\">", "</script>").and_then(|s| serde_json::from_str(s).ok()).ok_or(Trouble::Closed)?;
    let mut found = spotify_page(&data).ok_or(Trouble::Closed)?;
    // The page ends at a hundred. The rest is behind the pass it gives to everybody.
    let pass = data.pointer("/props/pageProps/state/settings/session/accessToken").and_then(Value::as_str);
    if let (false, 100.., Some(pass)) = (album, found.wanted.len(), pass) {
        for _ in 0..20 {
            let Some((more, total)) = spotify_rest(api, id, pass, found.wanted.len()).await else { break };
            let end = more.is_empty() || found.wanted.len() + more.len() >= total;
            found.wanted.extend(more);
            if end { break }
        }
    }
    Ok(found)
}
fn spotify_page(data: &Value) -> Option<Found> {
    let entity = data.pointer("/props/pageProps/state/data/entity").filter(|e| e.is_object())?;
    let song = |t: &Value| Wanted { title: string(&t["title"]), artist: string(&t["subtitle"]).replace('\u{a0}', " "), duration_ms: t["duration"].as_u64().unwrap_or(0), ..Default::default() };
    let cover = entity.pointer("/coverArt/sources/0/url").or_else(|| entity.pointer("/visualIdentity/image/0/url")).and_then(Value::as_str);
    Some(Found {
        name: string(if entity["name"].is_string() { &entity["name"] } else { &entity["title"] }),
        cover: cover.map(str::to_owned),
        wanted: entity["trackList"].as_array()?.iter().map(song).filter(|w| !w.title.is_empty()).collect(),
        ..Default::default()
    })
}
async fn spotify_rest(api: &ApiClient, id: &str, pass: &str, from: usize) -> Option<(Vec<Wanted>, usize)> {
    let query = [
        ("operationName", "fetchPlaylist".to_owned()),
        ("variables", json!({ "uri": format!("spotify:playlist:{id}"), "offset": from, "limit": 100, "enableWatchFeedEntrypoint": false }).to_string()),
        ("extensions", json!({ "persistedQuery": { "version": 1, "sha256Hash": SPOTIFY_QUERY } }).to_string()),
    ];
    let request = api.http().get("https://api-partner.spotify.com/pathfinder/v1/query").query(&query).bearer_auth(pass).header("App-platform", "WebPlayer");
    let v: Value = serde_json::from_slice(&request.timeout(Duration::from_secs(15)).send().await.ok()?.error_for_status().ok()?.bytes().await.ok()?).ok()?;
    let content = v.pointer("/data/playlistV2/content")?;
    let song = |i: &Value| {
        let d = i.pointer("/itemV2/data")?;
        let artists: Vec<String> = d.pointer("/artists/items")?.as_array()?.iter().map(|a| string(&a["profile"]["name"])).collect();
        let length = d.pointer("/trackDuration/totalMilliseconds").or_else(|| d.pointer("/duration/totalMilliseconds")).and_then(Value::as_u64).unwrap_or(0);
        Some(Wanted { title: string(&d["name"]), artist: artists.join(", "), album: string(&d["albumOfTrack"]["name"]), duration_ms: length }).filter(|w| !w.title.is_empty())
    };
    Some((content["items"].as_array()?.iter().filter_map(song).collect(), content["totalCount"].as_u64()? as usize))
}

async fn deezer(api: &ApiClient, album: bool, id: &str) -> Result<Found, Trouble> {
    const HOST: &str = "https://api.deezer.com/";
    let v = answer(api, &format!("{HOST}{}/{id}", if album { "album" } else { "playlist" })).await?;
    if v["error"].is_object() {
        return Err(Trouble::Closed);
    }
    let songs = |list: &Value| -> Vec<Wanted> {
        let song = |t: &Value| Wanted { title: string(&t["title"]), artist: string(&t["artist"]["name"]), album: string(&t["album"]["title"]), duration_ms: t["duration"].as_u64().unwrap_or(0) * 1000 };
        list["data"].as_array().map(|l| l.iter().map(song).filter(|w| !w.title.is_empty()).collect()).unwrap_or_default()
    };
    let cover = ["picture_big", "cover_big"].iter().find_map(|k| v[*k].as_str()).map(str::to_owned);
    let mut found = Found { name: string(&v["title"]), cover, wanted: songs(&v["tracks"]), ..Default::default() };
    let total = v["nb_tracks"].as_u64().unwrap_or(0) as usize;
    while !album && found.wanted.len() < total && found.wanted.len() < 5000 {
        let more = answer(api, &format!("{HOST}playlist/{id}/tracks?limit=100&index={}", found.wanted.len())).await.map(|v| songs(&v)).unwrap_or_default();
        if more.is_empty() { break }
        found.wanted.extend(more)
    }
    Ok(found)
}

fn apple(html: &str) -> Option<Found> {
    let title = between(html, "<title>", "</title>").unwrap_or_default().replace(['\u{200e}', '\u{200f}'], "");
    let title = unescape(&title);
    let name = title.strip_suffix(" - Apple Music").or_else(|| title.strip_suffix(" on Apple Music")).unwrap_or(&title);
    let name = name.strip_suffix(" - Playlist").or_else(|| name.strip_suffix(" - Album")).unwrap_or(name).trim().to_owned();
    let data: Value = serde_json::from_str(between(html, "<script type=\"application/json\" id=\"serialized-server-data\">", "</script>")?).ok()?;
    fn walk(v: &Value, seen: &mut HashSet<(String, String)>, out: &mut Vec<Wanted>) {
        match v {
            Value::Array(list) => list.iter().for_each(|v| walk(v, seen, out)),
            Value::Object(o) => {
                let get = |k: &str| o.get(k).and_then(Value::as_str).unwrap_or_default().trim().to_owned();
                let (title, artist) = (get("title"), get("artistName"));
                let song = o.contains_key("duration") || o.contains_key("trackNumber") || v.pointer("/contentDescriptor/kind").is_some_and(|k| k == "song");
                if song && !title.is_empty() && !artist.is_empty() && seen.insert((title.to_lowercase(), artist.to_lowercase())) {
                    out.push(Wanted { title, artist, duration_ms: o.get("duration").and_then(Value::as_u64).unwrap_or(0), ..Default::default() })
                }
                o.values().for_each(|v| walk(v, seen, out))
            }
            _ => {}
        }
    }
    let mut wanted = Vec::new();
    walk(&data, &mut HashSet::new(), &mut wanted);
    Some(Found { name, wanted, ..Default::default() })
}
pub(crate) fn unescape(s: &str) -> String {
    s.replace("&#39;", "'").replace("&#x27;", "'").replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

fn soundcloud(html: &str) -> Option<Found> {
    let data: Value = serde_json::from_str(between(html, "window.__sc_hydration = ", ";</script>")?).ok()?;
    let list = data.as_array()?.iter().find(|x| matches!(x["hydratable"].as_str(), Some("playlist" | "systemPlaylist")))?["data"].clone();
    let songs = list["tracks"].as_array()?;
    // The page knows the names of the first few only.
    let wanted: Vec<Wanted> = songs
        .iter()
        .filter_map(|t| {
            // Labels upload as "Artist - Title". Without that, who uploaded it is the best guess.
            let mut w = line(t["title"].as_str()?)?;
            if w.artist.is_empty() { w.artist = string(&t["user"]["username"]) }
            Some(Wanted { duration_ms: t["duration"].as_u64().unwrap_or(0), ..w })
        })
        .collect();
    Some(Found { name: string(&list["title"]), unread: songs.len() - wanted.len(), wanted, ..Default::default() })
}

/// A list saved by another app: CSV as of Exportify, TuneMyMusic or Soundiiz, M3U, or a line
/// "Artist - Title" for each song.
pub fn read_file(file: &str, content: &str) -> Found {
    let (stem, kind) = file.rsplit_once('.').unwrap_or((file, ""));
    let name = stem.split(['_', '-', ' ']).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let content = content.trim_start_matches('\u{feff}');
    let lines = || content.lines().map(str::trim);
    let wanted = if lines().any(|l| l.starts_with("#EXTINF:")) {
        lines()
            .filter_map(|l| l.strip_prefix("#EXTINF:")?.split_once(','))
            .filter_map(|(secs, song)| {
                let secs = secs.split_whitespace().next().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0).max(0) as u64;
                Some(Wanted { duration_ms: secs * 1000, ..line(song)? })
            })
            .collect()
    } else if kind.eq_ignore_ascii_case("csv") {
        table(content)
    } else {
        lines().filter(|l| !l.starts_with('#')).filter_map(line).collect()
    };
    Found { name, wanted, ..Default::default() }
}
/// "12. Artist - Title"
fn line(s: &str) -> Option<Wanted> {
    let s = s.trim();
    let digits = s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let s = s[digits..].strip_prefix(['.', ')']).filter(|_| digits > 0).unwrap_or(s).trim();
    let (artist, title) = [" - ", " – ", " — "].iter().find_map(|d| s.split_once(d)).unwrap_or(("", s));
    (!title.trim().is_empty()).then(|| Wanted { title: title.trim().into(), artist: artist.trim().into(), ..Default::default() })
}
fn table(content: &str) -> Vec<Wanted> {
    let rows = csv(content);
    let Some((head, rows)) = rows.split_first() else { return Vec::new() };
    let head: Vec<String> = head.iter().map(|h| h.trim().to_lowercase()).collect();
    let column = |names: &[&str]| head.iter().position(|h| names.contains(&h.as_str()));
    let title = column(&["track name", "track", "title", "song", "name"]).unwrap_or(0);
    let artist = column(&["artist name(s)", "artist name", "artists", "artist", "author"]).unwrap_or(1);
    let album = column(&["album name", "album"]);
    let length = column(&["track duration (ms)", "duration (ms)"]);
    let cell = |row: &[String], n: usize| row.get(n).map(|c| c.trim().to_owned()).unwrap_or_default();
    let song = |row: &Vec<String>| Wanted {
        title: cell(row, title),
        artist: cell(row, artist).replace(';', ", "),
        album: album.map(|n| cell(row, n)).unwrap_or_default(),
        duration_ms: length.and_then(|n| cell(row, n).parse().ok()).unwrap_or(0),
    };
    rows.iter().map(song).filter(|w| !w.title.is_empty()).collect()
}
/// Cells may be quoted, and quotes in them are doubled.
fn csv(text: &str) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => cell.extend(chars.next()),
            '"' => quoted = !quoted,
            ',' if !quoted => row.push(std::mem::take(&mut cell)),
            '\n' | '\r' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row))
            }
            c => cell.push(c),
        }
    }
    row.push(cell);
    rows.push(row);
    rows.retain(|r: &Vec<String>| r.iter().any(|c| !c.trim().is_empty()));
    rows
}

/// What came of looking for songs.
#[derive(Debug, Default)]
pub struct Searched {
    pub tracks: Vec<Track>,
    /// Not on YouTube Music.
    pub missing: Vec<Wanted>,
    /// Not looked for: YouTube, or the line, gave up before.
    pub rest: Vec<Wanted>,
}

/// Looks for the songs on YouTube Music, in their order. `progress` hears how many are done.
pub async fn search(api: &ApiClient, wanted: Vec<Wanted>, progress: impl Fn(usize, usize) + Send + Sync + 'static) -> Searched {
    let api = api.clone();
    let ask = move |query: String| {
        let api = api.clone();
        async move { search_songs(&api, &query).await }
    };
    search_with(wanted, ask, PAUSE, progress).await
}
async fn search_with<A, F>(wanted: Vec<Wanted>, ask: A, pause: Duration, progress: impl Fn(usize, usize) + Send + Sync + 'static) -> Searched
where
    A: Fn(String) -> F + Send + Sync + 'static,
    F: std::future::Future<Output = Result<Vec<Track>, CoreError>> + Send,
{
    let shared = Arc::new((wanted, ask, progress, AtomicUsize::new(0), AtomicUsize::new(0)));
    let mut workers = tokio::task::JoinSet::new();
    for _ in 0..AT_ONCE {
        let shared = shared.clone();
        workers.spawn(async move {
            let (wanted, ask, progress, next, done) = &*shared;
            let mut out = Vec::new();
            loop {
                let n = next.fetch_add(1, Ordering::Relaxed);
                let Some(w) = wanted.get(n) else { return out };
                let query = format!("{} {}", w.title, w.artist).trim().to_owned();
                let mut answers = ask(query.clone()).await;
                if answers.as_ref().is_err_and(|e| !e.refused()) {
                    tokio::time::sleep(pause * 8).await;
                    answers = ask(query).await
                }
                let Ok(answers) = answers else {
                    // Nobody goes on after this.
                    next.store(wanted.len(), Ordering::Relaxed);
                    return out;
                };
                out.push((n, best(answers, w)));
                progress(done.fetch_add(1, Ordering::Relaxed) + 1, wanted.len());
                tokio::time::sleep(pause).await
            }
        });
    }
    let mut all = std::collections::BTreeMap::new();
    while let Some(part) = workers.join_next().await {
        all.extend(part.unwrap_or_default())
    }
    let (mut seen, mut out) = (HashSet::new(), Searched::default());
    for (n, w) in shared.0.iter().enumerate() {
        match all.remove(&n) {
            Some(Some(t)) if seen.insert(t.uri.clone()) => out.tracks.push(t),
            Some(Some(_)) => {}
            Some(None) => out.missing.push(w.clone()),
            None => out.rest.push(w.clone()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_are_told_apart() {
        let id = "37i9dQZF1DXcBWIGoYBM5M";
        let spotify = |album| Some(Source::Spotify { album, id: id.into() });
        assert_eq!(Source::of(&format!("https://open.spotify.com/playlist/{id}?si=abc")), spotify(false));
        assert_eq!(Source::of(&format!(" https://open.spotify.com/intl-id/album/{id} ")), spotify(true));
        assert_eq!(Source::of(&format!("spotify:playlist:{id}")), spotify(false));
        assert_eq!(Source::of("https://www.deezer.com/id/playlist/3155776842"), Some(Source::Deezer { album: false, id: "3155776842".into() }));
        assert_eq!(Source::of("https://music.youtube.com/playlist?list=PL1234567890abcdef&si=x"), Some(Source::YouTube("PL1234567890abcdef".into())));
        assert_eq!(Source::of("http://music.apple.com/us/playlist/todays-hits/pl.f4d1?l=id"), Some(Source::AppleMusic("https://music.apple.com/us/playlist/todays-hits/pl.f4d1".into())));
        assert_eq!(Source::of("https://soundcloud.com/artist/sets/chill-mix").unwrap().name(), "SoundCloud");
        for no in ["https://example.com/music", "not a url", "", "https://open.spotify.com/track/37i9dQZF1DXcBWIGoYBM5M", "https://evilspotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M", "file:///playlist/1", "https://www.deezer.com/playlist/../x"] {
            assert_eq!(Source::of(no), None, "{no}")
        }
    }

    #[test]
    fn files_of_other_apps_are_read() {
        let csv = "\u{feff}Track Name,Artist Name(s),Album Name,Track Duration (ms)\r\n\"Yellow\",\"Coldplay\",\"Parachutes\",266000\r\n\"Say \"\"Hi\"\", now\",\"A;B\",,\r\n\r\n";
        let found = read_file("my_chill_mix.csv", csv);
        assert_eq!(found.name, "my chill mix");
        assert_eq!(found.wanted[0], Wanted { title: "Yellow".into(), artist: "Coldplay".into(), album: "Parachutes".into(), duration_ms: 266_000 });
        assert_eq!((found.wanted.len(), found.wanted[1].title.as_str(), found.wanted[1].artist.as_str()), (2, "Say \"Hi\", now", "A, B"));
        let m3u = read_file("favorites.m3u8", "#EXTM3U\n#EXTINF:266,Coldplay - Yellow\n/music/yellow.mp3\n#EXTINF:-1 tvg=\"x\",Tulus - Monokrom");
        assert_eq!(m3u.wanted.iter().map(|w| (w.title.as_str(), w.artist.as_str(), w.duration_ms)).collect::<Vec<_>>(), [("Yellow", "Coldplay", 266_000), ("Monokrom", "Tulus", 0)]);
        let text = read_file("list.txt", "# mine\n1. Coldplay – Yellow\n\n99 Luftballons\n");
        assert_eq!(text.wanted.iter().map(|w| w.title.as_str()).collect::<Vec<_>>(), ["Yellow", "99 Luftballons"]);
        assert!(read_file("empty.csv", "").wanted.is_empty());
    }

    #[test]
    fn pages_that_changed_are_an_error_not_a_crash() {
        assert!(apple("<title>x</title>").is_none() && soundcloud("").is_none() && spotify_page(&json!({})).is_none());
        let some = soundcloud(r#"<script>window.__sc_hydration = [{"hydratable":"playlist","data":{"title":"Mix","tracks":[{"title":"A","user":{"username":"B"},"duration":5},{"title":"C - D","user":{"username":"B"}},{"id":2}]}}];</script>"#).unwrap();
        assert_eq!((some.name.as_str(), some.unread), ("Mix", 1));
        assert_eq!(some.wanted.iter().map(|w| (w.artist.as_str(), w.title.as_str())).collect::<Vec<_>>(), [("B", "A"), ("C", "D")]);
    }

    fn api() -> (tempfile::TempDir, ApiClient) {
        let dir = tempfile::tempdir().unwrap();
        let api = ApiClient::with_library(Arc::new(crate::library::Library::open(&dir.path().join("l.json"), None)));
        (dir, api)
    }

    #[tokio::test]
    async fn a_refusal_ends_the_search_and_loses_nothing() {
        let list = |n: usize| (0..n).map(|i| Wanted { title: format!("Song {i}"), ..Default::default() }).collect::<Vec<_>>();
        let asked = Arc::new(AtomicUsize::new(0));
        let ask = |stop: usize, status: u16| {
            let asked = asked.clone();
            asked.store(0, Ordering::Relaxed);
            move |query: String| {
                let n = asked.fetch_add(1, Ordering::Relaxed);
                async move {
                    if n >= stop { return Err(CoreError::Status { status, body: "<html><title>Sorry...</title>".into() }) }
                    Ok(vec![Track { uri: query.clone(), title: query, ..Default::default() }])
                }
            }
        };
        let all = search_with(list(30), ask(99, 0), Duration::ZERO, |_, _| {}).await;
        assert_eq!(all.tracks.iter().map(|t| t.title.clone()).collect::<Vec<_>>(), (0..30).map(|i| format!("Song {i}")).collect::<Vec<_>>());
        let some = search_with(list(30), ask(10, 403), Duration::ZERO, |_, _| {}).await;
        assert_eq!((some.tracks.len(), some.missing.len(), some.rest.len()), (10, 0, 20));
        assert!(asked.load(Ordering::Relaxed) <= 10 + AT_ONCE, "it stops asking");
        // Another error is tried once more.
        search_with(list(1), ask(0, 500), Duration::ZERO, |_, _| {}).await;
        assert_eq!(asked.load(Ordering::Relaxed), 2)
    }

    /// Asks the services: `cargo test -p wavly-core -- --ignored`.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "needs the network"]
    async fn every_service_gives_its_songs() {
        let (_dir, api) = api();
        let some = crate::catalog::load_search(&api, "tulus").await.unwrap().playlists.remove(0).uri;
        let youtube = format!("https://music.youtube.com/playlist?list={}", some.rsplit(':').next().unwrap().trim_start_matches("VL"));
        let read = |url: &str| { let (api, url) = (api.clone(), url.to_owned()); async move { let found = read(&api, &Source::of(&url).unwrap()).await; (url, found) } };
        let (a, b, c, d, e, f) = tokio::join!(
            read("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M"),
            read("https://www.deezer.com/playlist/3155776842"),
            read("https://music.apple.com/us/playlist/todays-hits/pl.f4d106fed2bd41149aaacabb233eb5eb"),
            read("https://soundcloud.com/monstercat/sets/monstercat-instinct-vol-1"),
            read(&youtube),
            // More than the page of it shows.
            read("https://open.spotify.com/playlist/37i9dQZF1DX4UtSsGT1Sbe"),
        );
        for (url, found) in [a, b, c, d, e, f] {
            let found = found.unwrap_or_else(|e| panic!("{url}: {e:?}"));
            println!("{url}: {} | {} wanted, {} ready, {} unread | {:?}", found.name, found.wanted.len(), found.ready.len(), found.unread, found.wanted.first());
            assert!(!found.name.is_empty() && found.wanted.len() + found.ready.len() >= 5)
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "needs the network"]
    async fn songs_are_found_again() {
        let (_dir, api) = api();
        let list = "Tulus - Monokrom\nColdplay - Yellow\nHindia - Evaluasi\nSZA - Kill Bill\nNobody At All Xyzzy - Qwertyuiop Nonexistent Zzz";
        let Searched { tracks, missing, .. } = search(&api, read_file("x.txt", list).wanted, |_, _| {}).await;
        println!("{:?}\n{missing:?}", tracks.iter().map(|t| (&t.title, &t.artist_names)).collect::<Vec<_>>());
        assert_eq!(tracks.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Monokrom", "Yellow", "Evaluasi", "Kill Bill"]);
        assert_eq!(missing.len(), 1)
    }
}
