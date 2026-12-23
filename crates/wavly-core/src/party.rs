//! Listen Together: the client of the party server. `backend/README.md` of the Wavly repository is
//! the contract, and the phone and the web speak it too.
//!
//! Nothing here acts on "play now". The server holds a position and the time on its clock when that
//! was true. Each device measures how far its own clock is off, so it can tell at any moment where
//! it ought to be. What binds that to the player is in `wavly-player/src/together.rs`.

use crate::catalog::{art_from_url, ArtistRef, Track};
use base64::{prelude::BASE64_STANDARD, Engine};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

/// The server parties are made on when the listener named none. Set while building.
pub const SERVER: &str = match option_env!("WAVLY_PARTY_SERVER") {
    Some(server) => server,
    None => "",
};
/// Songs a party keeps waiting. The server drops the rest.
pub const UPCOMING: usize = 25;
const TRACK: &str = "wavly:track:";

// ----- what is on the wire -----

/// A song as the party knows it: enough to name it and to show it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Song {
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub thumbnail_url: Option<String>,
    pub duration_ms: Option<u64>,
    pub from_autoplay: bool,
}
impl Song {
    /// Files on this device are nothing the others could play.
    pub fn of(t: &Track, from_autoplay: bool) -> Option<Self> {
        Some(Self {
            video_id: t.uri.strip_prefix(TRACK)?.into(),
            title: t.title.clone(),
            artist: t.artist_names.clone(),
            thumbnail_url: t.art.pick(544).filter(|u| u.starts_with("https://")),
            duration_ms: Some(t.duration_ms).filter(|ms| *ms > 0),
            from_autoplay,
        })
    }
    pub fn uri(&self) -> String {
        format!("{TRACK}{}", self.video_id)
    }
    pub fn track(&self) -> Track {
        Track {
            uri: self.uri(),
            title: self.title.clone(),
            artists: vec![ArtistRef { name: self.artist.clone(), ..Default::default() }],
            artist_names: self.artist.clone(),
            duration_ms: self.duration_ms.unwrap_or_default(),
            art: art_from_url(self.thumbnail_url.as_deref().unwrap_or_default()),
            playable: true,
            ..Default::default()
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Member {
    pub member_id: String,
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub is_host: bool,
    /// Holding a connection right now. Without one they are still in the party for a while.
    pub connected: bool,
}

/// Where the party is: at `position_ms` when the clock of the server says `anchor_ms`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Playback {
    /// Only climbs. A state older than the last one is dropped.
    pub seq: i64,
    pub track: Option<Song>,
    pub queue_seq: i64,
    pub queue_index: i64,
    pub is_playing: bool,
    pub position_ms: u64,
    pub anchor_ms: i64,
    pub started_by_name: Option<String>,
    pub autoplay_enabled: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Queue {
    pub seq: i64,
    pub index: i64,
    pub items: Vec<Song>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Snapshot {
    code: String,
    max_members: usize,
    host_only_control: bool,
    members: Vec<Member>,
    playback: Playback,
    queue: Queue,
}

#[derive(Deserialize)]
struct Membership {
    token: String,
    you: Member,
    party: Snapshot,
}

/// Who is in a party, before joining it.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Preview {
    pub host_name: String,
    pub member_count: usize,
    pub max_members: usize,
    pub is_full: bool,
}

/// Something somebody did, for the list on the page of the party.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Activity {
    pub action: String,
    pub by: String,
    pub detail: String,
}

// ----- the clock -----

/// Milliseconds on a clock that never jumps, which that of the system may.
fn local_ms() -> i64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as i64
}

/// How far the server's clock is from this one, as NTP finds it out. The error of a sample is at
/// most half its round trip, so the quickest of the last few counts.
#[derive(Clone, Debug, Default)]
struct Clock(VecDeque<(i64, i64, i64)>);
impl Clock {
    fn record(&mut self, sent: i64, server: i64, now: i64) {
        let trip = (now - sent).max(0);
        self.0.retain(|s| now - s.2 < 120_000);
        self.0.push_back((trip, server - (sent + trip / 2), now));
        if self.0.len() > 12 {
            self.0.pop_front();
        }
    }
    fn best(&self) -> Option<(i64, i64, i64)> {
        self.0.iter().min_by_key(|s| s.0).copied()
    }
    fn server(&self, now: i64) -> Option<i64> {
        self.best().map(|s| now + s.1)
    }
}

// ----- the party as this device sees it -----

#[derive(Clone, Debug, Default)]
pub struct State {
    /// `None` outside of a party.
    pub code: Option<String>,
    pub server: String,
    pub you: Member,
    pub members: Vec<Member>,
    pub max_members: usize,
    pub host_only: bool,
    pub playback: Playback,
    /// Apart from `playback`, as it arrives: only when it changed.
    pub queue: Queue,
    /// The connection stands.
    pub live: bool,
    pub activity: VecDeque<Activity>,
    clock: Clock,
    token: String,
}
impl State {
    /// A listener in a party that only its host controls.
    pub fn locked(&self) -> bool {
        self.code.is_some() && self.host_only && !self.you.is_host
    }
    /// The clock is measured, so times can be trusted.
    pub fn synced(&self) -> bool {
        self.live && self.clock.best().is_some()
    }
    pub fn round_trip(&self) -> Option<i64> {
        self.clock.best().map(|s| s.0)
    }
    /// Where the song ought to be now.
    pub fn position(&self) -> u64 {
        self.position_at(local_ms())
    }
    fn position_at(&self, now: i64) -> u64 {
        let p = &self.playback;
        let since = self.clock.server(now).filter(|_| p.is_playing).map_or(0, |s| (s - p.anchor_ms).max(0));
        let end = p.track.as_ref().and_then(|t| t.duration_ms).unwrap_or(u64::MAX);
        (p.position_ms + since as u64).min(end)
    }
    /// How long until the start everybody waits for.
    pub fn until_start(&self) -> Duration {
        let wait = self.clock.server(local_ms()).filter(|_| self.playback.is_playing).map_or(0, |s| self.playback.anchor_ms - s);
        Duration::from_millis(wait.max(0) as u64)
    }
    /// The place of the song that plays. A queue keeps what was played, so a song can be in it
    /// twice: the server's index counts, then the nearest copy, ahead before behind.
    pub fn at(&self) -> Option<usize> {
        let id = &self.playback.track.as_ref()?.video_id;
        let hint = if self.playback.queue_seq == self.queue.seq { self.playback.queue_index } else { self.queue.index };
        let far = |i: usize| if i as i64 >= hint { i as i64 - hint } else { (hint - i as i64) * 2 + 1 };
        self.queue.items.iter().enumerate().filter(|(_, s)| s.video_id == *id).map(|(i, _)| i).min_by_key(|i| far(*i))
    }
    pub fn upcoming(&self) -> &[Song] {
        self.at().map_or(&[], |n| &self.queue.items[n + 1..])
    }
    /// The one member who does what must happen once: the host, or whoever stands in while that is
    /// away. Nobody stands in for a host who locked the party.
    pub fn leads(&self) -> bool {
        let here = || self.members.iter().filter(|m| m.connected);
        let host = here().find(|m| m.is_host);
        let lead = host.or_else(|| here().filter(|_| !self.host_only).min_by(|a, b| a.member_id.cmp(&b.member_id)));
        lead.is_some_and(|m| m.member_id == self.you.member_id)
    }
    /// Where others find this party, for the clipboard.
    pub fn invite(&self) -> String {
        let code = self.code.as_deref().unwrap_or_default();
        let own = if self.server == SERVER { String::new() } else { format!("?server={}", crate::account::percent(&self.server)) };
        format!("{}/invite/{code}{own}", crate::account::WEB)
    }
    fn adopt(&mut self, p: Snapshot) {
        self.members = p.members;
        self.max_members = p.max_members;
        self.host_only = p.host_only_control;
        self.playback = p.playback;
        self.queue = p.queue;
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// No address of a server is known.
    NoServer,
    Offline,
    /// There is no party with this code, or not any more.
    Gone,
    Full,
    /// The host removed this device.
    Kicked,
    /// What the server says about it.
    Refused(String),
}

/// Six letters and digits, however they were typed.
pub fn clean_code(raw: &str) -> Option<String> {
    let code: String = raw.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_uppercase()).collect();
    (code.len() == 6).then_some(code)
}
/// The address of a server, however it was typed.
pub fn clean_server(raw: &str) -> Option<String> {
    let raw = raw.trim().trim_end_matches('/');
    let url = if raw.starts_with("http://") || raw.starts_with("https://") { raw.to_owned() } else { format!("https://{raw}") };
    reqwest::Url::parse(&url).ok().filter(|u| !raw.is_empty() && u.host_str().is_some()).map(|_| url)
}
/// The code in an invite, with the server it names: a link of the site, `wavly://party/CODE`, or
/// the page of a server of one's own.
pub fn parse_invite(raw: &str) -> Option<(String, Option<String>)> {
    let url = reqwest::Url::parse(raw.trim()).ok()?;
    let server = url.query_pairs().find(|q| q.0 == "server").and_then(|q| clean_server(&q.1));
    let code = match url.scheme() {
        "wavly" if url.host_str() == Some("party") => url.path().trim_matches('/').to_owned(),
        "https" | "http" => url.path().strip_prefix("/invite/")?.to_owned(),
        _ => return None,
    };
    Some((clean_code(&code)?, server))
}

#[derive(Clone, Default)]
pub struct Party(Arc<Inner>);
#[derive(Default)]
struct Inner {
    state: Mutex<State>,
    /// Where frames for the server go while there is a connection.
    out: Mutex<Option<UnboundedSender<Value>>>,
    task: Mutex<Option<tokio::task::AbortHandle>>,
    changed: tokio::sync::Notify,
    notes: Mutex<VecDeque<Trouble>>,
    /// Parties this device was removed from. Their door stays shut until Wavly starts again.
    kicked: Mutex<HashSet<String>>,
    /// What the server knows this device by, new with every start.
    device: OnceLock<String>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    SystemRandom::new().fill(&mut bytes).expect("the system has random numbers");
    bytes
}
/// The upgrade to a WebSocket is a matter of HTTP/1.1.
fn http() -> &'static reqwest::Client {
    static HTTP: OnceLock<reqwest::Client> = OnceLock::new();
    HTTP.get_or_init(|| reqwest::Client::builder().http1_only().connect_timeout(Duration::from_secs(10)).build().unwrap_or_default())
}

async fn answer(request: reqwest::RequestBuilder) -> Result<Value, Trouble> {
    let r = request.timeout(Duration::from_secs(20)).send().await.map_err(|_| Trouble::Offline)?;
    let status = r.status();
    let body: Value = r.json().await.unwrap_or_default();
    match status.as_u16() {
        200..=299 => Ok(body),
        404 => Err(Trouble::Gone),
        409 => Err(Trouble::Full),
        500.. => Err(Trouble::Offline),
        _ => Err(Trouble::Refused(body["message"].as_str().unwrap_or_default().into())),
    }
}

impl Party {
    pub fn state(&self) -> State {
        lock(&self.0.state).clone()
    }
    /// Reads without a copy.
    pub fn with<T>(&self, read: impl FnOnce(&State) -> T) -> T {
        read(&lock(&self.0.state))
    }
    pub fn active(&self) -> bool {
        self.with(|s| s.code.is_some())
    }
    fn device(&self) -> &str {
        self.0.device.get_or_init(|| random::<16>().map(|b| format!("{b:02x}")).concat())
    }
    fn edit(&self, change: impl FnOnce(&mut State)) {
        change(&mut lock(&self.0.state));
        self.0.changed.notify_waiters()
    }
    /// Waits until something changed.
    pub async fn changed(&self) {
        self.0.changed.notified().await
    }
    /// What the listener should hear of, each once.
    pub fn news(&self) -> Option<Trouble> {
        lock(&self.0.notes).pop_front()
    }
    pub fn tell(&self, t: Trouble) {
        lock(&self.0.notes).push_back(t)
    }

    // ----- coming and going -----

    /// Starts a party on `server` as `name`, and returns its code.
    pub async fn create(&self, server: &str, name: &str, picture: Option<&str>, autoplay: bool) -> Result<String, Trouble> {
        let server = clean_server(server).ok_or(Trouble::NoServer)?;
        let body = json!({ "userId": self.device(), "deviceId": self.device(), "displayName": name, "avatarUrl": picture, "autoplayEnabled": autoplay });
        let v = answer(http().post(format!("{server}/api/parties")).json(&body)).await?;
        self.enter(server, v).await
    }
    pub async fn join(&self, server: &str, code: &str, name: &str, picture: Option<&str>) -> Result<String, Trouble> {
        let server = clean_server(server).ok_or(Trouble::NoServer)?;
        if lock(&self.0.kicked).contains(code) {
            return Err(Trouble::Kicked);
        }
        let body = json!({ "userId": self.device(), "deviceId": self.device(), "displayName": name, "avatarUrl": picture });
        let v = answer(http().post(format!("{server}/api/parties/{code}/join")).json(&body)).await?;
        self.enter(server, v).await
    }
    pub async fn preview(server: &str, code: &str) -> Result<Preview, Trouble> {
        let server = clean_server(server).ok_or(Trouble::NoServer)?;
        let v = answer(http().get(format!("{server}/api/parties/{code}/preview"))).await?;
        serde_json::from_value(v).map_err(|_| Trouble::Offline)
    }
    async fn enter(&self, server: String, v: Value) -> Result<String, Trouble> {
        let m: Membership = serde_json::from_value(v).map_err(|_| Trouble::Offline)?;
        // Only now, as the new party said yes.
        self.leave().await;
        let code = m.party.code.clone();
        self.edit(|s| {
            *s = State { code: Some(code.clone()), server, you: m.you, token: m.token, ..Default::default() };
            s.adopt(m.party)
        });
        let me = self.clone();
        *lock(&self.0.task) = Some(tokio::spawn(async move { me.stay().await }).abort_handle());
        Ok(code)
    }
    /// Gives the place in the party up.
    pub async fn leave(&self) {
        let old = self.forget();
        if let Some(code) = old.code {
            let _ = answer(http().post(format!("{}/api/parties/{code}/leave", old.server)).bearer_auth(old.token)).await;
        }
    }
    fn forget(&self) -> State {
        if let Some(task) = lock(&self.0.task).take() {
            task.abort()
        }
        *lock(&self.0.out) = None;
        let old = std::mem::take(&mut *lock(&self.0.state));
        self.0.changed.notify_waiters();
        old
    }

    // ----- what members may do -----

    fn send(&self, frame: Value) {
        if let Some(out) = &*lock(&self.0.out) {
            let _ = out.send(frame);
        }
    }
    fn control(&self, action: &str, mut body: Value) {
        body["type"] = "control".into();
        body["action"] = action.into();
        self.send(body)
    }
    pub fn play(&self, ms: u64) {
        self.control("play", json!({ "positionMs": ms }))
    }
    pub fn pause(&self, ms: u64) {
        self.control("pause", json!({ "positionMs": ms }))
    }
    pub fn seek(&self, ms: u64) {
        self.control("seek", json!({ "positionMs": ms }))
    }
    /// `at` tells which copy in the queue is meant.
    pub fn set_track(&self, song: &Song, at: usize, ms: u64, playing: bool) {
        self.control("setTrack", json!({ "track": song, "queueIndex": at, "positionMs": ms, "isPlaying": playing }))
    }
    pub fn set_queue(&self, songs: &[Song], at: usize) {
        self.control("setQueue", json!({ "queue": songs, "queueIndex": at }))
    }
    pub fn add(&self, songs: &[Song], next: bool) {
        self.control("queueAdd", json!({ "tracks": songs, "playNext": next }))
    }
    pub fn clear(&self) {
        self.control("queueClear", json!({}))
    }
    /// Without the id of the song: the server would look for its first copy, which may be played.
    pub fn move_song(&self, from: usize, to: usize) {
        self.control("queueMove", json!({ "fromIndex": from, "toIndex": to }))
    }
    pub fn kick(&self, member: &str) {
        self.control("kick", json!({ "memberId": member }))
    }
    pub fn set_autoplay(&self, on: bool) {
        self.control("setAutoplay", json!({ "enabled": on }))
    }
    pub fn set_host_only(&self, on: bool) {
        self.control("setHostOnlyControl", json!({ "enabled": on }))
    }

    // ----- the connection -----

    /// Keeps a connection for as long as this device is in the party.
    async fn stay(self) {
        let mut wait = 1000;
        loop {
            let (server, code, token) = self.with(|s| (s.server.clone(), s.code.clone().unwrap_or_default(), s.token.clone()));
            match open(&server, &code, &token).await {
                Ok(io) => {
                    wait = 1000;
                    if let Err(over) = self.talk(io).await {
                        return self.end(over);
                    }
                }
                Err(Trouble::Offline) => (),
                // The party forgot this device, or was forgotten itself.
                Err(over) => return self.end(over),
            }
            *lock(&self.0.out) = None;
            self.edit(|s| {
                s.live = false;
                s.clock = Clock::default()
            });
            // Not all at once after the server was away.
            let pause = wait / 2 + u16::from_le_bytes(random()) as u64 % wait;
            tokio::time::sleep(Duration::from_millis(pause)).await;
            wait = (wait * 2).min(30_000)
        }
    }
    fn end(&self, why: Trouble) {
        // This runs in the task that `forget` would stop.
        *lock(&self.0.task) = None;
        let code = self.forget().code;
        if why == Trouble::Kicked {
            lock(&self.0.kicked).extend(code)
        }
        self.tell(why)
    }
    /// Passes frames both ways. `Err` if this device is out of the party.
    async fn talk(&self, io: reqwest::Upgraded) -> Result<(), Trouble> {
        let (mut reader, mut writer) = tokio::io::split(io);
        let (tx, mut rx) = unbounded_channel::<Value>();
        let (pong, mut pongs) = unbounded_channel::<Vec<u8>>();
        *lock(&self.0.out) = Some(tx);
        self.edit(|s| s.live = true);
        let read = async {
            let mut text = Vec::new();
            // The state is told every few seconds, so silence means that the line is dead.
            while let Ok(Ok((last, op, data))) = tokio::time::timeout(Duration::from_secs(25), read_frame(&mut reader)).await {
                match op {
                    0..=2 => {
                        if op > 0 {
                            text.clear()
                        }
                        text.extend(data);
                        if last {
                            if let Ok(v) = serde_json::from_slice(&text) {
                                self.frame(v, local_ms())?
                            }
                        }
                    }
                    8 => break,
                    9 => drop(pong.send(data)),
                    _ => (),
                }
            }
            Ok(())
        };
        let write = async {
            loop {
                let done = tokio::select! {
                    Some(v) = rx.recv() => write_frame(&mut writer, 1, v.to_string().as_bytes()).await,
                    Some(data) = pongs.recv() => write_frame(&mut writer, 10, &data).await,
                    else => return,
                };
                if done.is_err() {
                    return;
                }
            }
        };
        // A few at once make the first seconds right, then a trickle keeps up with the drift.
        let measure = async {
            for n in 0u32.. {
                self.send(json!({ "type": "ping", "clientMs": local_ms() }));
                tokio::time::sleep(Duration::from_millis(if n < 4 { 300 } else { 15_000 })).await
            }
        };
        tokio::select! {
            over = read => over,
            _ = write => Ok(()),
            _ = measure => Ok(()),
        }
    }
    fn frame(&self, mut v: Value, now: i64) -> Result<(), Trouble> {
        fn part<T: serde::de::DeserializeOwned>(v: &mut Value, key: &str) -> Option<T> {
            serde_json::from_value(v[key].take()).ok()
        }
        let kind = v["type"].as_str().unwrap_or_default().to_owned();
        match kind.as_str() {
            "welcome" => {
                let (you, party) = (part::<Member>(&mut v, "you"), part::<Snapshot>(&mut v, "party"));
                self.edit(|s| {
                    s.you = you.unwrap_or(std::mem::take(&mut s.you));
                    if let Some(p) = party {
                        s.adopt(p)
                    }
                })
            }
            "pong" => {
                if let (Some(sent), Some(server)) = (v["clientMs"].as_i64(), v["serverMs"].as_i64()) {
                    self.edit(|s| s.clock.record(sent, server, now))
                }
            }
            "state" => {
                let Some(p) = part::<Playback>(&mut v, "playback") else { return Ok(()) };
                let mut stale = false;
                self.edit(|s| {
                    // Two who press at once settle on one state instead of taking turns.
                    if p.seq >= s.playback.seq {
                        stale = p.queue_seq != s.queue.seq;
                        s.playback = p
                    }
                });
                // A queue that got lost is noticed here, a few seconds later at most.
                if stale {
                    self.send(json!({ "type": "syncQueue" }))
                }
            }
            "queue" => {
                if let Some(q) = part::<Queue>(&mut v, "queue") {
                    self.edit(|s| if q.seq >= s.queue.seq { s.queue = q })
                }
            }
            "members" => {
                let Some(members) = part::<Vec<Member>>(&mut v, "members") else { return Ok(()) };
                self.edit(|s| {
                    // The only place that tells of a new host.
                    if let Some(you) = members.iter().find(|m| m.member_id == s.you.member_id) {
                        s.you = you.clone()
                    }
                    s.members = members;
                    s.max_members = v["maxMembers"].as_u64().map_or(s.max_members, |n| n as usize);
                    s.host_only = v["hostOnlyControl"].as_bool().unwrap_or(s.host_only)
                })
            }
            "activity" => {
                if let Some(a) = serde_json::from_value::<Activity>(v).ok().filter(|a| !a.by.is_empty()) {
                    self.edit(|s| {
                        s.activity.push_front(a);
                        s.activity.truncate(8)
                    })
                }
            }
            "error" => match v["error"].as_str().unwrap_or_default() {
                "bad_token" | "no_such_party" => return Err(Trouble::Gone),
                // Asked for a song that just went.
                "end_of_queue" | "start_of_queue" | "invalid_move" | "no_upcoming" => (),
                _ => self.tell(Trouble::Refused(v["message"].as_str().unwrap_or_default().into())),
            },
            "bye" => return Err(if v["reason"] == "kicked" { Trouble::Kicked } else { Trouble::Gone }),
            _ => (),
        }
        Ok(())
    }
}

// ----- a WebSocket, as much of it as this needs (RFC 6455) -----

async fn open(server: &str, code: &str, token: &str) -> Result<reqwest::Upgraded, Trouble> {
    let key = BASE64_STANDARD.encode(random::<16>());
    let request = http()
        .get(format!("{server}/ws/parties/{code}"))
        .bearer_auth(token)
        .header("Connection", "Upgrade")
        .header("Upgrade", "websocket")
        .header("Sec-WebSocket-Version", "13")
        .header("Sec-WebSocket-Key", &key);
    let r = tokio::time::timeout(Duration::from_secs(20), request.send()).await.ok().and_then(Result::ok).ok_or(Trouble::Offline)?;
    match r.status().as_u16() {
        101 if r.headers().get("Sec-WebSocket-Accept").is_some_and(|a| a.as_bytes() == accept(&key).as_bytes()) => r.upgrade().await.map_err(|_| Trouble::Offline),
        401 | 403 | 404 => Err(Trouble::Gone),
        _ => Err(Trouble::Offline),
    }
}
fn accept(key: &str) -> String {
    let given = format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    BASE64_STANDARD.encode(ring::digest::digest(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY, given.as_bytes()))
}
/// Whether it is the last part of a message, what kind of frame it is, and what is in it.
async fn read_frame(io: &mut (impl AsyncRead + Unpin)) -> std::io::Result<(bool, u8, Vec<u8>)> {
    let first = io.read_u8().await?;
    let len = match io.read_u8().await? {
        126 => io.read_u16().await? as u64,
        127 => io.read_u64().await?,
        n => n as u64,
    };
    // More than any party has to say, or a mask, which servers never use.
    if len > 1 << 20 {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let mut data = vec![0; len as usize];
    io.read_exact(&mut data).await?;
    Ok((first & 0x80 != 0, first & 0x0f, data))
}
async fn write_frame(io: &mut (impl AsyncWrite + Unpin), op: u8, data: &[u8]) -> std::io::Result<()> {
    let mut out = vec![0x80 | op];
    match data.len() {
        n @ 0..=125 => out.push(0x80 | n as u8),
        n @ 126..=0xffff => {
            out.push(0x80 | 126);
            out.extend((n as u16).to_be_bytes())
        }
        n => {
            out.push(0x80 | 127);
            out.extend((n as u64).to_be_bytes())
        }
    }
    let mask: [u8; 4] = random();
    out.extend(mask);
    out.extend(data.iter().zip(mask.iter().cycle()).map(|(b, m)| b ^ m));
    io.write_all(&out).await?;
    io.flush().await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: &str) -> Song {
        Song { video_id: id.into(), duration_ms: Some(200_000), ..Default::default() }
    }
    fn state(ids: &[&str], index: i64) -> State {
        let items: Vec<_> = ids.iter().map(|i| song(i)).collect();
        let playback = Playback { track: items.get(index as usize).cloned(), queue_index: index, is_playing: true, position_ms: 40_000, anchor_ms: 1_000_500, ..Default::default() };
        State { code: Some("ABC123".into()), playback, queue: Queue { items, index, ..Default::default() }, ..Default::default() }
    }

    #[test]
    fn the_quickest_answer_sets_the_clock() {
        let mut s = state(&["a"], 0);
        assert_eq!(s.position_at(50), 40_000, "without a clock it stays where it was told");
        s.clock.record(0, 1_000_200, 400);
        s.clock.record(1_000, 1_001_015, 1_020);
        assert_eq!(s.clock.best().map(|b| (b.0, b.1)), Some((20, 1_000_005)));
        assert_eq!(s.position_at(395), 40_000, "held until the common start");
        assert_eq!(s.position_at(1_495), 41_000);
        assert_eq!(s.position_at(900_000), 200_000, "not past the end");
        s.playback.is_playing = false;
        assert_eq!(s.position_at(1_495), 40_000)
    }

    #[test]
    fn a_song_that_is_there_twice_is_the_near_one() {
        let mut s = state(&["a", "b", "a", "c"], 2);
        assert_eq!((s.at(), s.upcoming().len()), (Some(2), 1));
        // The state is of a queue that is not here yet.
        s.playback.queue_seq = 9;
        s.queue.index = 1;
        assert_eq!(s.at(), Some(2), "ahead before behind");
        s.playback.track = Some(song("x"));
        assert_eq!((s.at(), s.upcoming().len()), (None, 0))
    }

    #[test]
    fn one_member_leads() {
        let m = |id: &str, is_host, connected| Member { member_id: id.into(), is_host, connected, ..Default::default() };
        let mut s = State { you: m("b", false, true), members: vec![m("c", true, true), m("b", false, true)], ..Default::default() };
        assert!(!s.leads());
        s.members[0].connected = false;
        assert!(s.leads(), "somebody stands in for a host who is away");
        s.host_only = true;
        assert!(!s.leads(), "but not for one who locked the party")
    }

    #[test]
    fn codes_and_invites() {
        assert_eq!(clean_code(" ab-c 123"), Some("ABC123".into()));
        assert_eq!(clean_code("abc12"), None);
        assert_eq!(clean_server("jam.example.com/"), Some("https://jam.example.com".into()));
        assert_eq!([clean_server(""), clean_server("two words")], [None, None]);
        assert_eq!(parse_invite("wavly://party/abc123"), Some(("ABC123".into(), None)));
        assert_eq!(parse_invite("https://music.youtube.com/watch?v=abc123"), None);
        let s = State { code: Some("ABC123".into()), server: "http://127.0.0.1:8000".into(), ..Default::default() };
        assert_eq!(parse_invite(&s.invite()), Some(("ABC123".into(), Some("http://127.0.0.1:8000".into()))))
    }

    #[tokio::test]
    async fn frames_of_every_length() {
        // The example of RFC 6455.
        assert_eq!(accept("dGhlIHNhbXBsZSBub25jZQ=="), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
        for n in [5usize, 126, 70_000] {
            let mut wire = Vec::new();
            write_frame(&mut wire, 1, &vec![7; n]).await.unwrap();
            let head = match n { 5 => 2, 126 => 4, _ => 10 };
            assert_eq!((wire[0], wire[1] & 0x80, wire.len()), (0x81, 0x80, head + 4 + n));
            // As a server would send it.
            let mask: Vec<u8> = wire.splice(head..head + 4, []).collect();
            wire[1] &= 0x7f;
            wire[head..].iter_mut().zip(mask.iter().cycle()).for_each(|(b, m)| *b ^= m);
            assert_eq!(read_frame(&mut wire.as_slice()).await.unwrap(), (true, 1, vec![7; n]))
        }
    }

    #[test]
    fn older_states_are_dropped() {
        let p = Party::default();
        let tell = |seq: i64| p.frame(json!({ "type": "state", "playback": { "seq": seq, "track": null, "positionMs": seq } }), 0).unwrap();
        tell(3);
        tell(2);
        assert_eq!(p.with(|s| s.playback.position_ms), 3);
        assert_eq!(p.frame(json!({ "type": "bye", "reason": "kicked" }), 0), Err(Trouble::Kicked))
    }
}
