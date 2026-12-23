//! Synced lyrics. The sources of the web version, asked together and taken in the order the
//! listener put them in. Genius is left out: it turns away everything that is not a browser.

use crate::catalog::{all, first, load_track, lyrics_tab, text, Track};
use crate::client::{ApiClient, Identity};
use crate::error::CoreError;
use crate::matching::{exact, Wanted};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Source {
    LrcRed,
    Bini,
    BetterLyrics,
    Portato,
    LyricsPlus,
    Unison,
    Captions,
    YouTube,
    KuGou,
    Lrclib,
}
impl Source {
    /// In the order they are asked in, unless the listener has another one.
    pub const ALL: [Self; 10] =
        [Self::LrcRed, Self::Bini, Self::BetterLyrics, Self::Portato, Self::LyricsPlus, Self::Unison, Self::Captions, Self::YouTube, Self::KuGou, Self::Lrclib];
    pub fn name(self) -> &'static str {
        match self {
            Self::LrcRed => "lrc.red",
            Self::Bini => "BiniLyrics",
            Self::BetterLyrics => "BetterLyrics",
            Self::Portato => "BetterLyrics Portato",
            Self::LyricsPlus => "LyricsPlus",
            Self::Unison => "Unison",
            Self::Captions => "YouTube captions",
            Self::YouTube => "YouTube Music",
            Self::KuGou => "KuGou",
            Self::Lrclib => "LRCLIB",
        }
    }
    pub fn detail(self) -> &'static str {
        match self {
            Self::LrcRed => "Apple timings by recording, word by word",
            Self::Bini => "The same Apple timings, matched on the recording itself",
            Self::BetterLyrics => "Apple Music timings, word by word",
            Self::Portato => "QQ Music karaoke timings",
            Self::LyricsPlus => "Word by word, on community mirrors",
            Self::Unison => "Contributed by listeners",
            Self::Captions => "Timed captions of the video itself",
            Self::YouTube => "The Lyrics tab of the song, line by line",
            Self::KuGou => "Line by line, strong outside the English catalogue",
            Self::Lrclib => "Line by line, and always up",
        }
    }
}

/// Which sources to ask, and what to take.
#[derive(Clone, Debug)]
pub struct Want {
    pub sources: Vec<Source>,
    /// A later source with the time of every word beats an earlier one with lines only.
    pub words_first: bool,
}
impl Default for Want {
    fn default() -> Self {
        Self { sources: Source::ALL.into(), words_first: true }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LyricLine {
    pub start_ms: u64,
    pub end_ms: Option<u64>,
    pub words: String,
    pub syllables: Vec<Syllable>,
    pub translation: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Syllable {
    /// Byte offset in LyricLine::words, matching the text shaper.
    pub start: usize,
    pub start_ms: u64,
    pub end_ms: Option<u64>,
}

#[derive(Clone, Debug, Default)]
pub struct Lyrics {
    pub sync_type: String,
    pub lines: Vec<LyricLine>,
    pub source: Option<Source>,
    pub is_rtl: bool,
}

impl Lyrics {
    fn new(source: Source, mut lines: Vec<LyricLine>) -> Option<Self> {
        // KuGou and QQ Music write "pure music, please enjoy" where nobody sings.
        let notice = |l: &LyricLine| l.words.contains("纯音乐");
        lines.iter().any(|l| !l.words.trim().is_empty() && !notice(l)).then_some(())?;
        lines.sort_by_key(|l| l.start_ms);
        let sync_type = if lines.iter().any(|l| !l.syllables.is_empty()) {
            "SYLLABLE_SYNCED"
        } else if lines.iter().any(|l| l.start_ms > 0) {
            "LINE_SYNCED"
        } else {
            "UNSYNCED"
        };
        // Hebrew, Arabic and the scripts between them.
        let is_rtl = lines.iter().flat_map(|l| l.words.chars()).find(|c| c.is_alphabetic()).is_some_and(|c| matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fefc}'));
        Some(Self { sync_type: sync_type.into(), lines, source: Some(source), is_rtl })
    }
    fn by_word(&self) -> bool {
        self.sync_type == "SYLLABLE_SYNCED"
    }
}

/// Puts a line together from parts with times of their own.
#[derive(Default)]
struct Sung {
    line: LyricLine,
    until: u64,
}
impl Sung {
    fn part(&mut self, text: &str, from: u64, to: Option<u64>) {
        let word = text.trim_start();
        // Spaces belong to the word before.
        self.line.words.push_str(&text[..text.len() - word.len()]);
        if !word.is_empty() && self.line.syllables.last().is_none_or(|s| s.start_ms < from) {
            self.line.syllables.push(Syllable { start: self.line.words.len(), start_ms: from, end_ms: to.filter(|t| *t > from) });
        }
        self.line.words.push_str(word);
        self.until = self.until.max(to.unwrap_or(0));
    }
    fn end(mut self, from: u64, to: Option<u64>) -> LyricLine {
        let blank = self.line.words.len() - self.line.words.trim_start().len();
        self.line.words = self.line.words.trim().into();
        for s in &mut self.line.syllables {
            s.start = s.start.saturating_sub(blank)
        }
        self.line.start_ms = self.line.syllables.first().map_or(from, |s| s.start_ms.min(from));
        self.line.end_ms = to.or(Some(self.until)).filter(|t| *t > self.line.start_ms);
        self.line
    }
}

/// "12.34s", "1:02.5" or "01:02:03.4".
fn time(s: &str) -> Option<u64> {
    let secs = s.trim().trim_end_matches('s').split(':').try_fold(0., |sum, p| Some(sum * 60. + p.parse::<f64>().ok()?))?;
    (secs >= 0.).then_some((secs * 1000.).round() as u64)
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    while let Some(i) = rest.find(name) {
        let (before, after) = (rest[..i].chars().next_back(), &rest[i + name.len()..]);
        if before.is_some_and(char::is_whitespace) {
            if let Some(value) = after.strip_prefix('=') {
                let quote = value.chars().next().filter(|q| matches!(q, '"' | '\''))?;
                return value[1..].split(quote).next();
            }
        }
        rest = after;
    }
    None
}

fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.into();
    }
    [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&apos;", "'"), ("&#39;", "'"), ("&#x27;", "'"), ("&amp;", "&")]
        .iter()
        .fold(s.to_owned(), |s, (from, to)| s.replace(from, to))
}

/// Apple's TTML: a `p` per line, with a `span` per word if the words are timed. Background vocals,
/// translations and readings are spans with a role, and left out.
fn parse_ttml(ttml: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();
    let mut line: Option<(Sung, u64, Option<u64>)> = None;
    // Times of the spans that are open, and how deep a span with a role is.
    let mut spans: Vec<Option<(u64, Option<u64>)>> = Vec::new();
    let mut skipped: Option<usize> = None;
    let mut rest = ttml;
    while let Some(open) = rest.find('<') {
        let content = &rest[..open];
        if let (Some((sung, ..)), None) = (&mut line, skipped) {
            match spans.last() {
                Some(Some((from, to))) => sung.part(&unescape(content), *from, *to),
                // Line breaks between tags are layout, a space between two words is not.
                _ if content.trim().is_empty() => {
                    if !content.is_empty() && !content.contains('\n') { sung.line.words.push(' ') }
                }
                _ => sung.line.words.push_str(&unescape(content)),
            }
        }
        let Some(close) = rest[open..].find('>') else { break };
        let tag = &rest[open + 1..open + close];
        rest = &rest[open + close + 1..];
        let name = tag.trim_start_matches('/').split([' ', '/', '\n', '\t']).next().unwrap_or("");
        match (name.rsplit(':').next().unwrap_or(""), tag.starts_with('/'), tag.ends_with('/')) {
            ("p", false, false) => {
                let from = attribute(tag, "begin").and_then(time).unwrap_or(0);
                line = Some((Sung::default(), from, attribute(tag, "end").and_then(time)));
                (spans, skipped) = (Vec::new(), None)
            }
            ("p", true, _) => {
                if let Some((sung, from, to)) = line.take() {
                    let done = sung.end(from, to);
                    if !done.words.is_empty() { lines.push(done) }
                }
            }
            ("span", false, false) => {
                if skipped.is_none() && attribute(tag, "ttm:role").is_some() { skipped = Some(spans.len()) }
                spans.push(attribute(tag, "begin").and_then(time).map(|from| (from, attribute(tag, "end").and_then(time))))
            }
            ("span", true, _) => {
                spans.pop();
                if skipped == Some(spans.len()) { skipped = None }
            }
            _ => {}
        }
    }
    lines
}

/// `[mm:ss.xx] words`, with several times for a line that comes back.
fn parse_lrc(lrc: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();
    for raw in lrc.lines() {
        let (mut rest, mut times) = (raw.trim(), Vec::new());
        while let Some((stamp, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            let Some(at) = time(stamp) else { break };
            times.push(at);
            rest = after.trim_start()
        }
        // Some give each word its time as well: `<mm:ss.xx>word`.
        if let (Some((_, marked)), [at]) = (rest.split_once('<').filter(|r| r.1.split_once('>').is_some_and(|m| time(m.0).is_some())), &times[..]) {
            let mut sung = Sung::default();
            let parts: Vec<(u64, &str)> = marked.split('<').filter_map(|p| p.split_once('>').and_then(|(t, w)| Some((time(t)?, w)))).collect();
            for (n, (from, word)) in parts.iter().enumerate() {
                sung.part(word, *from, parts.get(n + 1).map(|p| p.0))
            }
            lines.push(sung.end(*at, None));
            continue;
        }
        lines.extend(times.into_iter().map(|start_ms| LyricLine { start_ms, words: rest.into(), ..Default::default() }))
    }
    lines.sort_by_key(|l| l.start_ms);
    lines
}

/// The karaoke files of QQ Music and NetEase: `[start,length]word(start,length)` or `(start,length,0)word`.
fn parse_karaoke(text: &str) -> Vec<LyricLine> {
    let text = match text.split_once("LyricContent=\"") {
        Some((_, rest)) => unescape(rest.split('"').next().unwrap_or_default()),
        None => text.to_owned(),
    };
    let numbers = |s: &str| -> Option<(u64, u64)> {
        let mut n = s.split(',').map(|n| n.trim().parse().ok());
        Some((n.next()??, n.next()??))
    };
    let mut lines = Vec::new();
    for raw in text.lines() {
        let Some(((from, long), body)) = raw.trim().strip_prefix('[').and_then(|r| r.split_once(']')).and_then(|(t, b)| Some((numbers(t)?, b))) else { continue };
        // Words, and the times between them. Brackets that hold no time are sung.
        let (mut marks, mut words, mut rest) = (Vec::new(), vec![String::new()], body);
        while let Some(open) = rest.find('(') {
            let close = rest[open..].find(')').map(|c| open + c);
            let mark = close.and_then(|c| Some((numbers(&rest[open + 1..c])?, c + 1)));
            let end = mark.map_or(open + 1, |m| m.1);
            words.last_mut().unwrap().push_str(&rest[..if mark.is_some() { open } else { end }]);
            if let Some((m, _)) = mark { marks.push(m); words.push(String::new()) }
            rest = &rest[end..]
        }
        words.last_mut().unwrap().push_str(rest);
        let before = words[0].trim().is_empty() && marks.len() > 1 && !words.last().unwrap().trim().is_empty();
        let mut sung = Sung::default();
        for (n, (at, length)) in marks.iter().enumerate() {
            sung.part(&words[n + before as usize], *at, Some(at + length))
        }
        let line = sung.end(from, Some(from + long));
        if !line.words.is_empty() { lines.push(line) }
    }
    lines
}

/// Whatever a source answers with, in one or two envelopes of JSON.
fn parse_any(body: &str) -> Vec<LyricLine> {
    fn open(v: &Value) -> Option<String> {
        match v {
            Value::String(s) => Some(serde_json::from_str::<Value>(s).ok().filter(Value::is_object).and_then(|v| open(&v)).unwrap_or_else(|| s.clone())),
            Value::Object(o) => ["ttml", "lyrics", "lrc", "syncedLyrics", "content", "plainLyrics", "data"].iter().find_map(|k| o.get(*k).and_then(open)),
            _ => None,
        }
    }
    let text = match serde_json::from_str::<Value>(body) { Ok(v) => open(&v).unwrap_or_default(), Err(_) => body.to_owned() };
    let text = if text.contains("&lt;tt") { unescape(&text) } else { text };
    if text.contains("<tt") {
        return parse_ttml(&text);
    }
    let karaoke = parse_karaoke(&text);
    if !karaoke.is_empty() { karaoke } else { parse_lrc(&text) }
}

fn parse_plus(v: &Value) -> Vec<LyricLine> {
    let ms = |v: &Value| v.as_f64().map(|t| t.max(0.) as u64);
    let one = |l: &Value| {
        let from = ms(&l["time"])?;
        let to = ms(&l["duration"]).filter(|d| *d > 0).map(|d| from + d);
        let mut sung = Sung::default();
        for s in l["syllabus"].as_array().into_iter().flatten() {
            let at = ms(&s["time"])?;
            sung.part(s["text"].as_str()?, at, ms(&s["duration"]).map(|d| at + d))
        }
        if sung.line.words.is_empty() { sung.line.words = l["text"].as_str()?.into() }
        Some(sung.end(from, to))
    };
    v["lyrics"].as_array().into_iter().flatten().filter_map(one).collect()
}

fn plain(text: &str) -> Vec<LyricLine> {
    text.lines().map(|l| LyricLine { words: l.trim().into(), ..Default::default() }).collect()
}

/// A title as databases know it, without "(feat. …)" and "(Official Video)".
fn clean(title: &str) -> String {
    const NOISE: [&str; 14] = ["feat", "ft.", "ft ", "featuring", "with ", "official", "music video", "video", "audio", "visuali", "lyric", "m/v", "mv", "hd"];
    let mut out = title.to_owned();
    let mut from = 0;
    while let Some(open) = out[from..].find(['(', '[']).map(|i| i + from) {
        let Some(close) = out[open..].find([')', ']']).map(|i| i + open) else { break };
        let inside = out[open + 1..close].trim_start().to_lowercase();
        if NOISE.iter().any(|n| inside.starts_with(n)) {
            out.replace_range(open..=close, "");
        } else {
            from = close + 1
        }
    }
    for mark in [" feat. ", " ft. ", " featuring "] {
        if let Some(i) = out.to_lowercase().find(mark).filter(|i| out.is_char_boundary(*i)) { out.truncate(i) }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.is_empty() { title.trim().into() } else { out }
}

struct Query {
    id: String,
    title: String,
    artist: String,
    album: String,
    secs: u64,
}
impl Query {
    fn of(t: &Track) -> Self {
        Self {
            id: t.uri.rsplit(':').next().unwrap_or_default().into(),
            title: clean(&t.title),
            artist: t.artist_names.trim_end_matches(" - Topic").into(),
            album: t.album.as_ref().map(|a| a.name.clone()).unwrap_or_default(),
            secs: t.duration_ms / 1000,
        }
    }
    fn first_artist(&self) -> &str {
        self.artist.split(", ").next().unwrap_or_default()
    }
}

/// A song that is looked up, and which recording it is once somebody asked.
struct Asked {
    q: Query,
    /// What BiniLyrics knows of it: the number of the recording, and where its file is.
    hit: tokio::sync::OnceCell<Option<Value>>,
}
impl Asked {
    async fn hit(&self, api: &ApiClient) -> Option<&Value> {
        let ask = || async {
            let q = &self.q;
            let query = [("track", q.title.clone()), ("artist", q.artist.clone()), ("album", q.album.clone()), ("duration", q.secs.to_string())];
            api.get_json("https://lyrics-api.binimum.org/", &query).await.and_then(|v| v.pointer("/results/0").cloned())
        };
        self.hit.get_or_init(ask).await.as_ref()
    }
}

async fn lrc_red(api: &ApiClient, a: &Asked) -> Option<Lyrics> {
    let file = |isrc: &str| {
        let good = isrc.len() == 12 && isrc.bytes().all(|b| b.is_ascii_alphanumeric());
        good.then(|| format!("https://lrc.red/s/{}.ttml", isrc.to_uppercase()))
    };
    if let Some(url) = a.hit(api).await.and_then(|h| file(h["isrc"].as_str()?)) {
        let found = api.get_text(&url, &[]).await.and_then(|t| Lyrics::new(Source::LrcRed, parse_ttml(&t)));
        if found.is_some() { return found }
    }
    // Its own search, for what BiniLyrics has not heard of.
    let q = &a.q;
    let v = api.get_json("https://lrc.red/search.json", &[("q", format!("{} {}", q.title, q.artist))]).await?;
    let song = |h: &Value| Some(Track {
        uri: h["isrc"].as_str()?.into(),
        title: h["title"].as_str()?.into(),
        artist_names: h["artist"].as_str().unwrap_or_default().into(),
        duration_ms: (h["duration"].as_f64().unwrap_or(0.) * 1000.) as u64,
        ..Default::default()
    });
    let want = Wanted { title: q.title.clone(), artist: q.artist.clone(), duration_ms: q.secs * 1000, ..Default::default() };
    let hit = exact(v["hits"].as_array()?.iter().filter_map(song).collect(), &want, 3)?;
    Lyrics::new(Source::LrcRed, parse_ttml(&api.get_text(&file(&hit.uri)?, &[]).await?))
}

async fn bini(api: &ApiClient, a: &Asked) -> Option<Lyrics> {
    let url = a.hit(api).await?["lyricsUrl"].as_str().filter(|u| u.starts_with("https://"))?;
    Lyrics::new(Source::Bini, parse_ttml(&api.get_text(url, &[]).await?))
}

async fn better(api: &ApiClient, q: &Query, source: Source) -> Option<Lyrics> {
    let url = if source == Source::Portato { "https://lyrics-api.boidu.dev/qq/getLyrics" } else { "https://lyrics-api.boidu.dev/getLyrics" };
    let query = [("s", q.title.clone()), ("a", q.artist.clone()), ("d", q.secs.to_string()), ("al", q.album.clone())];
    Lyrics::new(source, parse_any(&api.get_text(url, &query).await?))
}

async fn unison(api: &ApiClient, q: &Query) -> Option<Lyrics> {
    let query = [("song", q.title.clone()), ("artist", q.artist.clone()), ("album", q.album.clone()), ("duration", q.secs.to_string())];
    Lyrics::new(Source::Unison, parse_any(&api.get_text("https://unison.boidu.dev/lyrics", &query).await?))
}

/// What is said in the video, as its captions have it.
async fn captions(api: &ApiClient, q: &Query) -> Option<Lyrics> {
    use base64::{prelude::BASE64_STANDARD, Engine};
    // A protobuf with one field, the id.
    let mut asked = vec![10, q.id.len() as u8];
    asked.extend(q.id.bytes());
    let v = api.call("get_transcript", Identity::Web, json!({ "params": BASE64_STANDARD.encode(asked) })).await.ok()?;
    let cue = |c: &&Value| Some(LyricLine {
        start_ms: c["startOffsetMs"].as_str()?.parse().ok()?,
        words: text(&c["cue"]).trim_matches(|c: char| c.is_whitespace() || c == '♪').into(),
        ..Default::default()
    });
    Lyrics::new(Source::Captions, all(&v, "transcriptCueRenderer").iter().filter_map(cue).collect())
}

/// KuGou names a file by the hash of a recording, and packs its LRC in base64.
async fn kugou(api: &ApiClient, q: &Query) -> Option<Lyrics> {
    use base64::{prelude::BASE64_STANDARD, Engine};
    let query = [("version", "9108".to_owned()), ("plat", "0".into()), ("pagesize", "8".into()), ("showtype", "0".into()), ("keyword", format!("{} - {}", q.title, q.first_artist()))];
    let v = api.get_json("https://mobileservice.kugou.com/api/v3/search/song", &query).await?;
    let off = |s: &&Value| s["duration"].as_u64().unwrap_or(0).abs_diff(q.secs);
    let hash = v.pointer("/data/info")?.as_array()?.iter().filter(|s| off(s) <= 8).min_by_key(off)?["hash"].as_str()?.to_owned();
    let common = [("ver", "1".to_owned()), ("client", "pc".into())];
    let query: Vec<_> = common.iter().cloned().chain([("man", "yes".into()), ("hash", hash)]).collect();
    let v = api.get_json("https://lyrics.kugou.com/search", &query).await?;
    let file = v.pointer("/candidates/0")?;
    let query: Vec<_> = common.into_iter().chain([("fmt", "lrc".into()), ("charset", "utf8".into()), ("id", file["id"].as_str()?.into()), ("accesskey", file["accesskey"].as_str()?.into())]).collect();
    let v = api.get_json("https://lyrics.kugou.com/download", &query).await?;
    let mut lines = parse_lrc(&String::from_utf8_lossy(&BASE64_STANDARD.decode(v["content"].as_str()?).ok()?));
    // Its files open with who wrote and arranged the song, in lines like the others.
    let credit = |l: &LyricLine| l.words.split_once([':', '：']).is_some_and(|(who, _)| who.chars().count() <= 12);
    let head = lines.iter().take(30).rposition(credit).map_or(0, |n| n + 1);
    lines.drain(..head);
    Lyrics::new(Source::KuGou, lines)
}

async fn lyrics_plus(api: &ApiClient, q: &Query) -> Option<Lyrics> {
    let query = [("title", q.title.clone()), ("artist", q.artist.clone()), ("duration", q.secs.to_string()), ("album", q.album.clone())];
    for host in ["https://lyricsplus.binimum.org", "https://lyricsplus.prjktla.my.id"] {
        if let Some(v) = api.get_json(&format!("{host}/v2/lyrics/get"), &query).await {
            if let Some(lyrics) = Lyrics::new(Source::LyricsPlus, parse_plus(&v)) { return Some(lyrics) }
        }
    }
    None
}

/// Timed lyrics are only told to the phone app. The web page gets the words alone.
async fn youtube(api: &ApiClient, q: &Query) -> Option<Lyrics> {
    let tab = lyrics_tab(api, &q.id).await?;
    let body = json!({ "browseId": tab });
    if let Ok(v) = api.call("browse", Identity::AndroidMusic, body.clone()).await {
        let ms = |v: &Value| v.as_u64().or_else(|| v.as_str()?.parse().ok());
        let cue = |l: &Value| Some(LyricLine {
            start_ms: ms(&l["cueRange"]["startTimeMilliseconds"])?,
            end_ms: ms(&l["cueRange"]["endTimeMilliseconds"]),
            words: l["lyricLine"].as_str()?.trim().into(),
            syllables: Vec::new(),
            translation: String::new(),
        });
        let lines = first(&v, "timedLyricsData").and_then(Value::as_array).map(|l| l.iter().filter_map(cue).collect());
        if let Some(lyrics) = lines.and_then(|l| Lyrics::new(Source::YouTube, l)) { return Some(lyrics) }
    }
    let v = api.call("browse", Identity::Web, body).await.ok()?;
    let shelf = all(&v, "musicDescriptionShelfRenderer").into_iter().next()?;
    Lyrics::new(Source::YouTube, plain(&text(&shelf["description"])))
}

async fn lrclib(api: &ApiClient, q: &Query) -> Option<Lyrics> {
    let mut query = vec![("track_name", q.title.clone()), ("artist_name", q.first_artist().into()), ("duration", q.secs.to_string())];
    let exact = api.get_json("https://lrclib.net/api/get", &query).await.and_then(|v| v["syncedLyrics"].as_str().map(str::to_owned));
    let synced = match exact {
        Some(lrc) => lrc,
        None => {
            query.pop();
            let hits = api.get_json("https://lrclib.net/api/search", &query).await?;
            let off = |h: &&Value| (h["duration"].as_f64().unwrap_or(0.) - q.secs as f64).abs() as u64;
            // Another version of the song would run ahead or behind.
            let best = hits.as_array()?.iter().filter(|h| h["syncedLyrics"].is_string()).min_by_key(off).filter(|h| off(h) <= 4)?;
            best["syncedLyrics"].as_str()?.into()
        }
    };
    Lyrics::new(Source::Lrclib, parse_lrc(&synced))
}

/// An answer that comes after the second chorus is of no use.
const PATIENCE: Duration = Duration::from_secs(9);

pub async fn load_lyrics(api: &ApiClient, uri: &str, want: &Want) -> Result<Lyrics, CoreError> {
    let track = load_track(api, uri).await?;
    lookup(api, &track, want).await.ok_or_else(|| CoreError::Status { status: 404, body: "no lyrics".into() })
}

async fn ask(api: &ApiClient, a: &Asked, source: Source) -> Option<Lyrics> {
    match source {
        Source::LrcRed => lrc_red(api, a).await,
        Source::Bini => bini(api, a).await,
        Source::BetterLyrics | Source::Portato => better(api, &a.q, source).await,
        Source::LyricsPlus => lyrics_plus(api, &a.q).await,
        Source::Unison => unison(api, &a.q).await,
        Source::Captions => captions(api, &a.q).await,
        Source::YouTube => youtube(api, &a.q).await,
        Source::KuGou => kugou(api, &a.q).await,
        Source::Lrclib => lrclib(api, &a.q).await,
    }
}

/// Asks all sources at once and takes their answers in order: a quick one further down has to wait
/// for those before it.
async fn lookup(api: &ApiClient, track: &Track, want: &Want) -> Option<Lyrics> {
    let asked = Arc::new(Asked { q: Query::of(track), hit: Default::default() });
    let mut jobs = Vec::new();
    for source in want.sources.iter().copied() {
        let (api, asked) = (api.clone(), asked.clone());
        jobs.push(tokio::spawn(async move { tokio::time::timeout(PATIENCE, ask(&api, &asked, source)).await.ok().flatten() }))
    }
    let mut found: Vec<Lyrics> = Vec::new();
    for job in &mut jobs {
        let Ok(Some(l)) = job.await else { continue };
        let enough = l.by_word() || l.sync_type != "UNSYNCED" && !want.words_first;
        found.push(l);
        if enough { break }
    }
    jobs.iter().for_each(|j| j.abort());
    let rank = |l: &Lyrics| if l.by_word() { 0 } else if l.sync_type != "UNSYNCED" { 1 } else { 2 };
    let first = if want.words_first { 0 } else { 1 };
    found.into_iter().min_by_key(|l| rank(l).max(first))
}

const LETTERS_AT_ONCE: usize = 1100;
const LINES_AT_ONCE: usize = 24;

fn bare(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Adds the words in Indonesian. `None` when they are Indonesian already or no answer came.
pub async fn translate(api: &ApiClient, lyrics: &Lyrics) -> Option<Lyrics> {
    let lines: Vec<(usize, &str)> = lyrics.lines.iter().enumerate().map(|(i, l)| (i, l.words.trim())).filter(|l| !l.1.is_empty()).collect();
    let mut todo = Vec::new();
    let mut rest = &lines[..];
    while !rest.is_empty() {
        let mut letters = 0;
        let fits = rest.iter().take(LINES_AT_ONCE).take_while(|l| { letters += l.1.len() + 1; letters <= LETTERS_AT_ONCE }).count().max(1);
        let (batch, more) = rest.split_at(fits);
        todo.push(batch);
        rest = more;
    }
    todo.reverse();
    let mut out = lyrics.clone();
    let (mut same, mut seen, mut native) = (0, 0, 0);
    while let Some(batch) = todo.pop() {
        let words = batch.iter().map(|l| l.1).collect::<Vec<_>>().join("\n");
        // No answer means they are busy, so asking for the rest would only make that worse.
        let (answer, from) = in_indonesian(api, words).await?;
        let mut done: Vec<&str> = answer.lines().map(str::trim).collect();
        if done.len() != batch.len() {
            if batch.len() > 1 {
                // Lines were joined on the way. Fewer at a time go well.
                let (a, b) = batch.split_at(batch.len() / 2);
                todo.extend([b, a]);
                continue;
            }
            done = vec![answer.trim()]
        }
        for ((i, words), t) in batch.iter().zip(done) {
            if bare(words) == bare(t) { same += 1 } else { out.lines[*i].translation = t.into() }
        }
        seen += batch.len();
        native += if matches!(from.as_str(), "id" | "ms") { batch.len() } else { 0 };
        if seen >= 6 && same * 5 >= seen * 4 {
            return None;
        }
    }
    // Indonesian is taken for Malay at times, and slang gets rewritten, so many lines may differ in a song that is Indonesian.
    let enough = if native * 2 > seen { 35 } else { 88 };
    (same * 100 < seen * enough).then_some(out)
}

/// The words in Indonesian, and the language they were in.
async fn in_indonesian(api: &ApiClient, words: String) -> Option<(String, String)> {
    let query = |client: &str| [("client", client), ("sl", "auto"), ("tl", "id"), ("dt", "t"), ("q", &words)].map(|(k, v)| (k, v.to_owned()));
    if let Some(v) = api.get_json("https://translate.googleapis.com/translate_a/single", &query("gtx")).await {
        return Some((v[0].as_array()?.iter().filter_map(|part| part[0].as_str()).collect(), v[2].as_str().unwrap_or_default().into()));
    }
    let v = api.get_json("https://clients5.google.com/translate_a/t", &query("dict-chrome-ex")).await?;
    Some((v[0].as_str().or_else(|| v[0][0].as_str())?.into(), v[0][1].as_str().unwrap_or_default().into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apple_words_keep_their_times_and_offsets() {
        let ttml = r#"<tt xmlns="http://www.w3.org/ns/ttml"><head><ttm:agent type="person" xml:id="v1"/></head><body dur="3:00"><div>
            <p begin="12.5" end="15.000" itunes:key="L1"><span begin="12.500" end="13.0">Tes</span><span begin="13.0" end="13.4">éa</span> <span begin="13.6" end="14.1">&amp; me</span><span ttm:role="x-bg"><span begin="14.2" end="14.5">(ooh)</span></span></p>
            <p begin="1:02.5" end="1:04">Whole line</p></div></body></tt>"#;
        let lines = parse_ttml(ttml);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].words, "Teséa & me");
        assert_eq!(lines[0].syllables.iter().map(|s| (&lines[0].words[s.start..], s.start_ms)).collect::<Vec<_>>(), [("Teséa & me", 12_500), ("éa & me", 13_000), ("& me", 13_600)]);
        assert_eq!((lines[0].start_ms, lines[0].end_ms), (12_500, Some(15_000)));
        assert_eq!((lines[1].start_ms, lines[1].words.as_str(), lines[1].syllables.len()), (62_500, "Whole line", 0));
    }

    #[test]
    fn lrc_lines_can_come_back() {
        let lines = parse_lrc("[ar:Someone]\n[00:10.50][01:00.00] Again\n[00:12.00]\nno time");
        assert_eq!(lines.iter().map(|l| (l.start_ms, l.words.as_str())).collect::<Vec<_>>(), [(10_500, "Again"), (12_000, ""), (60_000, "Again")]);
    }

    #[test]
    fn karaoke_files_and_envelopes_are_opened() {
        let after = r#"{"lyrics":"<QrcInfos><Lyric_1 LyricContent=\"[ti:x]\n[0,900]Kill(0,465) (465,1)Bill (yes)(466,400)\"/>"}"#;
        let l = &parse_any(after)[0];
        assert_eq!((l.words.as_str(), l.syllables.iter().map(|s| (s.start, s.start_ms)).collect::<Vec<_>>()), ("Kill Bill (yes)", vec![(0, 0), (5, 466)]));
        let before = &parse_any("[1000,900](1000,400,0)I'm (1400,500,0)here")[0];
        assert_eq!((before.words.as_str(), before.syllables.len(), before.end_ms), ("I'm here", 2, Some(1900)));
        let words = &parse_any("[00:10.00]<00:10.00>So <00:10.50>long")[0];
        assert_eq!((words.words.as_str(), words.syllables[1].start_ms), ("So long", 10_500));
        assert_eq!(parse_any(r#"{"data":{"lyrics":"[00:01.00]Hi <3"}}"#)[0].words, "Hi <3");
        assert!(Lyrics::new(Source::KuGou, plain("纯音乐，请欣赏")).is_none());
    }

    #[test]
    fn titles_lose_their_packaging_only() {
        assert_eq!(clean("Lover (Remix) (feat. Shawn Mendes)"), "Lover (Remix)");
        assert_eq!(clean("Sial (Official Music Video)"), "Sial");
        assert_eq!(clean("Heather [Lyric Video] ft. Someone"), "Heather");
        assert_eq!(clean("(official)"), "(official)");
    }

    #[tokio::test]
    #[ignore = "needs the network"]
    async fn words_come_in_indonesian_too() {
        let dir = tempfile::tempdir().unwrap();
        let api = ApiClient::with_library(std::sync::Arc::new(crate::library::Library::open(&dir.path().join("l.json"), None)));
        let song = |words: &str| Lyrics::new(Source::Lrclib, plain(words)).unwrap();
        let done = translate(&api, &song("I miss you tonight\n\nThe rain is falling on my window")).await.unwrap();
        assert!(done.lines.iter().filter(|l| !l.words.is_empty()).all(|l| !l.translation.is_empty()), "{:?}", done.lines);
        assert!(done.lines[0].translation.to_lowercase().contains("rindu"), "{:?}", done.lines[0]);
        assert!(translate(&api, &song("Hati-hati di jalan\nKukira kita akan bersama")).await.is_none());
    }

    /// Talks to the lyrics services: `cargo test -p wavly-core -- --ignored`.
    #[tokio::test]
    #[ignore = "needs the network"]
    async fn finds_words() {
        let dir = tempfile::tempdir().unwrap();
        let api = ApiClient::with_library(std::sync::Arc::new(crate::library::Library::open(&dir.path().join("l.json"), None)));
        let track = load_track(&api, "wavly:track:uLL2xTK35Qc").await.unwrap();
        let a = Asked { q: Query::of(&track), hit: Default::default() };
        let mut silent = Vec::new();
        for source in Source::ALL {
            let l = ask(&api, &a, source).await;
            println!("{}: {:?}", source.name(), l.as_ref().map(|l| (&l.sync_type, l.lines.len(), &l.lines[l.lines.len() / 2].words)));
            if l.is_none() { silent.push(source) }
        }
        assert!(silent.len() <= 3, "{silent:?} had nothing");
        let best = lookup(&api, &track, &Want::default()).await.unwrap();
        assert!(best.lines.len() > 20 && best.sync_type != "UNSYNCED");
    }
}
