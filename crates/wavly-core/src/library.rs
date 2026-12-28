//! The listener's own library: liked songs, history, playlists and saved albums or artists.
//!
//! The file has the format of the web and Tauri versions of Wavly (`localLibrary.ts`), so the
//! library of an installed Wavly is taken over on the first start. That one is only read.

use crate::artist_names::shown;
use crate::catalog::{
    art_from_url, join_artists, AlbumRef, ArtistRef, ImageSet, LibraryItem, LibraryKind, LibraryV3, PlaylistPage,
    Track, COLLECTION_TRACKS_URI,
};
use crate::error::CoreError;
use crate::replay::Replay;
use crate::user_data::{data_dir, iso, now_ms, save_file};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

const MAX_HISTORY: usize = 100;
/// Marks a playlist that lives here, not on YouTube.
const OWN: &str = "wavly:playlist:my.";

/// The phone and the web write null where a value is missing.
fn or_default<'de, T: Default + Deserialize<'de>, D: serde::Deserializer<'de>>(d: D) -> Result<T, D::Error> {
    Ok(Option::deserialize(d)?.unwrap_or_default())
}
/// Whole seconds without a fraction, as JavaScript writes them.
fn seconds<S: serde::Serializer>(v: &Option<f64>, s: S) -> Result<S::Ok, S::Error> {
    match v {
        Some(v) if v.fract() == 0. && *v >= 0. => s.serialize_u64(*v as u64),
        Some(v) => s.serialize_f64(*v),
        None => s.serialize_none(),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Named {
    #[serde(deserialize_with = "or_default")]
    name: String,
    id: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct StoredTrack {
    video_id: String,
    #[serde(deserialize_with = "or_default")]
    title: String,
    #[serde(deserialize_with = "or_default")]
    artists: Vec<Named>,
    album: Option<Named>,
    #[serde(serialize_with = "seconds")]
    duration_sec: Option<f64>,
    #[serde(deserialize_with = "or_default")]
    explicit: bool,
    thumbnail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    played_at: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    added_at: Option<u64>,
    #[serde(flatten)]
    rest: Map<String, Value>,
}

impl StoredTrack {
    fn from(t: &Track) -> Option<Self> {
        let tail = |uri: &str| uri.rsplit(':').next().filter(|id| !id.is_empty()).map(str::to_owned);
        Some(Self {
            video_id: t.uri.strip_prefix("wavly:track:")?.into(),
            title: t.title.clone(),
            artists: t.artists.iter().map(|a| Named { name: a.name.clone(), id: tail(&a.uri) }).collect(),
            album: t.album.as_ref().map(|a| Named { name: a.name.clone(), id: tail(&a.uri) }),
            duration_sec: (t.duration_ms > 0).then_some(t.duration_ms as f64 / 1000.),
            explicit: t.explicit,
            thumbnail: t.art.pick(544),
            ..Default::default()
        })
    }
    fn track(&self) -> Track {
        let uri = |kind: &str, id: &Option<String>| id.as_ref().map(|id| format!("wavly:{kind}:{id}")).unwrap_or_default();
        let artists: Vec<_> = self.artists.iter().map(|a| ArtistRef { uri: uri("artist", &a.id), name: shown(&a.name, a.id.as_deref().unwrap_or_default()) }).collect();
        Track {
            uri: format!("wavly:track:{}", self.video_id),
            title: self.title.clone(),
            artist_names: join_artists(&artists),
            artists,
            album: self.album.as_ref().map(|a| AlbumRef { uri: uri("album", &a.id), name: a.name.clone() }),
            duration_ms: self.duration_sec.map_or(0, |s| (s * 1000.) as u64),
            art: self.thumbnail.as_deref().map(art_from_url).unwrap_or_default(),
            explicit: self.explicit,
            playable: true,
            added_at: self.added_at.map(iso).unwrap_or_default(),
            ..Default::default()
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct StoredPlaylist {
    id: String,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    cover_image: Option<String>,
    #[serde(deserialize_with = "or_default")]
    tracks: Vec<StoredTrack>,
    #[serde(deserialize_with = "or_default")]
    created_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    updated_at: Option<u64>,
    #[serde(flatten)]
    rest: Map<String, Value>,
}

impl StoredPlaylist {
    fn uri(&self) -> String {
        format!("{OWN}{}", self.id)
    }
    fn stamp(&self) -> u64 {
        self.updated_at.unwrap_or(self.created_at).max(1)
    }
    fn art(&self) -> ImageSet {
        let cover = self.cover_image.as_deref().filter(|c| c.starts_with("https://"));
        if let Some(url) = cover {
            return art_from_url(url);
        }
        let mut arts: Vec<&str> = Vec::new();
        for url in self.tracks.iter().filter_map(|t| t.thumbnail.as_deref()) {
            if arts.len() < 4 && !arts.contains(&url) { arts.push(url) }
        }
        let mut art = arts.first().map(|url| art_from_url(url)).unwrap_or_default();
        if arts.len() == 4 { art.tiles = arts.into_iter().map(art_from_url).collect() }
        art
    }
}

/// An album, artist or playlist of YouTube Music that was saved here.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Saved {
    uri: String,
    name: String,
    subtitle: String,
    thumbnail: Option<String>,
    added_at: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Stored {
    liked: Vec<StoredTrack>,
    history: Vec<StoredTrack>,
    playlists: Vec<StoredPlaylist>,
    liked_at: HashMap<String, u64>,
    unliked_at: HashMap<String, u64>,
    deleted_playlist_ids: HashMap<String, u64>,
    saved: Vec<Saved>,
    pins: Vec<String>,
    #[serde(flatten)]
    rest: Map<String, Value>,
}

pub enum Position {
    Top,
    Bottom,
    /// Uid of the row it goes before or after.
    Before(String),
    After(String),
}

pub struct Library {
    pub replay: Replay,
    path: PathBuf,
    state: Mutex<Stored>,
    /// Counts the changes.
    revision: AtomicU64,
}

/// The library here and the one of the account, brought together.
pub struct Merged {
    /// What belongs in the account now.
    pub data: Value,
    /// It is not what is in the account. Minutes listened alone do not count.
    pub differs: bool,
    /// The library here is another one than before.
    pub changed: bool,
    pub revision: u64,
}

/// A list of the account. One that cannot be read must stop everything: writing the rest back
/// would lose it on every device.
fn part<T: Default + serde::de::DeserializeOwned>(data: &Value, key: &str) -> Result<T, CoreError> {
    match &data[key] {
        Value::Null => Ok(T::default()),
        v => Ok(serde_json::from_value(v.clone())?),
    }
}
/// The later time of both.
fn latest(a: &HashMap<String, u64>, b: &HashMap<String, u64>) -> HashMap<String, u64> {
    let mut out = a.clone();
    for (k, v) in b {
        let at = out.entry(k.clone()).or_default();
        *at = (*at).max(*v)
    }
    out
}
/// Without what is null: one device writes it, another leaves it out.
fn bare(v: &Value) -> Value {
    match v {
        Value::Object(o) => o.iter().filter(|(_, v)| !v.is_null()).map(|(k, v)| (k.clone(), bare(v))).collect(),
        Value::Array(l) => l.iter().map(bare).collect(),
        v => v.clone(),
    }
}
/// Each song once, where it comes first.
fn once(lists: [&[StoredTrack]; 2]) -> Vec<StoredTrack> {
    let mut seen = std::collections::HashSet::new();
    lists.into_iter().flatten().filter(|t| !t.video_id.is_empty() && seen.insert(t.video_id.as_str())).cloned().collect()
}
/// The same playlist from two devices. The newer one wins, but keeps what only the other knows.
fn newer(far: StoredPlaylist, far_raw: &Value, here: StoredPlaylist) -> StoredPlaylist {
    let (far_wins, cover_known) = (far.stamp() > here.stamp(), !far_raw["coverImage"].is_null() || far_raw.get("coverImage").is_some());
    let (mut win, other) = if far_wins { (far, here) } else { (here, far) };
    win.description = win.description.or(other.description);
    if far_wins && !cover_known {
        win.cover_image = win.cover_image.or(other.cover_image)
    }
    for (k, v) in other.rest {
        let at = win.rest.entry(k).or_insert(Value::Null);
        if at.is_null() { *at = v }
    }
    win
}

fn missing() -> CoreError {
    CoreError::Status { status: 404, body: "not in the library".into() }
}

/// Rows have no id of their own, so it is made from where the row is and what is in it.
fn uid(index: usize, id: &str) -> String {
    format!("{index}.{id}")
}
fn row(tracks: &[StoredTrack], uid: &str) -> Option<usize> {
    let (index, id) = uid.split_once('.')?;
    let index = index.parse::<usize>().ok()?;
    if tracks.get(index).is_some_and(|t| t.video_id == id) {
        return Some(index);
    }
    tracks.iter().position(|t| t.video_id == id)
}

fn stored(tracks: &[Track]) -> Vec<StoredTrack> {
    tracks.iter().filter_map(StoredTrack::from).map(|t| StoredTrack { added_at: Some(now_ms()), ..t }).collect()
}

impl Library {
    /// `%APPDATA%\Wavly\library.json` of the Tauri version.
    fn previous() -> Option<PathBuf> {
        Some(PathBuf::from(std::env::var_os("APPDATA")?).join("Wavly").join("library.json"))
    }

    pub fn open_default() -> Self {
        Self::open(&data_dir().join("library.json"), Self::previous().as_deref())
    }

    /// A file that cannot be read is put aside, never overwritten.
    pub fn open(path: &Path, previous: Option<&Path>) -> Self {
        let read = |p: &Path| std::fs::read(p).ok();
        let state = match read(path) {
            Some(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|_| {
                let _ = std::fs::rename(path, path.with_extension(format!("{}.bak", now_ms())));
                Stored::default()
            }),
            None => previous.and_then(read).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default(),
        };
        Self { replay: Replay::open(&path.with_file_name("listening.json")), path: path.into(), state: Mutex::new(state), revision: AtomicU64::new(1) }
    }

    /// A file next to that of the library.
    pub fn file(&self, name: &str) -> PathBuf {
        self.path.with_file_name(name)
    }

    fn lock(&self) -> MutexGuard<'_, Stored> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Runs `edit` and keeps its result only if it could be written.
    fn edit<T>(&self, edit: impl FnOnce(&mut Stored) -> Result<T, CoreError>) -> Result<T, CoreError> {
        let mut state = self.lock();
        let mut next = state.clone();
        let out = edit(&mut next)?;
        save_file(&self.path, &serde_json::to_vec(&next)?)?;
        *state = next;
        self.revision.fetch_add(1, Ordering::Relaxed);
        Ok(out)
    }
    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Relaxed)
    }

    /// Brings the library of the account and this one together, by the rules of `localLibrary.ts`.
    /// `here_first`: the last songs were played on this device.
    pub fn merge(&self, account: &Value, here_first: bool) -> Result<Merged, CoreError> {
        let (liked, history): (Vec<StoredTrack>, Vec<StoredTrack>) = (part(account, "liked")?, part(account, "history")?);
        let playlists: Vec<StoredPlaylist> = part(account, "playlists")?;
        let maps = [part(account, "likedAt")?, part(account, "unlikedAt")?, part(account, "deletedPlaylistIds")?];
        let peers = self.replay.exchange(&account["listeningPeers"]);
        let mut changed = false;
        let mut data = if account.is_object() { account.clone() } else { serde_json::json!({}) };
        let join = |s: &mut Stored| {
            s.liked_at = latest(&s.liked_at, &maps[0]);
            s.unliked_at = latest(&s.unliked_at, &maps[1]);
            s.deleted_playlist_ids = latest(&s.deleted_playlist_ids, &maps[2]);
            let (likes, unlikes) = (&s.liked_at, &s.unliked_at);
            let at = |t: &StoredTrack| likes.get(&t.video_id).copied().unwrap_or(1);
            let mut all = once([&liked, &s.liked]);
            all.retain(|t| unlikes.get(&t.video_id).copied().unwrap_or(0) <= at(t));
            all.sort_by_key(|t| std::cmp::Reverse(at(t)));
            let mut heard = if here_first { once([&s.history, &history]) } else { once([&history, &s.history]) };
            heard.truncate(MAX_HISTORY);

            let mut lists: Vec<StoredPlaylist> = Vec::new();
            for here in std::mem::take(&mut s.playlists) {
                lists.push(match playlists.iter().position(|p| p.id == here.id) {
                    Some(n) => newer(playlists[n].clone(), &account["playlists"][n], here),
                    None => here,
                })
            }
            for far in &playlists {
                if lists.iter().all(|p| p.id != far.id) { lists.push(far.clone()) }
            }
            lists.retain(|p| !p.id.is_empty() && !p.name.is_empty() && s.deleted_playlist_ids.get(&p.id).copied().unwrap_or(0) < p.stamp());
            lists.sort_by_key(|p| std::cmp::Reverse(p.stamp()));
            (s.liked, s.history, s.playlists) = (all, heard, lists)
        };
        let mut state = self.lock();
        let mut next = state.clone();
        join(&mut next);
        for (key, value) in [
            ("liked", serde_json::to_value(&next.liked)?),
            ("history", serde_json::to_value(&next.history)?),
            ("playlists", serde_json::to_value(&next.playlists)?),
            ("likedAt", serde_json::to_value(&next.liked_at)?),
            ("unlikedAt", serde_json::to_value(&next.unliked_at)?),
            ("deletedPlaylistIds", serde_json::to_value(&next.deleted_playlist_ids)?),
        ] {
            data[key] = value
        }
        let differs = bare(&data) != bare(account);
        data["listeningPeers"] = peers;
        if (&next.liked, &next.history, &next.playlists) != (&state.liked, &state.history, &state.playlists) {
            save_file(&self.path, &serde_json::to_vec(&next)?)?;
            *state = next;
            changed = true;
        }
        Ok(Merged { data, differs, changed, revision: self.revision() })
    }

    /// A playlist from here as a row of the shared ones, with its id and that of its link.
    pub fn shared(&self, uri: &str) -> Option<(String, Option<String>, Value)> {
        let s = self.lock();
        let p = s.playlists.iter().find(|p| p.uri() == uri)?;
        let row = serde_json::json!({
            "name": p.name, "description": p.description.as_deref().unwrap_or(""), "cover_image": p.cover_image, "tracks": p.tracks, "is_public": true,
        });
        Some((p.id.clone(), p.rest.get("shareId").and_then(Value::as_str).filter(|id| !id.is_empty()).map(str::to_owned), row))
    }
    pub fn set_shared(&self, uri: &str, link: &str) -> Result<(), CoreError> {
        self.playlist(uri, |p| {
            p.rest.insert("shareId".into(), link.into());
            p.rest.insert("isPublic".into(), true.into());
            Ok(())
        })
    }
    /// The page of a playlist somebody shared.
    pub fn shared_page(uri: &str, row: &Value, owner: &str) -> Option<PlaylistPage> {
        let p = StoredPlaylist {
            name: row["name"].as_str()?.into(),
            description: row["description"].as_str().map(str::to_owned),
            cover_image: row["cover_image"].as_str().map(str::to_owned),
            tracks: row["tracks"].as_array()?.iter().filter_map(|t| serde_json::from_value(t.clone()).ok()).collect(),
            ..Default::default()
        };
        let page = Self::page(uri, &p.name, p.description.as_deref().unwrap_or(""), p.art(), &p.tracks);
        Some(PlaylistPage { owner: owner.into(), owner_id: String::new(), ..page })
    }

    /// Everything in one file, in the format the web version exports.
    pub fn backup(&self) -> Vec<u8> {
        let s = self.lock();
        let all = serde_json::json!({
            "app": "Wavly", "schemaVersion": 1, "exportedAt": iso(now_ms()),
            "liked": s.liked, "history": s.history, "playlists": s.playlists,
        });
        serde_json::to_vec_pretty(&all).unwrap_or_default()
    }
    /// Adds what a backup has and this library has not. Returns the playlists and likes it added.
    pub fn restore(&self, bytes: &[u8]) -> Result<(usize, usize), CoreError> {
        let v: Value = serde_json::from_slice(bytes)?;
        let (liked, history, playlists): (Vec<StoredTrack>, Vec<StoredTrack>, Vec<StoredPlaylist>) = (part(&v, "liked")?, part(&v, "history")?, part(&v, "playlists")?);
        if liked.len() + history.len() + playlists.len() == 0 {
            return Err(missing());
        }
        self.edit(|s| {
            let now = now_ms();
            let (likes, lists) = (s.liked.len(), s.playlists.len());
            for t in &liked {
                if s.liked.iter().all(|x| x.video_id != t.video_id) { s.liked_at.insert(t.video_id.clone(), now); }
            }
            let old = std::mem::take(&mut s.liked);
            let new: Vec<_> = liked.into_iter().filter(|t| old.iter().all(|x| x.video_id != t.video_id)).collect();
            s.liked = once([&new, &old]);
            s.history = once([&s.history, &history]);
            s.history.truncate(MAX_HISTORY);
            for p in playlists.into_iter().rev().filter(|p| !p.id.is_empty() && !p.name.is_empty()) {
                if s.playlists.iter().all(|x| x.id != p.id) {
                    s.deleted_playlist_ids.remove(&p.id);
                    s.playlists.insert(0, StoredPlaylist { updated_at: Some(now), ..p })
                }
            }
            Ok((s.playlists.len() - lists, s.liked.len() - likes))
        })
    }
    /// Forgets the library on this device. The account keeps its own.
    pub fn clear(&self) -> Result<(), CoreError> {
        self.edit(|s| {
            *s = Stored::default();
            Ok(())
        })
    }

    pub fn contains(&self, uri: &str) -> bool {
        let s = self.lock();
        match uri.strip_prefix("wavly:track:") {
            Some(id) => s.liked.iter().any(|t| t.video_id == id),
            None => s.saved.iter().any(|x| x.uri == uri) || s.playlists.iter().any(|p| p.uri() == uri),
        }
    }

    pub fn like(&self, track: &Track, on: bool) -> Result<(), CoreError> {
        let stored = StoredTrack::from(track).ok_or_else(missing)?;
        self.edit(|s| {
            let id = stored.video_id.clone();
            s.liked.retain(|t| t.video_id != id);
            if on {
                s.liked_at.insert(id, now_ms());
                s.liked.insert(0, stored);
            } else {
                s.unliked_at.insert(id, now_ms());
            }
            Ok(())
        })
    }

    pub fn save(&self, item: &LibraryItem, on: bool) -> Result<(), CoreError> {
        self.edit(|s| {
            s.saved.retain(|x| x.uri != item.uri);
            if on {
                let saved = Saved {
                    uri: item.uri.clone(),
                    name: item.name.clone(),
                    subtitle: item.subtitle.clone(),
                    thumbnail: item.art.pick(544),
                    added_at: now_ms(),
                };
                s.saved.insert(0, saved)
            } else {
                s.pins.retain(|u| *u != item.uri)
            }
            Ok(())
        })
    }

    pub fn pin(&self, uri: &str, on: bool) -> Result<(), CoreError> {
        self.edit(|s| {
            s.pins.retain(|u| u != uri);
            if on {
                s.pins.push(uri.into())
            }
            Ok(())
        })
    }

    pub fn played(&self, track: &Track) -> Result<(), CoreError> {
        let Some(mut stored) = StoredTrack::from(track) else { return Ok(()) };
        stored.played_at = Some(now_ms());
        self.edit(|s| {
            s.history.retain(|t| t.video_id != stored.video_id);
            s.history.insert(0, stored);
            s.history.truncate(MAX_HISTORY);
            Ok(())
        })
    }

    pub fn create(&self, name: &str) -> Result<String, CoreError> {
        self.create_with(name, None, &[])
    }

    /// A playlist that has its songs from the start.
    pub fn create_with(&self, name: &str, cover: Option<String>, tracks: &[Track]) -> Result<String, CoreError> {
        self.edit(|s| {
            let now = now_ms();
            // One can be made in the same millisecond only by a script, but then it must still differ.
            let id = (0..).map(|n| format!("pl-{:x}-{n:x}", now)).find(|id| s.playlists.iter().all(|p| p.id != *id)).unwrap();
            let tracks = stored(tracks);
            let playlist = StoredPlaylist { id, name: name.into(), cover_image: cover, tracks, created_at: now, updated_at: Some(now), ..Default::default() };
            let uri = playlist.uri();
            s.playlists.insert(0, playlist);
            Ok(uri)
        })
    }

    fn playlist<T>(&self, uri: &str, edit: impl FnOnce(&mut StoredPlaylist) -> Result<T, CoreError>) -> Result<T, CoreError> {
        self.edit(|s| {
            let p = s.playlists.iter_mut().find(|p| p.uri() == uri).ok_or_else(missing)?;
            p.updated_at = Some(now_ms());
            edit(p)
        })
    }

    pub fn rename(&self, uri: &str, name: &str, description: &str) -> Result<(), CoreError> {
        self.playlist(uri, |p| {
            p.name = name.into();
            p.description = (!description.is_empty()).then(|| description.into());
            Ok(())
        })
    }

    pub fn delete(&self, uri: &str) -> Result<(), CoreError> {
        self.edit(|s| {
            let i = s.playlists.iter().position(|p| p.uri() == uri).ok_or_else(missing)?;
            s.deleted_playlist_ids.insert(s.playlists.remove(i).id, now_ms());
            s.pins.retain(|u| u != uri);
            Ok(())
        })
    }

    pub fn add(&self, uri: &str, track: &Track) -> Result<(), CoreError> {
        let mut stored = StoredTrack::from(track).ok_or_else(missing)?;
        stored.added_at = Some(now_ms());
        self.playlist(uri, |p| {
            p.tracks.push(stored);
            Ok(())
        })
    }

    /// Adds the songs that are not there yet.
    pub fn add_all(&self, uri: &str, tracks: &[Track]) -> Result<(), CoreError> {
        self.playlist(uri, |p| {
            let there: std::collections::HashSet<String> = p.tracks.iter().map(|t| t.video_id.clone()).collect();
            p.tracks.extend(stored(tracks).into_iter().filter(|t| !there.contains(&t.video_id)));
            Ok(())
        })
    }

    pub fn remove(&self, uri: &str, uid: &str) -> Result<(), CoreError> {
        self.playlist(uri, |p| {
            let i = row(&p.tracks, uid).ok_or_else(missing)?;
            p.tracks.remove(i);
            Ok(())
        })
    }

    pub fn move_track(&self, uri: &str, uid: &str, to: &Position) -> Result<(), CoreError> {
        self.playlist(uri, |p| {
            let from = row(&p.tracks, uid).ok_or_else(missing)?;
            let to = match to {
                Position::Top => 0,
                Position::Bottom => p.tracks.len(),
                Position::Before(u) => row(&p.tracks, u).ok_or_else(missing)?,
                Position::After(u) => row(&p.tracks, u).ok_or_else(missing)? + 1,
            };
            let track = p.tracks.remove(from);
            p.tracks.insert(if to > from { to - 1 } else { to }, track);
            Ok(())
        })
    }

    fn page(uri: &str, title: &str, description: &str, art: ImageSet, tracks: &[StoredTrack]) -> PlaylistPage {
        let list: Vec<Track> = tracks.iter().map(StoredTrack::track).collect();
        PlaylistPage {
            uri: uri.into(),
            title: title.into(),
            description: description.into(),
            owner: "You".into(),
            owner_id: "me".into(),
            art,
            color: None,
            uids: tracks.iter().enumerate().map(|(i, t)| uid(i, &t.video_id)).collect(),
            total_tracks: list.len() as u64,
            total_ms: list.iter().map(|t| t.duration_ms).sum(),
            tracks: list,
        }
    }

    pub fn liked(&self) -> PlaylistPage {
        let s = self.lock();
        let art = s.liked.first().and_then(|t| t.thumbnail.as_deref()).map(art_from_url).unwrap_or_default();
        let mut page = Self::page(COLLECTION_TRACKS_URI, "Liked Songs", "", art, &s.liked);
        for (track, stored) in page.tracks.iter_mut().zip(&s.liked) {
            track.added_at = s.liked_at.get(&stored.video_id).copied().map(iso).unwrap_or_default();
        }
        page
    }

    /// A playlist made here. `None` for the ones on YouTube.
    pub fn own(&self, uri: &str) -> Option<PlaylistPage> {
        let s = self.lock();
        let p = s.playlists.iter().find(|p| p.uri() == uri)?;
        Some(Self::page(uri, &p.name, p.description.as_deref().unwrap_or(""), p.art(), &p.tracks))
    }

    pub fn is_own(uri: &str) -> bool {
        uri.starts_with(OWN)
    }

    pub fn history(&self) -> Vec<Track> {
        self.lock().history.iter().map(StoredTrack::track).collect()
    }

    pub fn overview(&self) -> LibraryV3 {
        let s = self.lock();
        let mut items = vec![LibraryItem {
            uri: COLLECTION_TRACKS_URI.into(),
            kind: LibraryKind::LikedSongs,
            name: "Liked Songs".into(),
            count: Some(s.liked.len() as u64),
            pinned: true,
            ..Default::default()
        }];
        items.extend(s.playlists.iter().map(|p| LibraryItem {
            uri: p.uri(),
            kind: LibraryKind::Playlist,
            name: p.name.clone(),
            subtitle: "You".into(),
            art: p.art(),
            count: Some(p.tracks.len() as u64),
            added_at: iso(p.created_at),
            ..Default::default()
        }));
        items.extend(s.saved.iter().map(|x| LibraryItem {
            uri: x.uri.clone(),
            kind: match x.uri.split(':').nth(1) {
                Some("album") => LibraryKind::Album,
                Some("artist") => LibraryKind::Artist,
                _ => LibraryKind::Playlist,
            },
            name: x.name.clone(),
            subtitle: x.subtitle.clone(),
            art: x.thumbnail.as_deref().map(art_from_url).unwrap_or_default(),
            added_at: iso(x.added_at),
            ..Default::default()
        }));
        for item in &mut items {
            item.pinned |= s.pins.contains(&item.uri);
        }
        items.sort_by_key(|i| !i.pinned);
        LibraryV3 { total_count: items.len() as u64, items }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str) -> Track {
        Track { uri: format!("wavly:track:{id}"), title: id.into(), duration_ms: 1000, ..Default::default() }
    }
    fn ids(l: &Library, uri: &str) -> Vec<String> {
        l.own(uri).unwrap().tracks.into_iter().map(|t| t.title).collect()
    }

    #[test]
    fn takes_over_the_old_library_and_leaves_it_alone() {
        let dir = tempfile::tempdir().unwrap();
        let (new, old) = (dir.path().join("new.json"), dir.path().join("old.json"));
        let before = r#"{"liked":[],"history":[{"videoId":"BLQPNaBklGA","title":"Negoro Angin","artists":[{"name":"Denny Caknan","id":"UC1"}],
            "album":{"name":"Negoro Angin","id":"MPREb_1"},"durationSec":245,"explicit":false,"thumbnail":"https://x/a=w60-h60-l90-rj","index":null,"plays":null}],
            "playlists":[{"id":"pl-1","name":"Mine","tracks":[],"createdAt":5,"shareId":"abc","isPublic":true}],"likedAt":{},"future":1}"#;
        std::fs::write(&old, before).unwrap();
        let l = Library::open(&new, Some(&old));
        assert_eq!(l.history()[0].artist_names, "Denny Caknan");
        assert_eq!(l.history()[0].album.as_ref().unwrap().uri, "wavly:album:MPREb_1");
        l.add("wavly:playlist:my.pl-1", &track("a")).unwrap();
        assert_eq!(std::fs::read_to_string(&old).unwrap(), before);
        // What this version does not know is still there for the one that does.
        let saved: Value = serde_json::from_slice(&std::fs::read(&new).unwrap()).unwrap();
        assert_eq!((&saved["playlists"][0]["shareId"], &saved["future"]), (&"abc".into(), &1.into()));
        assert_eq!(ids(&Library::open(&new, None), "wavly:playlist:my.pl-1"), ["a"]);
    }

    #[test]
    fn a_broken_file_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        std::fs::write(&path, "{broken").unwrap();
        Library::open(&path, None).like(&track("a"), true).unwrap();
        let kept = std::fs::read_dir(dir.path()).unwrap().flatten().any(|e| std::fs::read(e.path()).unwrap() == b"{broken");
        assert!(kept);
    }

    #[test]
    fn moves_and_removes_the_right_one_of_two_equal_rows() {
        let dir = tempfile::tempdir().unwrap();
        let l = Library::open(&dir.path().join("l.json"), None);
        let p = l.create("Mix").unwrap();
        for id in ["a", "b", "a", "c"] {
            l.add(&p, &track(id)).unwrap()
        }
        l.move_track(&p, "0.a", &Position::After("1.b".into())).unwrap();
        assert_eq!(ids(&l, &p), ["b", "a", "a", "c"]);
        l.move_track(&p, "3.c", &Position::Top).unwrap();
        l.remove(&p, "3.a").unwrap();
        assert_eq!(ids(&l, &p), ["c", "b", "a"]);
        assert!(l.remove(&p, "0.zzz").is_err());
        l.delete(&p).unwrap();
        assert!(l.own(&p).is_none());
    }

    #[test]
    fn two_devices_end_up_with_the_same_library() {
        let dir = tempfile::tempdir().unwrap();
        let open = |n: &str| Library::open(&dir.path().join(n).join("library.json"), None);
        let (laptop, phone) = (open("laptop"), open("phone"));
        let sync = |l: &Library, account: &Value, first: bool| { let m = l.merge(account, first).unwrap(); if m.differs { m.data } else { account.clone() } };
        let wait = || std::thread::sleep(std::time::Duration::from_millis(3));
        let p = laptop.create_with("Mix", None, &[track("a")]).unwrap();
        laptop.like(&track("x"), true).unwrap();
        laptop.like(&track("y"), true).unwrap();
        let mut account = sync(&laptop, &Value::Null, false);
        account["future"] = 1.into();
        account = sync(&phone, &account, false);
        assert_eq!(ids(&phone, &p), ["a"]);
        assert!(!phone.merge(&account, false).unwrap().differs, "nothing new, nothing to send");

        // Both go on alone, and meet again.
        wait();
        phone.like(&track("x"), false).unwrap();
        phone.add(&p, &track("b")).unwrap();
        laptop.played(&track("h")).unwrap();
        let q = laptop.create("Other").unwrap();
        account = sync(&phone, &account, true);
        account = sync(&laptop, &account, true);
        account = sync(&phone, &account, false);
        for l in [&laptop, &phone] {
            assert_eq!(ids(l, &p), ["a", "b"]);
            assert_eq!(l.liked().tracks.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["y"], "taking a like back counts everywhere");
            assert!(l.own(&q).is_some() && l.history().len() == 1);
        }
        wait();
        laptop.delete(&p).unwrap();
        account = sync(&laptop, &account, true);
        account = sync(&phone, &account, false);
        assert!(phone.own(&p).is_none(), "a deleted playlist does not come back");
        assert_eq!(account["future"], 1, "what this version does not know stays");
        // Something unreadable must not be replaced.
        account["liked"] = serde_json::json!([{ "videoId": 5 }]);
        assert!(phone.merge(&account, false).is_err());
    }

    #[test]
    fn a_backup_adds_what_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let l = Library::open(&dir.path().join("l.json"), None);
        l.create_with("Mix", None, &[track("a")]).unwrap();
        l.like(&track("x"), true).unwrap();
        let backup = l.backup();
        assert_eq!(l.restore(&backup).unwrap(), (0, 0));
        l.clear().unwrap();
        assert_eq!(l.restore(&backup).unwrap(), (1, 1));
        assert!(l.restore(b"{}").is_err() && l.restore(b"no").is_err());
    }

    #[test]
    fn an_import_can_go_on_later() {
        let dir = tempfile::tempdir().unwrap();
        let l = Library::open(&dir.path().join("l.json"), None);
        let p = l.create_with("Hits", Some("https://x/cover.jpg".into()), &[track("a"), track("b")]).unwrap();
        l.add_all(&p, &[track("b"), track("c")]).unwrap();
        assert_eq!(ids(&Library::open(&dir.path().join("l.json"), None), &p), ["a", "b", "c"]);
    }

    #[test]
    fn likes_newest_first_and_counts_them_once() {
        let dir = tempfile::tempdir().unwrap();
        let l = Library::open(&dir.path().join("l.json"), None);
        for id in ["a", "b", "a"] {
            l.like(&track(id), true).unwrap()
        }
        assert_eq!(l.liked().tracks.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        l.like(&track("a"), false).unwrap();
        assert!(!l.contains("wavly:track:a") && l.contains("wavly:track:b"));
    }
}
