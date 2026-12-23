//! Moving pictures: the video of a song on YouTube, and the clips Apple Music has for covers.
//! Both are MP4 files in pieces of a few seconds, and only the pieces around the playhead are
//! fetched. Decoding is up to the app.

use crate::client::{ApiClient, Identity, WEB_UA};
use crate::error::CoreError;
use crate::matching::fold;
use serde_json::{json, Value};
use std::ops::Range;
use tokio::sync::OnceCell;

/// A few seconds of a film that start with a whole picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub start_ms: u64,
    pub end_ms: u64,
    url: String,
    bytes: Range<u64>,
}
#[derive(Clone, Debug, Default)]
pub struct Film {
    pub width: u32,
    pub height: u32,
    /// Heights this video can be had in, the largest first.
    pub heights: Vec<u32>,
    pub pieces: Vec<Piece>,
    head: Head,
}
/// One encoded picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    /// When it is shown and for how long, in units of 100 ns.
    pub at: i64,
    pub long: i64,
    pub whole: bool,
    pub data: Vec<u8>,
}

fn gone(why: &str) -> CoreError {
    CoreError::Unplayable(why.into())
}
async fn fetch(api: &ApiClient, url: &str, bytes: &Range<u64>) -> Result<Vec<u8>, CoreError> {
    let r = api.http().get(url).header("User-Agent", WEB_UA).header("Range", format!("bytes={}-{}", bytes.start, bytes.end - 1)).send().await?;
    let status = r.status().as_u16();
    let all = r.bytes().await?;
    let len = (bytes.end - bytes.start) as usize;
    match status {
        206 if all.len() == len => Ok(all.to_vec()),
        // Some servers send all of it.
        200 if all.len() >= bytes.end as usize => Ok(all[bytes.start as usize..bytes.end as usize].to_vec()),
        _ => Err(CoreError::Status { status, body: "video".into() }),
    }
}

impl Film {
    pub async fn load(&self, api: &ApiClient, n: usize) -> Result<Vec<Picture>, CoreError> {
        let piece = self.pieces.get(n).ok_or_else(|| gone("no such piece"))?;
        Ok(self.head.pictures(&fetch(api, &piece.url, &piece.bytes).await?))
    }
    pub fn length_ms(&self) -> u64 {
        self.pieces.last().map_or(0, |p| p.end_ms)
    }
    pub fn piece_at(&self, ms: u64) -> usize {
        self.pieces.partition_point(|p| p.end_ms <= ms).min(self.pieces.len().saturating_sub(1))
    }

    /// The video of a track, `most` pixels high at most. Songs that are no video have a square one
    /// that shows their cover, which does not count.
    pub async fn of_track(api: &ApiClient, uri: &str, most: u32) -> Result<Self, CoreError> {
        let id = uri.strip_prefix("wavly:track:").ok_or_else(|| gone("not a track of YouTube Music"))?;
        let body = json!({ "videoId": id, "contentCheckOk": true, "racyCheckOk": true });
        let v = api.call("player", Identity::Vision, body).await?;
        let all = formats(&v);
        let best = all.iter().filter(|f| f.height <= most).max_by_key(|f| f.height).or(all.iter().min_by_key(|f| f.height)).ok_or_else(|| gone("no video"))?;
        let head = fetch(api, &best.url, &(0..best.table.end)).await?;
        let table = &head[best.table.start as usize..];
        let pieces = pieces(table, best.table.end).into_iter().map(|(start_ms, end_ms, bytes)| Piece { start_ms, end_ms, url: best.url.clone(), bytes }).collect::<Vec<_>>();
        let head = Head::read(&head).filter(|_| !pieces.is_empty()).ok_or_else(|| gone("unknown video"))?;
        let mut heights: Vec<u32> = all.iter().map(|f| f.height).collect();
        heights.sort_by(|a, b| b.cmp(a));
        heights.dedup();
        Ok(Self { width: best.width, height: best.height, heights, pieces, head })
    }

    /// The clip Apple Music shows in place of a cover, about `side` pixels large.
    pub async fn of_cover(api: &ApiClient, address: &str, side: u32) -> Result<Self, CoreError> {
        let text = String::from_utf8(api.get_public_bytes(address).await?).unwrap_or_default();
        let (list, width, height) = variant(&text, side).ok_or_else(|| gone("no clip that can be decoded"))?;
        let list = join(address, &list);
        let text = String::from_utf8(api.get_public_bytes(&list).await?).unwrap_or_default();
        let ((map, bytes), pieces) = playlist(&text, &list).ok_or_else(|| gone("unknown playlist"))?;
        let head = Head::read(&match bytes {
            Some(b) => fetch(api, &map, &b).await?,
            None => api.get_public_bytes(&map).await?,
        }).ok_or_else(|| gone("unknown video"))?;
        Ok(Self { width, height, heights: Vec::new(), pieces, head })
    }
}

// ----- YouTube -----

struct Format {
    url: String,
    width: u32,
    height: u32,
    table: Range<u64>,
}
/// The videos in H.264, which every Windows can decode.
fn formats(v: &Value) -> Vec<Format> {
    let number = |v: &Value| v.as_str().and_then(|s| s.parse::<u64>().ok());
    let list = v.pointer("/streamingData/adaptiveFormats").and_then(Value::as_array);
    list.into_iter().flatten().filter_map(|f| {
        f["mimeType"].as_str().filter(|m| m.starts_with("video/mp4; codecs=\"avc1"))?;
        let (width, height) = (f["width"].as_u64()? as u32, f["height"].as_u64()? as u32);
        let table = number(&f["indexRange"]["start"])?..number(&f["indexRange"]["end"])? + 1;
        (width != height && table.end < 1 << 20).then(|| Some(Format { url: f["url"].as_str()?.into(), width, height, table }))?
    }).collect()
}

// ----- Apple -----

fn join(base: &str, link: &str) -> String {
    reqwest::Url::parse(base).and_then(|b| b.join(link)).map_or_else(|_| link.into(), Into::into)
}
/// `NAME=value,NAME="value, with a comma"`
fn attribute<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = line.split_once(':')?.1;
    loop {
        let (key, value) = rest.split_once('=')?;
        let (value, next) = match value.strip_prefix('"') {
            Some(v) => v.split_once('"')?,
            None => value.split_at(value.find(',').unwrap_or(value.len())),
        };
        if key.trim_start_matches(',').trim() == name {
            return Some(value);
        }
        rest = next
    }
}
/// The smallest variant in H.264 that is at least `side` high, or the largest there is.
fn variant(master: &str, side: u32) -> Option<(String, u32, u32)> {
    let mut all = Vec::new();
    let mut lines = master.lines().map(str::trim);
    while let Some(line) = lines.next() {
        if !line.starts_with("#EXT-X-STREAM-INF:") || !attribute(line, "CODECS").is_some_and(|c| c.starts_with("avc1")) {
            continue;
        }
        let size = attribute(line, "RESOLUTION").and_then(|r| r.split_once('x')).and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
        let (Some((w, h)), Some(link)) = (size, lines.next()) else { continue };
        all.push((link.to_owned(), w, h))
    }
    all.sort_by_key(|v: &(String, u32, u32)| v.2);
    all.iter().find(|v| v.2 >= side).or(all.last()).cloned()
}
type Map = (String, Option<Range<u64>>);
fn playlist(text: &str, base: &str) -> Option<(Map, Vec<Piece>)> {
    let part = |s: &str, after: u64| {
        let (len, from) = s.split_once('@').map_or((s, None), |(l, f)| (l, Some(f)));
        let from = match from { Some(f) => f.trim().parse().ok()?, None => after };
        Some(from..from + len.trim().parse::<u64>().ok()?)
    };
    let (mut map, mut pieces, mut long, mut bytes, mut at, mut end) = (None, Vec::new(), 0f64, None, 0f64, 0);
    for line in text.lines().map(str::trim) {
        if line.starts_with("#EXT-X-MAP:") {
            map = Some((join(base, attribute(line, "URI")?), attribute(line, "BYTERANGE").and_then(|b| part(b, 0))))
        } else if let Some(s) = line.strip_prefix("#EXTINF:") {
            long = s.split(',').next()?.trim().parse().ok()?
        } else if let Some(s) = line.strip_prefix("#EXT-X-BYTERANGE:") {
            bytes = part(s, end)
        } else if !line.is_empty() && !line.starts_with('#') {
            // Pieces without a range would be files of their own, which Apple does not have here.
            let bytes = bytes.take()?;
            end = bytes.end;
            let ms = |s: f64| (s * 1000.).round() as u64;
            pieces.push(Piece { start_ms: ms(at), end_ms: ms(at + long), url: join(base, line), bytes });
            at += long
        }
    }
    Some((map?, pieces)).filter(|p| !p.1.is_empty())
}

const APPLE: &str = "https://music.apple.com";
/// What the web player of Apple Music shows itself with. It is in its own script.
async fn apple_token(api: &ApiClient) -> Option<&'static str> {
    static TOKEN: OnceCell<String> = OnceCell::const_new();
    TOKEN.get_or_try_init(|| async {
        let get = |url: String| async move { api.get_public_bytes(&url).await.ok().map(|b| String::from_utf8_lossy(&b).into_owned()) };
        let page = get(format!("{APPLE}/us/new")).await.ok_or(())?;
        let from = page.find("/assets/index~").ok_or(())?;
        let script = &page[from..from + page[from..].find(".js").ok_or(())? + 3];
        let script = get(format!("{APPLE}{script}")).await.ok_or(())?;
        let from = script.find("eyJ").ok_or(())?;
        let token: String = script[from..].chars().take_while(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c)).collect();
        if token.split('.').count() == 3 { Ok(token) } else { Err(()) }
    }).await.ok().map(String::as_str)
}
async fn catalog(api: &ApiClient, path: &str, query: &[(&str, &str)]) -> Option<Value> {
    let r = api.http().get(format!("https://amp-api.music.apple.com/v1/catalog/us/{path}")).query(query);
    let r = r.bearer_auth(apple_token(api).await?).header("Origin", APPLE).header("User-Agent", WEB_UA).send().await.ok()?;
    serde_json::from_slice(&r.bytes().await.ok()?).ok()
}
/// The clip of a square cover, or else a tall one.
fn clip(video: &Value) -> Option<String> {
    let link = |key: &str| video[key]["video"].as_str().map(str::to_owned);
    ["motionDetailSquare", "motionSquareVideo1x1", "motionDetailRaw", "motionDetailTall", "motionTallVideo3x4"].iter().find_map(|k| link(k))
}
/// Lists and mixes have clips of their own, which belong to them and not to the song.
fn compiled(name: &str) -> bool {
    let name = name.to_lowercase();
    ["playlist", "set list", "essentials", "dj mix", "mixed", "apple music", "today's hits", "session"].iter().any(|m| name.contains(m))
}
/// Without accents, signs and the size of letters, which differ from one service to the next.
fn plain(text: &str) -> String {
    let text: String = fold(&text.to_lowercase()).chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn names(raw: &str) -> Vec<String> {
    let raw = raw.to_lowercase().replace([',', '&', '×'], "|");
    [" x ", " feat. ", " feat ", " ft. ", " ft ", " featuring ", " with "].iter().fold(raw, |s, by| s.replace(by, "|")).split('|').map(plain).filter(|n| !n.is_empty()).collect()
}
/// How well something Apple found is what was asked for. A search finds a wrong album for nearly
/// any words, so the artist has to be right, and a wrong clip is worse than none.
fn score(found: &Value, title: &str, artist: &str, album: Option<&str>) -> Option<i32> {
    let text = |k: &str| found[k].as_str().unwrap_or_default();
    let (name, on) = (text("name"), if found["albumName"].is_string() { text("albumName") } else { text("name") });
    let (want, have) = (names(artist), names(text("artistName")));
    if compiled(name) || compiled(on) || want.is_empty() || !want.iter().all(|w| have.contains(w)) {
        return None;
    }
    let near = |a: &str, b: &str, same: i32, part: i32, not: i32| {
        let (a, b) = (plain(a), plain(b));
        if a == b { same } else if a.contains(&b) || b.contains(&a) { part } else { not }
    };
    let mut score = 10 + near(name, title, 15, 7, -10);
    if let Some(album) = album.filter(|_| !on.is_empty()) {
        score += near(on, album, 20, 10, 0)
    }
    for word in ["deluxe", "expanded", "remastered", "remix", "version", "edit", "mix", "bonus"] {
        let has = |s: &str| s.to_lowercase().contains(word);
        score += match (has(title), has(name)) { (true, true) => 5, (false, true) => -3, _ => 0 }
    }
    Some(score).filter(|s| *s >= 12)
}
/// Whether a clip is that of the song: not only close enough to look at.
fn same(found: &Value, title: &str, album: Option<&str>) -> bool {
    let is = |k: &str, want: &str| found[k].as_str().is_none_or(|have| plain(have) == plain(want));
    is("name", title) && album.is_none_or(|a| is("albumName", a))
}
fn ranked<'a>(v: &'a Value, kind: &str, title: &str, artist: &str, album: Option<&str>) -> Vec<&'a Value> {
    let list = v["results"][kind]["data"].as_array();
    let mut all: Vec<_> = list.into_iter().flatten().filter_map(|h| Some((score(&h["attributes"], title, artist, album)?, h))).collect();
    all.sort_by_key(|x| -x.0);
    all.into_iter().map(|x| x.1).collect()
}
/// Where the moving cover of a song is, if it has one.
pub async fn moving_cover(api: &ApiClient, title: &str, artist: &str, album: Option<&str>) -> Option<String> {
    let term = [artist, title, album.unwrap_or_default()].join(" ");
    let v = catalog(api, "search", &[("term", &term), ("types", "songs"), ("limit", "10"), ("extend", "editorialVideo"), ("include", "albums")]).await?;
    for song in ranked(&v, "songs", title, artist, album).into_iter().take(3) {
        let about = &song["attributes"];
        if !same(about, title, album) {
            continue;
        }
        if let Some(c) = clip(&about["editorialVideo"]) {
            return Some(c);
        }
        // Its album is told apart, or only in its address: `…/album/after-hours/1499378108?i=1499378615`.
        let link = about["url"].as_str().and_then(|u| u.split_once("/album/")?.1.split('?').next()?.rsplit('/').next());
        let id = song.pointer("/relationships/albums/data/0/id").and_then(Value::as_str).or(link);
        let Some(id) = id.filter(|id| id.bytes().all(|b| b.is_ascii_digit())) else { continue };
        let v = catalog(api, &format!("albums/{id}"), &[("extend", "editorialVideo")]).await?;
        let about = &v["data"][0]["attributes"];
        if let Some(c) = clip(&about["editorialVideo"]).filter(|_| !compiled(about["name"].as_str().unwrap_or_default())) {
            return Some(c);
        }
    }
    None
}
/// Where the moving cover of an album is, if it has one.
pub async fn moving_album(api: &ApiClient, album: &str, artist: &str) -> Option<String> {
    let term = format!("{artist} {album}");
    let v = catalog(api, "search", &[("term", &term), ("types", "albums"), ("limit", "10"), ("extend", "editorialVideo")]).await?;
    let found = ranked(&v, "albums", album, artist, Some(album));
    found.into_iter().map(|a| &a["attributes"]).filter(|a| same(a, album, None)).find_map(|a| clip(&a["editorialVideo"]))
}

// ----- MP4 -----

fn u16_at(b: &[u8], at: usize) -> Option<u64> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?) as u64)
}
fn u32_at(b: &[u8], at: usize) -> Option<u64> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?) as u64)
}
fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(b.get(at..at + 8)?.try_into().ok()?))
}
/// The boxes in `b`: their names, what is in them, and where they start.
fn boxes(b: &[u8]) -> impl Iterator<Item = (&[u8], &[u8], usize)> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let start = at;
        let (len, head) = match u32_at(b, at)? { 1 => (u64_at(b, at + 8)? as usize, 16), 0 => (b.len() - at, 8), n => (n as usize, 8) };
        let inside = b.get(at + head..at.checked_add(len)?)?;
        at += len;
        Some((&b[start + 4..start + 8], inside, start))
    })
}
/// Follows names into each other.
fn find<'a>(b: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    path.iter().try_fold(b, |b, name| boxes(b).find(|x| x.0 == **name).map(|x| x.1))
}

/// What all pieces of a file have in common.
#[derive(Clone, Debug, Default, PartialEq)]
struct Head {
    /// Units of time in a second.
    scale: u64,
    /// How many bytes the length of a unit takes, and what the decoder needs first.
    sized: usize,
    sets: Vec<u8>,
    /// Defaults for pictures: duration, size, flags.
    usual: [u64; 3],
}
const START: [u8; 4] = [0, 0, 0, 1];

impl Head {
    fn read(file: &[u8]) -> Option<Self> {
        let moov = find(file, &[b"moov"])?;
        let media = find(moov, &[b"trak", b"mdia"])?;
        let mdhd = find(media, &[b"mdhd"])?;
        let scale = u32_at(mdhd, if mdhd[0] == 1 { 20 } else { 12 })?;
        // One entry, after its count: 78 bytes about the picture, and then boxes.
        let entry = find(media, &[b"minf", b"stbl", b"stsd"])?.get(8..)?;
        let (_, entry, _) = boxes(entry).find(|x| matches!(x.0, b"avc1" | b"avc3"))?;
        let config = find(entry.get(78..)?, &[b"avcC"])?;
        let mut sets = Vec::new();
        let mut at = 5;
        for mask in [0x1f, 0xff] {
            let count = config.get(at)? & mask;
            at += 1;
            for _ in 0..count {
                let len = u16_at(config, at)? as usize;
                sets.extend(START);
                sets.extend(config.get(at + 2..at + 2 + len)?);
                at += 2 + len
            }
        }
        let trex = find(moov, &[b"mvex", b"trex"]);
        let usual = trex.and_then(|t| Some([u32_at(t, 12)?, u32_at(t, 16)?, u32_at(t, 20)?])).unwrap_or_default();
        Some(Self { scale: scale.max(1), sized: (config.get(4)? & 3) as usize + 1, sets, usual })
    }
    /// The pictures of a piece. What does not make sense is left out.
    fn pictures(&self, piece: &[u8]) -> Vec<Picture> {
        let mut out = Vec::new();
        for (_, moof, start) in boxes(piece).filter(|x| x.0 == b"moof") {
            for (_, traf, _) in boxes(moof).filter(|x| x.0 == b"traf") {
                let _ = self.track(piece, traf, start, &mut out);
            }
        }
        out
    }
    fn track(&self, piece: &[u8], traf: &[u8], moof: usize, out: &mut Vec<Picture>) -> Option<()> {
        let tfhd = find(traf, &[b"tfhd"])?;
        let flags = u32_at(tfhd, 0)? & 0xff_ffff;
        let (mut at, mut usual, mut base) = (8, self.usual, moof);
        if flags & 1 != 0 { base = u64_at(tfhd, at)? as usize; at += 8 }
        if flags & 2 != 0 { at += 4 }
        for (n, bit) in [8, 0x10, 0x20].into_iter().enumerate() {
            if flags & bit != 0 { usual[n] = u32_at(tfhd, at)?; at += 4 }
        }
        // An offset from the start of a file that is not all here.
        if flags & 1 != 0 { base = moof }
        let tfdt = find(traf, &[b"tfdt"]);
        let mut time = tfdt.and_then(|t| if t[0] == 1 { u64_at(t, 4) } else { u32_at(t, 4) }).unwrap_or(0);
        let hns = |t: i64| (t as i128 * 10_000_000 / self.scale as i128) as i64;
        for (_, run, _) in boxes(traf).filter(|x| x.0 == b"trun") {
            let flags = u32_at(run, 0)? & 0xff_ffff;
            let count = u32_at(run, 4)?;
            let (mut at, mut data) = (8, base);
            if flags & 1 != 0 { data = (base as i64 + u32_at(run, at)? as i32 as i64) as usize; at += 4 }
            let first = if flags & 4 != 0 { at += 4; Some(u32_at(run, at - 4)?) } else { None };
            for n in 0..count {
                let mut own = [None; 4];
                for (n, bit) in [0x100, 0x200, 0x400, 0x800].into_iter().enumerate() {
                    if flags & bit != 0 { own[n] = Some(u32_at(run, at)?); at += 4 }
                }
                let long = own[0].unwrap_or(usual[0]);
                let size = own[1].unwrap_or(usual[1]) as usize;
                let about = own[2].or(first.filter(|_| n == 0)).unwrap_or(usual[2]);
                let later = own[3].unwrap_or(0) as u32 as i32 as i64;
                let whole = about & 0x1_0000 == 0;
                let units = self.units(piece.get(data..data + size)?, whole)?;
                out.push(Picture { at: hns(time as i64 + later), long: hns(long as i64), whole, data: units });
                time += long;
                data += size
            }
        }
        Some(())
    }
    /// The units of a picture as a stream has them: with a mark before each, not their length.
    fn units(&self, mut b: &[u8], whole: bool) -> Option<Vec<u8>> {
        let mut out = if whole { self.sets.clone() } else { Vec::with_capacity(b.len() + 16) };
        while !b.is_empty() {
            let len = b.get(..self.sized)?.iter().fold(0usize, |n, x| n << 8 | *x as usize);
            out.extend(START);
            out.extend(b.get(self.sized..self.sized + len)?);
            b = &b[self.sized + len..]
        }
        Some(out)
    }
}

/// The table of a file (`sidx`): when each piece starts and ends, and where it is. `end` is where
/// the table ends in the file.
fn pieces(table: &[u8], end: u64) -> Vec<(u64, u64, Range<u64>)> {
    let read = || {
        let sidx = find(table, &[b"sidx"])?;
        let scale = u32_at(sidx, 8)?.max(1);
        let (mut time, skip, mut at) = if sidx[0] == 0 { (u32_at(sidx, 12)?, u32_at(sidx, 16)?, 20) } else { (u64_at(sidx, 12)?, u64_at(sidx, 20)?, 28) };
        let count = u16_at(sidx, at + 2)?;
        at += 4;
        let mut from = end + skip;
        let mut out = Vec::new();
        for _ in 0..count {
            let (size, long) = (u32_at(sidx, at)? & 0x7fff_ffff, u32_at(sidx, at + 4)?);
            out.push((time * 1000 / scale, (time + long) * 1000 / scale, from..from + size));
            time += long;
            from += size;
            at += 12
        }
        Some(out)
    };
    read().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed(name: &[u8; 4], inside: &[&[u8]]) -> Vec<u8> {
        let inside = inside.concat();
        [&(inside.len() as u32 + 8).to_be_bytes(), &name[..], &inside].concat()
    }
    fn words(w: &[u32]) -> Vec<u8> {
        w.iter().flat_map(|w| w.to_be_bytes()).collect()
    }

    #[test]
    fn reads_a_file_in_pieces() {
        let config = [&[1, 0x4d, 0x40, 0x1e, 0xff, 0xe1, 0, 2, 0x67, 1, 1, 0, 1][..], &[0x68]].concat();
        let entry = boxed(b"avc1", &[&[0; 78], &boxed(b"avcC", &[&config])]);
        let stbl = boxed(b"stbl", &[&boxed(b"stsd", &[&words(&[0, 1]), &entry])]);
        let media = boxed(b"mdia", &[&boxed(b"mdhd", &[&words(&[0, 0, 0, 1000, 0, 0])]), &boxed(b"minf", &[&stbl])]);
        let moov = boxed(b"moov", &[&boxed(b"trak", &[&media]), &boxed(b"mvex", &[&boxed(b"trex", &[&words(&[0, 1, 1, 40, 0, 0x1_0000])])])]);
        let head = Head::read(&moov).unwrap();
        assert_eq!((head.scale, head.sized), (1000, 4));
        assert_eq!(head.sets, [0, 0, 0, 1, 0x67, 1, 0, 0, 0, 1, 0x68]);

        // Two pictures: the first is whole and shown 40 ms later than decoded.
        let run = |offset: u32| boxed(b"trun", &[&words(&[0xa05, 2, offset, 0x200_0000, 6, 40, 5, 0])]);
        let moof = |offset| boxed(b"moof", &[&boxed(b"traf", &[&boxed(b"tfhd", &[&words(&[0x2_0000, 1])]), &boxed(b"tfdt", &[&words(&[0, 5000])]), &run(offset)])]);
        let offset = moof(0).len() as u32 + 8;
        let piece = [moof(offset), boxed(b"mdat", &[&[0, 0, 0, 2, 0x65, 9, 0, 0, 0, 1, 0x41]])].concat();
        let p = head.pictures(&piece);
        assert_eq!(p.len(), 2);
        assert_eq!((p[0].at, p[0].long, p[0].whole), (50_400_000, 400_000, true));
        assert_eq!(p[0].data, [&head.sets[..], &[0, 0, 0, 1, 0x65, 9]].concat());
        assert_eq!((p[1].at, p[1].whole, &p[1].data[..]), (50_400_000, false, &[0, 0, 0, 1, 0x41][..]));
        assert!(head.pictures(&piece[..piece.len() - 2]).len() < 2, "a piece that is cut off");

        let sidx = boxed(b"sidx", &[&words(&[0, 1, 1000, 0, 0, 2, 500, 5000, 0, 700, 4000, 0])]);
        assert_eq!(pieces(&sidx, 1230), [(0, 5000, 1230..1730), (5000, 9000, 1730..2430)]);
        assert!(pieces(&[], 0).is_empty());
        let film = Film { pieces: pieces(&sidx, 0).into_iter().map(|(start_ms, end_ms, bytes)| Piece { start_ms, end_ms, url: String::new(), bytes }).collect(), ..Default::default() };
        assert_eq!([0, 4999, 5000, 99_000].map(|ms| film.piece_at(ms)), [0, 0, 1, 1]);
        assert_eq!(film.length_ms(), 9000)
    }

    #[test]
    fn reads_playlists() {
        let master = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1,CODECS=\"hvc1.2,mp4a\",RESOLUTION=800x800\nh.m3u8\n#EXT-X-STREAM-INF:CODECS=\"avc1.64\",RESOLUTION=1080x1080\nbig.m3u8\n#EXT-X-STREAM-INF:RESOLUTION=600x600,CODECS=\"avc1.64\"\nok.m3u8\n";
        assert_eq!(variant(master, 500), Some(("ok.m3u8".into(), 600, 600)));
        assert_eq!(variant(master, 2000).unwrap().0, "big.m3u8");
        let list = "#EXTM3U\n#EXT-X-MAP:URI=\"clip-.mp4\",BYTERANGE=\"900@0\"\n#EXTINF:5.005,\n#EXT-X-BYTERANGE:100@900\nclip-.mp4\n#EXTINF:3,\n#EXT-X-BYTERANGE:50\nclip-.mp4\n#EXT-X-ENDLIST";
        let ((map, bytes), pieces) = playlist(list, "https://x.example/a/list.m3u8").unwrap();
        assert_eq!((&*map, bytes), ("https://x.example/a/clip-.mp4", Some(0..900)));
        assert_eq!((pieces.len(), pieces[1].start_ms, pieces[1].end_ms, pieces[1].bytes.clone()), (2, 5005, 8005, 1000..1050))
    }

    #[test]
    fn only_videos_have_a_picture() {
        let f = |mime: &str, w: u32, h: u32| json!({"mimeType": mime, "width": w, "height": h, "url": "https://x", "indexRange": {"start": "740", "end": "1227"}});
        let v = json!({"streamingData": {"adaptiveFormats": [f("video/mp4; codecs=\"avc1.4D401F\"", 1280, 720), f("video/webm; codecs=\"vp9\"", 1280, 720), f("video/mp4; codecs=\"avc1.4D401E\"", 640, 640)]}});
        let all = formats(&v);
        assert_eq!((all.len(), all[0].height, all[0].table.clone()), (1, 720, 740..1228))
    }

    #[test]
    fn a_wrong_clip_is_worse_than_none() {
        let hit = |name: &str, by: &str, on: &str| json!({"name": name, "artistName": by, "albumName": on});
        let ask = |h: Value| score(&h, "Lover", "Taylor Swift", Some("Lover"));
        assert_eq!(ask(hit("Lover", "Taylor Swift", "Lover")), Some(45));
        assert_eq!(ask(hit("Lover", "Somebody Else", "Lover")), None);
        assert_eq!(ask(hit("Lover", "Taylor Swift", "Taylor Swift Essentials")), None);
        assert_eq!(ask(hit("Cruel Summer", "Taylor Swift", "1989")), None);
        assert!(ask(hit("Lover (Remix)", "Taylor Swift & Shawn Mendes", "Lover (Remix) - Single")) < ask(hit("Lover", "Taylor Swift", "Lover")));
        assert!(!same(&hit("Lover (Remix)", "", "Lover"), "Lover", Some("Lover")) && same(&hit("Lover", "", "Lover"), "LOVER", None))
    }

    /// `cargo test -p wavly-core -- --ignored a_video_and_a_clip`
    #[tokio::test]
    #[ignore = "needs the network"]
    async fn a_video_and_a_clip() {
        let dir = tempfile::tempdir().unwrap();
        let api = ApiClient::with_library(std::sync::Arc::new(crate::library::Library::open(&dir.path().join("l.json"), None)));
        let film = Film::of_track(&api, "wavly:track:dQw4w9WgXcQ", 480).await.unwrap();
        assert_eq!((film.height, film.heights.first()), (480, Some(&1080)));
        let p = film.load(&api, 2).await.unwrap();
        assert!(p.len() > 50 && p[0].whole && (p[0].at / 10_000 - film.pieces[2].start_ms as i64).abs() < 200);
        let clip = moving_cover(&api, "Blinding Lights", "The Weeknd", Some("After Hours")).await.expect("a clip");
        let film = Film::of_cover(&api, &clip, 500).await.unwrap();
        println!("{clip}: {} x {}, {} pieces, {} ms", film.width, film.height, film.pieces.len(), film.length_ms());
        assert!(film.load(&api, 0).await.unwrap()[0].whole)
    }
}
