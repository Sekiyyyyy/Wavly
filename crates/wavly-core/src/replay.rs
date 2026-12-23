//! What was listened to, month by month. The file has the shape Wavly keeps on the phone and the
//! web, so the three can be added up one day.

use crate::catalog::{art_from_url, AlbumRef, ArtistRef, ImageSet, Track};
use crate::user_data::{iso, save_file};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const DAY: u64 = 86_400_000;
const KEEP_MONTHS: usize = 24;
/// How much of a finished month is kept.
const KEEP_NAMES: usize = 350;
/// The file is written after this much music, and after every full play.
const SAVE_EVERY: u64 = 30_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Period {
    Week,
    #[default]
    Month,
    Year,
    All,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Heard {
    ms: u64,
    plays: u32,
}
type Days = BTreeMap<String, Heard>;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Song {
    id: String,
    title: String,
    artist: String,
    album: Option<String>,
    album_id: Option<String>,
    artist_id: Option<String>,
    art: Option<String>,
    ms: u64,
    plays: u32,
    last: u64,
    days: Days,
}

/// An artist or an album.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Name {
    name: String,
    sub: Option<String>,
    art: Option<String>,
    id: Option<String>,
    ms: u64,
    plays: u32,
    key: Option<String>,
    days: Days,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Month {
    version: u32,
    month: String,
    tracks: Vec<Song>,
    artists: Vec<Name>,
    albums: Vec<Name>,
    hours: Vec<u64>,
    days: BTreeMap<String, u64>,
    track_days: Days,
    artist_days: Days,
    album_days: Days,
}

#[derive(Default)]
struct State {
    months: BTreeMap<String, Month>,
    /// The song that plays, how long already, and whether that was counted as a play.
    now: (String, u64, bool),
    unsaved: u64,
    others: Others,
}

/// The other devices of the account.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Others {
    /// How they know this one.
    id: String,
    /// Kept as they came, so that nothing in them is lost on the way back.
    peers: Map<String, Value>,
}

pub struct Replay {
    path: PathBuf,
    state: Mutex<State>,
}

#[derive(Clone, Debug, Default)]
pub struct Summary {
    pub period: Period,
    pub ms: u64,
    pub plays: u32,
    /// Empty for a week, which is not kept by the hour.
    pub hours: Vec<u64>,
    pub top_artist: Option<(ArtistRef, ImageSet, u64, u32)>,
    pub songs: Vec<(Track, u64, u32)>,
}

fn add(days: &mut Days, day: &str, ms: u64, play: bool) {
    let d = days.entry(day.into()).or_default();
    d.ms += ms;
    d.plays += play as u32;
}
fn tail(uri: &str) -> Option<String> {
    uri.rsplit(':').next().filter(|id| !id.is_empty()).map(str::to_owned)
}

impl Name {
    fn credit(list: &mut Vec<Name>, entry: Name, day: &str, ms: u64, play: bool) {
        let at = list.iter().position(|n| n.key == entry.key).unwrap_or_else(|| {
            list.push(entry);
            list.len() - 1
        });
        let n = &mut list[at];
        n.ms += ms;
        n.plays += play as u32;
        add(&mut n.days, day, ms, play)
    }
}

impl Replay {
    pub fn open(path: &Path) -> Self {
        let months = std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let others = std::fs::read(Self::others(path)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { path: path.into(), state: Mutex::new(State { months, others, ..Default::default() }) }
    }
    fn others(path: &Path) -> PathBuf {
        path.with_file_name("listening-others.json")
    }

    /// Takes what the other devices of the account counted, and adds what this one did.
    pub fn exchange(&self, peers: &Value) -> Value {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let s = &mut *guard;
        if s.others.id.is_empty() {
            s.others.id = format!("desktop_{:x}", crate::user_data::now_ms())
        }
        let mut all = peers.as_object().cloned().unwrap_or_default();
        all.remove(&s.others.id);
        if all != s.others.peers {
            s.others.peers = all.clone();
            let _ = serde_json::to_vec(&s.others).map(|b| save_file(&Self::others(&self.path), &b));
        }
        if !s.months.is_empty() {
            let own = serde_json::json!({ "deviceId": s.others.id, "name": "Wavly Desktop", "updatedAt": crate::user_data::now_ms(), "months": s.months });
            all.insert(s.others.id.clone(), own);
        }
        Value::Object(all)
    }

    /// Adds `ms` of a song. `now` is the local time in milliseconds.
    pub fn heard(&self, track: &Track, ms: u64, now: u64) {
        let Some(id) = track.uri.strip_prefix("wavly:track:") else { return };
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let s = &mut *guard;
        if s.now.0 != id {
            s.now = (id.into(), 0, false)
        }
        s.now.1 += ms;
        let enough = if track.duration_ms > 0 { (track.duration_ms / 2).clamp(30_000, 240_000) } else { 30_000 };
        let play = !s.now.2 && s.now.1 >= enough;
        s.now.2 |= play;

        let at = iso(now);
        let (key, day, hour) = (&at[..7], &at[..10], at[11..13].parse::<usize>().unwrap_or(0));
        if !s.months.contains_key(key) {
            for m in s.months.values_mut() {
                m.tracks.sort_by_key(|t| std::cmp::Reverse(t.ms));
                m.tracks.truncate(KEEP_NAMES);
                for list in [&mut m.artists, &mut m.albums] {
                    list.sort_by_key(|n| std::cmp::Reverse(n.ms));
                    list.truncate(KEEP_NAMES)
                }
            }
            while s.months.len() >= KEEP_MONTHS {
                s.months.pop_first();
            }
        }
        let m = s.months.entry(key.into()).or_insert_with(|| Month { version: 1, month: key.into(), hours: vec![0; 24], ..Default::default() });
        m.hours.resize(24, 0);
        m.hours[hour] += ms;
        *m.days.entry(day[8..].trim_start_matches('0').into()).or_default() += ms;

        let art = track.art.pick(544);
        let artist = track.artists.first();
        let artist_id = artist.and_then(|a| tail(&a.uri));
        let album = track.album.as_ref().filter(|a| !a.name.is_empty());
        let at = m.tracks.iter().position(|t| t.id == id).unwrap_or_else(|| {
            m.tracks.push(Song {
                id: id.into(),
                title: track.title.clone(),
                artist: track.artist_names.clone(),
                album: album.map(|a| a.name.clone()),
                album_id: album.and_then(|a| tail(&a.uri)),
                artist_id: artist_id.clone(),
                art: art.clone(),
                ..Default::default()
            });
            m.tracks.len() - 1
        });
        let song = &mut m.tracks[at];
        song.ms += ms;
        song.plays += play as u32;
        song.last = now;
        add(&mut song.days, day, ms, play);
        add(&mut m.track_days, day, ms, play);
        if let Some(a) = artist.filter(|a| !a.name.is_empty()) {
            let entry = Name { name: a.name.clone(), art: art.clone(), id: artist_id, key: Some(a.name.to_lowercase()), ..Default::default() };
            Name::credit(&mut m.artists, entry, day, ms, play);
            add(&mut m.artist_days, day, ms, play)
        }
        if let Some(a) = album {
            let id = tail(&a.uri);
            let key = id.clone().unwrap_or_else(|| format!("{}\u{1f}{}", a.name.to_lowercase(), track.artist_names.to_lowercase()));
            let entry = Name { name: a.name.clone(), sub: Some(track.artist_names.clone()), art, id, key: Some(key), ..Default::default() };
            Name::credit(&mut m.albums, entry, day, ms, play);
            add(&mut m.album_days, day, ms, play)
        }

        s.unsaved += ms;
        if play || s.unsaved >= SAVE_EVERY {
            s.unsaved = 0;
            // Losing half a minute of statistics is not worth stopping the music for.
            let _ = serde_json::to_vec(&s.months).map(|b| save_file(&self.path, &b));
        }
    }

    pub fn summary(&self, period: Period, now: u64) -> Summary {
        let s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let today = iso(now);
        let week: Vec<String> = (0..7).map(|n| iso(now.saturating_sub(n * DAY))[..10].to_owned()).collect();
        let part = |ms: u64, plays: u32, days: &Days| match period {
            Period::Week => week.iter().filter_map(|d| days.get(d)).fold((0, 0), |sum, d| (sum.0 + d.ms, sum.1 + d.plays)),
            _ => (ms, plays),
        };
        let others: Vec<BTreeMap<String, Month>> = s.others.peers.values().filter_map(|p| serde_json::from_value(p["months"].clone()).ok()).collect();
        let months = s.months.iter().chain(others.iter().flatten()).filter(|(key, _)| match period {
            Period::Week => week.iter().any(|d| d.starts_with(*key)),
            Period::Month => **key == today[..7],
            Period::Year => key.starts_with(&today[..5]),
            Period::All => true,
        });
        let mut out = Summary { period, hours: vec![0; if period == Period::Week { 0 } else { 24 }], ..Default::default() };
        let (mut songs, mut artists) = (HashMap::<&str, (&Song, u64, u32)>::new(), HashMap::<&str, (&Name, u64, u32)>::new());
        for m in months.map(|m| m.1) {
            for (sum, ms) in out.hours.iter_mut().zip(&m.hours) {
                *sum += ms
            }
            for t in &m.tracks {
                let (ms, plays) = part(t.ms, t.plays, &t.days);
                let sum = songs.entry(&t.id).or_insert((t, 0, 0));
                (sum.1, sum.2) = (sum.1 + ms, sum.2 + plays);
                (out.ms, out.plays) = (out.ms + ms, out.plays + plays)
            }
            for a in &m.artists {
                let (ms, plays) = part(a.ms, a.plays, &a.days);
                let sum = artists.entry(a.key.as_deref().unwrap_or(&a.name)).or_insert((a, 0, 0));
                (sum.1, sum.2) = (sum.1 + ms, sum.2 + plays)
            }
        }
        let art = |url: &Option<String>| url.as_deref().map(art_from_url).unwrap_or_default();
        let uri = |kind: &str, id: &Option<String>| id.as_ref().map(|id| format!("wavly:{kind}:{id}")).unwrap_or_default();
        let mut songs: Vec<_> = songs.into_values().filter(|s| s.1 > 0).collect();
        songs.sort_by(|a, b| (b.1, b.2, &a.0.id).cmp(&(a.1, a.2, &b.0.id)));
        out.songs = songs
            .into_iter()
            .take(10)
            .map(|(t, ms, plays)| {
                let track = Track {
                    uri: format!("wavly:track:{}", t.id),
                    title: t.title.clone(),
                    artist_names: t.artist.clone(),
                    artists: vec![ArtistRef { uri: uri("artist", &t.artist_id), name: t.artist.clone() }],
                    album: t.album.as_ref().map(|name| AlbumRef { uri: uri("album", &t.album_id), name: name.clone() }),
                    art: art(&t.art),
                    playable: true,
                    ..Default::default()
                };
                (track, ms, plays)
            })
            .collect();
        let top = artists.into_values().filter(|a| a.1 > 0).max_by(|a, b| (a.1, a.2, &b.0.name).cmp(&(b.1, b.2, &a.0.name)));
        out.top_artist = top.map(|(a, ms, plays)| (ArtistRef { uri: uri("artist", &a.id), name: a.name.clone() }, art(&a.art), ms, plays));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: &str, artist: &str) -> Track {
        Track {
            uri: format!("wavly:track:{id}"),
            title: id.into(),
            artist_names: artist.into(),
            artists: vec![ArtistRef { uri: String::new(), name: artist.into() }],
            duration_ms: 200_000,
            ..Default::default()
        }
    }

    #[test]
    fn a_play_counts_once_and_periods_add_up() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("listening.json");
        let replay = Replay::open(&path);
        // 23 December 2026, 21:15.
        let now = 1_798_060_500_000;
        for _ in 0..30 {
            replay.heard(&song("one", "Tulus"), 5_000, now)
        }
        for _ in 0..4 {
            replay.heard(&song("two", "Hindia"), 5_000, now)
        }
        for _ in 0..40 {
            replay.heard(&song("old", "Hindia"), 5_000, now - 40 * DAY)
        }
        replay.heard(&Track { uri: "wavly:local:x".into(), ..Default::default() }, 5_000, now);

        let month = replay.summary(Period::Month, now);
        assert_eq!((month.ms, month.plays), (170_000, 1), "20 seconds are not a play yet");
        assert_eq!(month.songs.iter().map(|s| s.0.title.as_str()).collect::<Vec<_>>(), ["one", "two"]);
        assert_eq!(month.top_artist.unwrap().0.name, "Tulus");
        assert_eq!(month.hours[21], 170_000);
        assert_eq!(replay.summary(Period::Week, now).ms, 170_000);
        let year = replay.summary(Period::Year, now);
        assert_eq!((year.ms, year.plays), (370_000, 2));
        assert_eq!(year.top_artist.unwrap().0.name, "Hindia");

        // What was written is what a new start finds. The last seconds after a save may be missing.
        let again = Replay::open(&path).summary(Period::All, now);
        assert_eq!(again.plays, 2);
        assert!((370_000 - SAVE_EVERY..=370_000).contains(&again.ms), "{}", again.ms);
    }
}
