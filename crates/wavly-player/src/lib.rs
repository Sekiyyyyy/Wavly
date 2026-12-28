//! Self-contained background player service: context/queue/shuffle/repeat state,
//! audio fetching/caching/decoding and output. UI layers only send commands and
//! read immutable snapshots.

mod ab_repeat;
mod automix;
mod together;
pub use together::PARTY;
pub use ab_repeat::{AbRepeat, AbRepeatAction, MIN_AB_GAP_MS};

use wavly_audio::{Player as AudioOutput, StreamDecoder};
pub use wavly_audio::{EQ_BANDS, EQ_FREQUENCIES, EQ_MAX_DB};
pub use wavly_audio::{eq::{EqConfig, EqEffect, EqShared, BASIC, PRO_FREQ}, Spectrum};
use wavly_core::catalog::{self, Track};
use wavly_core::{artist_names, stream, ApiClient, AudioCache, CoreError};

/// How many consecutive license-restricted tracks auto-advance may skip before
/// stopping with the last error.
const MAX_AUTO_SKIPS: u8 = 8;

/// What mixers show next to the volume of the stream.
fn stream_title(track: &Track) -> String {
    match track.artist_names.as_str() {
        "" => track.title.clone(),
        artists => format!("{artists} - {}", track.title),
    }
}

/// Whether another try would get the same answer, so the next song may as well be played.
fn refused(err: &CoreError) -> bool {
    matches!(err, CoreError::Unplayable(_) | CoreError::Status { status: 403 | 404 | 410, .. })
}
use std::collections::HashSet;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepeatMode {
    Off,
    Context,
    Track,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpcomingSource {
    /// Index in the user queue (`play next` / `add to queue`).
    UserQueue(usize),
    /// Index in the active playback context.
    Context(usize),
    /// Index in the autoplay continuation appended after the context.
    Autoplay(usize),
}

#[derive(Clone, Debug)]
pub struct UpcomingItem {
    pub source: UpcomingSource,
    pub track: Track,
}

#[derive(Clone)]
pub struct PlayerState {
    pub now_playing: Option<Track>,
    pub context_uri: String,
    pub context_label: String,
    pub context_len: usize,
    pub context_revision: u64,
    pub context_index: usize,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub auto_advance: bool,
    pub audio_loading: bool,
    pub playing: bool,
    pub paused: bool,
    pub position_ms: u64,
    /// Changes on every track start, even for two occurrences of the same URI.
    pub playback_generation: u64,
    pub ab_repeat: AbRepeat,
    /// The current output supports the existing seek path.
    pub ab_repeat_available: bool,
    pub duration_ms: u64,
    pub volume: f32,
    pub finished_serial: u64,
    /// Manual Next reached the end without a playable continuation.
    pub empty_next_serial: u64,
    pub error_serial: u64,
    pub error: Option<String>,
    pub format_label: String,
    /// What the last track was played through. Empty before the first one.
    pub audio_backend: &'static str,
    pub upcoming: Arc<Vec<UpcomingItem>>,
    /// From where to where in this song AutoMix goes over into the next one.
    pub mix: Option<(u64, u64)>,
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            now_playing: None,
            context_uri: String::new(),
            context_label: String::new(),
            context_len: 0,
            context_revision: 0,
            context_index: 0,
            shuffle: false,
            repeat: RepeatMode::Off,
            auto_advance: true,
            audio_loading: false,
            playing: false,
            paused: false,
            position_ms: 0,
            playback_generation: 0,
            ab_repeat: AbRepeat::Off,
            ab_repeat_available: false,
            duration_ms: 0,
            volume: 0.8,
            finished_serial: 0,
            empty_next_serial: 0,
            error_serial: 0,
            error: None,
            format_label: String::new(),
            audio_backend: "",
            upcoming: Arc::new(Vec::new()),
            mix: None,
        }
    }
}

impl PlayerState {
    pub fn is_playing(&self) -> bool {
        self.playing && !self.paused && self.now_playing.is_some()
    }

    fn ab_output_available(&self, duration_ms: u64) -> bool {
        duration_ms >= MIN_AB_GAP_MS && self.now_playing.is_some()
    }

    pub fn is_context_active(&self, uri: &str) -> bool {
        self.context_uri == uri && self.now_playing.is_some()
    }
}

/// Commands accepted by the player service.
pub enum PlayerCommand {
    PlayContext {
        label: String,
        uri: String,
        tracks: Vec<Track>,
        start: usize,
    },
    PlayTrack(Track),
    Prefetch(String),
    TogglePause,
    SetPaused(bool),
    Next,
    Previous,
    SeekMs(u64),
    SetAbRepeat { generation: u64, action: AbRepeatAction },
    SetVolume(f32),
    SetEqualizer {
        enabled: bool,
        gains: [f32; EQ_BANDS],
    },
    ToggleShuffle,
    SetShuffle(bool),
    CycleRepeat,
    SetRepeat(RepeatMode),
    SetAutoAdvance(bool),
    /// How long a song and the next one overlap. 0 plays them one after the other.
    SetCrossfade(u64),
    /// Lets songs go over into each other on the beat, for at most this many bars.
    SetAutomix(Option<u32>),
    SetBlockedArtists(Vec<String>),
    SetOutput(Option<String>),
    ClearQueue,
    PlayNext(Track),
    AddToQueue(Track),
    /// Plays the item at this index of the published `upcoming` snapshot.
    PlayUpcoming(usize),
    /// Moves a track within the user queue, context order or autoplay tail.
    MoveUpcoming { from: usize, to: usize },
    Stop,
    /// Replaces the context/volume without starting playback (used for restore).
    Restore {
        label: String,
        uri: String,
        tracks: Vec<Track>,
        index: usize,
        position_ms: u64,
        volume: f32,
    },
    /// What a party plays before and after the song that plays, which plays on.
    Follow { tracks: Vec<Track>, index: usize },
}

/// A handle to the background player service.
#[derive(Clone)]
pub struct Player {
    eq: Arc<EqShared>,
    tx: Sender<PlayerCommand>,
    shared: Arc<Mutex<Arc<PlayerState>>>,
    together: Arc<together::Together>,
}

impl Player {
    pub fn outputs() -> Vec<(String, String)> {
        AudioOutput::outputs()
    }
    /// Works on the runtime it is called from.
    pub fn spawn_with(api: ApiClient, cache: AudioCache) -> Self {
        let (tx, rx) = mpsc::channel::<PlayerCommand>();
        let shared = Arc::new(Mutex::new(Arc::new(PlayerState::default())));
        let eq = Arc::new(EqShared::new());
        let engine = Engine::new(shared.clone(), rx, api, cache, tokio::runtime::Handle::current(), eq.clone());
        std::thread::spawn(move || engine.run());
        Self { tx, shared, eq, together: Default::default() }
    }

    /// Cheap snapshot of the full player state.
    pub fn snapshot(&self) -> Arc<PlayerState> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The party this player is in, if any.
    pub fn party(&self) -> &wavly_core::party::Party {
        &self.together.party
    }
    /// Plays what the party plays from now on, until it is over.
    pub fn follow_party(&self, api: ApiClient) {
        together::Follower::start(self.clone(), api)
    }

    /// Pauses this device, whatever a party does.
    pub fn rest(&self) {
        self.together.rest();
        let _ = self.tx.send(PlayerCommand::SetPaused(true));
    }

    pub fn send(&self, cmd: PlayerCommand) {
        if let Some(cmd) = self.together.take(&self.snapshot(), cmd) {
            let _ = self.tx.send(cmd);
        }
    }

    pub fn play_context(&self, label: String, uri: String, tracks: Vec<Track>, start: usize) {
        self.send(PlayerCommand::PlayContext {
            label,
            uri,
            tracks,
            start,
        });
    }

    pub fn play_track(&self, track: Track) {
        self.send(PlayerCommand::PlayTrack(track));
    }

    pub fn prefetch(&self, uri: &str) {
        if !uri.is_empty() {
            self.send(PlayerCommand::Prefetch(uri.to_string()));
        }
    }

    pub fn toggle_pause(&self) {
        self.send(PlayerCommand::TogglePause);
    }

    pub fn next(&self) {
        self.send(PlayerCommand::Next);
    }

    pub fn previous(&self) {
        self.send(PlayerCommand::Previous);
    }

    pub fn seek_ms(&self, ms: u64) {
        self.send(PlayerCommand::SeekMs(ms));
    }

    pub fn set_volume(&self, volume: f32) {
        self.send(PlayerCommand::SetVolume(volume));
    }

    pub fn set_equalizer(&self, enabled: bool, gains: [f32; EQ_BANDS]) {
        self.eq.set(enabled, &gains);
    }

    pub fn equalizer(&self) -> &EqShared {
        &self.eq
    }

    pub fn toggle_shuffle(&self) {
        self.send(PlayerCommand::ToggleShuffle);
    }

    pub fn set_shuffle(&self, on: bool) {
        self.send(PlayerCommand::SetShuffle(on));
    }

    pub fn cycle_repeat(&self) {
        self.send(PlayerCommand::CycleRepeat);
    }

    pub fn set_repeat(&self, mode: RepeatMode) {
        self.send(PlayerCommand::SetRepeat(mode));
    }

    pub fn set_auto_advance(&self, on: bool) {
        self.send(PlayerCommand::SetAutoAdvance(on));
    }

    pub fn set_blocked_artists(&self, artists: Vec<String>) {
        self.send(PlayerCommand::SetBlockedArtists(artists));
    }

    pub fn play_next(&self, track: Track) {
        self.send(PlayerCommand::PlayNext(track));
    }

    pub fn add_to_queue(&self, track: Track) {
        self.send(PlayerCommand::AddToQueue(track));
    }

    pub fn play_upcoming(&self, index: usize) {
        self.send(PlayerCommand::PlayUpcoming(index));
    }

    pub fn move_upcoming(&self, from: usize, to: usize) {
        self.send(PlayerCommand::MoveUpcoming { from, to });
    }

    pub fn stop(&self) {
        self.send(PlayerCommand::Stop);
    }
}

/// Pure queue/context state machine, independent of audio I/O.
#[derive(Clone)]
pub struct QueueModel {
    pub context_tracks: Vec<Track>,
    pub context_label: String,
    pub context_uri: String,
    pub context_index: usize,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    shuffle_order: Vec<usize>,
    shuffle_pos: usize,
    pub up_next: Vec<Track>,
    pub auto_advance: bool,
    autoplay_tracks: Vec<Track>,
    autoplay_next: usize,
    autoplay_current: Option<usize>,
    seen_uris: HashSet<String>,
    revision: u64,
    blocked_artists: HashSet<String>,
}

impl Default for QueueModel {
    fn default() -> Self {
        Self {
            context_tracks: Vec::new(),
            context_label: String::new(),
            context_uri: String::new(),
            context_index: 0,
            shuffle: false,
            repeat: RepeatMode::Off,
            shuffle_order: Vec::new(),
            shuffle_pos: 0,
            up_next: Vec::new(),
            auto_advance: true,
            autoplay_tracks: Vec::new(),
            autoplay_next: 0,
            autoplay_current: None,
            seen_uris: HashSet::new(),
            revision: 0,
            blocked_artists: HashSet::new(),
        }
    }
}

fn time_seed(extra: usize) -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    nanos ^ ((extra as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)) ^ 0xA5A5_5A5A_1234_5678
}

fn shuffle_with_seed(len: usize, first: usize, mut seed: u64) -> Vec<usize> {
    if len == 0 {
        return Vec::new();
    }
    let first = first.min(len - 1);
    let mut rest: Vec<usize> = (0..len).filter(|i| *i != first).collect();
    for i in (1..rest.len()).rev() {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let j = (seed as usize) % (i + 1);
        rest.swap(i, j);
    }
    let mut order = Vec::with_capacity(len);
    order.push(first);
    order.extend(rest);
    order
}

impl QueueModel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_blocked_artists(&mut self, artists: Vec<String>) {
        self.blocked_artists = artists.into_iter().collect();
    }

    fn is_blocked(&self, track: &Track) -> bool {
        track
            .artists
            .iter()
            .any(|a| !a.uri.is_empty() && self.blocked_artists.contains(&a.uri))
    }

    pub fn set_context(&mut self, label: String, uri: String, tracks: Vec<Track>, start: usize) {
        if tracks.is_empty() {
            return;
        }
        let len = tracks.len();
        let start = start.min(len - 1);
        self.revision = self.revision.wrapping_add(1);
        self.context_tracks = tracks;
        self.context_label = label;
        self.context_uri = uri;
        self.context_index = start;
        self.up_next.clear();
        self.autoplay_tracks.clear();
        self.autoplay_next = 0;
        self.autoplay_current = None;
        self.seen_uris.clear();
        for t in &self.context_tracks {
            if !t.uri.is_empty() {
                self.seen_uris.insert(t.uri.clone());
            }
        }
        self.reset_shuffle(start);
    }

    pub fn set_single(&mut self, track: Track) {
        self.set_context("Single".into(), String::new(), vec![track], 0);
    }

    /// Appends an autoplay continuation, skipping tracks already seen in this
    /// context/continuation. Returns the number of newly added tracks.
    pub fn append_autoplay(&mut self, tracks: Vec<Track>) -> usize {
        let mut added = 0;
        for t in tracks {
            if t.uri.is_empty() || self.is_blocked(&t) || !self.seen_uris.insert(t.uri.clone()) {
                continue;
            }
            self.autoplay_tracks.push(t);
            added += 1;
        }
        added
    }

    fn reset_shuffle(&mut self, first: usize) {
        if self.shuffle && !self.context_tracks.is_empty() {
            self.shuffle_order =
                shuffle_with_seed(self.context_tracks.len(), first, time_seed(first));
            self.shuffle_pos = 0;
        } else {
            self.shuffle_order.clear();
            self.shuffle_pos = 0;
        }
    }

    pub fn current_track(&self) -> Option<Track> {
        if let Some(t) = self
            .autoplay_current
            .and_then(|i| self.autoplay_tracks.get(i))
        {
            return Some(t.clone());
        }
        self.context_tracks.get(self.context_index).cloned()
    }

    pub fn set_shuffle(&mut self, on: bool) {
        if self.shuffle == on {
            return;
        }
        self.shuffle = on;
        self.reset_shuffle(self.context_index);
    }

    pub fn toggle_shuffle(&mut self) {
        self.set_shuffle(!self.shuffle);
    }

    pub fn cycle_repeat(&mut self) -> RepeatMode {
        self.repeat = match self.repeat {
            RepeatMode::Off => RepeatMode::Context,
            RepeatMode::Context => RepeatMode::Track,
            RepeatMode::Track => RepeatMode::Off,
        };
        self.repeat
    }

    fn next_context_index(&mut self, _auto: bool) -> Option<usize> {
        let len = self.context_tracks.len();
        if len == 0 {
            return None;
        }
        if self.shuffle {
            if self.shuffle_order.len() != len {
                self.shuffle_order = shuffle_with_seed(len, self.context_index.min(len - 1), time_seed(1));
                self.shuffle_pos = 0;
            }
            let mut n = self.shuffle_pos + 1;
            while n < self.shuffle_order.len() {
                let idx = self.shuffle_order[n];
                if idx < len {
                    self.shuffle_pos = n;
                    return Some(idx);
                }
                n += 1;
            }
            if self.repeat == RepeatMode::Context {
                let start = (time_seed(2) as usize) % len;
                self.shuffle_order = shuffle_with_seed(len, start, time_seed(start));
                self.shuffle_pos = 0;
                return Some(start);
            }
            None
        } else {
            let n = self.context_index + 1;
            if n < len {
                Some(n)
            } else if self.repeat == RepeatMode::Context {
                Some(0)
            } else {
                None
            }
        }
    }

    /// Returns the next playable track, taking the user queue first.
    pub fn next_track(&mut self, auto: bool) -> Option<Track> {
        while let Some(track) = self.up_next.first().cloned() {
            self.up_next.remove(0);
            if track.is_playable() && !self.is_blocked(&track) {
                return Some(track);
            }
        }
        let len = self.context_tracks.len();
        for _ in 0..len.max(1) {
            let Some(idx) = self.next_context_index(auto) else {
                break;
            };
            self.context_index = idx;
            if let Some(track) = self.context_tracks.get(idx) {
                if track.is_playable()
                    && !self.is_blocked(track)
                {
                    self.autoplay_current = None;
                    return Some(track.clone());
                }
            }
        }
        while self.autoplay_next < self.autoplay_tracks.len() {
            let idx = self.autoplay_next;
            self.autoplay_next += 1;
            if let Some(track) = self.autoplay_tracks.get(idx).cloned() {
                if track.is_playable() && !self.is_blocked(&track) {
                    self.autoplay_current = Some(idx);
                    return Some(track);
                }
            }
        }
        None
    }

    /// Returns the previous track (caller handles >3s restart behavior itself).
    pub fn previous_track(&mut self) -> Option<Track> {
        let len = self.context_tracks.len();
        if len == 0 {
            return None;
        }
        if let Some(mut cur) = self.autoplay_current {
            while cur > 0 {
                cur -= 1;
                if let Some(t) = self.autoplay_tracks.get(cur) {
                    if t.is_playable() && !self.is_blocked(t) {
                        self.autoplay_current = Some(cur);
                        self.autoplay_next = cur + 1;
                        return Some(t.clone());
                    }
                }
            }
            self.autoplay_current = None;
            self.autoplay_next = 0;
            if let Some(t) = self.context_tracks.get(self.context_index) {
                if t.is_playable() && !self.is_blocked(t) {
                    return Some(t.clone());
                }
            }
        }
        if self.shuffle {
            if self.shuffle_order.len() != len {
                self.reset_shuffle(self.context_index.min(len - 1));
                return None;
            }
            while self.shuffle_pos > 0 {
                self.shuffle_pos -= 1;
                let idx = self.shuffle_order[self.shuffle_pos];
                if let Some(t) = self.context_tracks.get(idx) {
                    if t.is_playable() && !self.is_blocked(t) {
                        self.context_index = idx;
                        return Some(t.clone());
                    }
                }
            }
            None
        } else {
            if self.context_index > 0 {
                for idx in (0..self.context_index).rev() {
                    if let Some(t) = self.context_tracks.get(idx) {
                        if t.is_playable() && !self.is_blocked(t) {
                            self.context_index = idx;
                            return Some(t.clone());
                        }
                    }
                }
            }
            if self.repeat == RepeatMode::Context {
                for idx in (0..len).rev() {
                    if let Some(t) = self.context_tracks.get(idx) {
                        if t.is_playable() && !self.is_blocked(t) {
                            self.context_index = idx;
                            return Some(t.clone());
                        }
                    }
                }
            }
            None
        }
    }

    pub fn play_context_index(&mut self, idx: usize) -> Option<Track> {
        let track = self.context_tracks.get(idx)?.clone();
        self.context_index = idx;
        self.autoplay_current = None;
        if self.shuffle {
            self.reset_shuffle(idx);
        }
        Some(track)
    }

    pub fn add_to_queue(&mut self, track: Track) {
        self.up_next.push(track);
    }

    pub fn play_next(&mut self, track: Track) {
        self.up_next.insert(0, track);
    }

    /// Upcoming list: user queue first, then context order (respecting shuffle
    /// and repeat-context wrapping).
    pub fn upcoming(&self, limit: usize) -> Vec<UpcomingItem> {
        let mut out = Vec::new();
        for (i, t) in self.up_next.iter().enumerate() {
            if self.is_blocked(t) {
                continue;
            }
            if out.len() >= limit {
                return out;
            }
            out.push(UpcomingItem {
                source: UpcomingSource::UserQueue(i),
                track: t.clone(),
            });
        }
        let len = self.context_tracks.len();
        if len == 0 {
            return out;
        }
        if self.shuffle && self.shuffle_order.len() == len {
            let mut n = self.shuffle_pos + 1;
            while n < len && out.len() < limit {
                let idx = self.shuffle_order[n];
                if let Some(t) = self.context_tracks.get(idx) {
                    if !self.is_blocked(t) {
                        out.push(UpcomingItem {
                            source: UpcomingSource::Context(idx),
                            track: t.clone(),
                        });
                    }
                }
                n += 1;
            }
            if self.repeat == RepeatMode::Context {
                let mut n = 0;
                while n < len && out.len() < limit {
                    let idx = self.shuffle_order[n];
                    if let Some(t) = self.context_tracks.get(idx) {
                        if !self.is_blocked(t) {
                            out.push(UpcomingItem {
                                source: UpcomingSource::Context(idx),
                                track: t.clone(),
                            });
                        }
                    }
                    n += 1;
                }
            }
        } else {
            for idx in self.context_index + 1..len {
                if self.is_blocked(&self.context_tracks[idx]) {
                    continue;
                }
                if out.len() >= limit {
                    return out;
                }
                out.push(UpcomingItem {
                    source: UpcomingSource::Context(idx),
                    track: self.context_tracks[idx].clone(),
                });
            }
            if self.repeat == RepeatMode::Context {
                for idx in 0..=self.context_index.min(len - 1) {
                    if out.len() >= limit {
                        break;
                    }
                    if let Some(t) = self.context_tracks.get(idx) {
                        if self.is_blocked(t) {
                            continue;
                        }
                        out.push(UpcomingItem {
                            source: UpcomingSource::Context(idx),
                            track: t.clone(),
                        });
                    }
                }
            }
        }
        if self.repeat != RepeatMode::Context {
            let mut idx = self.autoplay_next;
            while idx < self.autoplay_tracks.len() && out.len() < limit {
                if let Some(t) = self.autoplay_tracks.get(idx) {
                    if !self.is_blocked(t) {
                        out.push(UpcomingItem {
                            source: UpcomingSource::Autoplay(idx),
                            track: t.clone(),
                        });
                    }
                }
                idx += 1;
            }
        }
        out
    }

    /// Reorders an item inside the current upcoming snapshot. Tracks can move
    /// within the user queue, the context order or the autoplay tail.
    pub fn move_upcoming(&mut self, from: usize, to: usize) -> bool {
        if from == to {
            return false;
        }
        let items = self.upcoming(usize::MAX);
        let (Some(a), Some(b)) = (items.get(from), items.get(to)) else {
            return false;
        };
        match (a.source, b.source) {
            (UpcomingSource::UserQueue(fi), UpcomingSource::UserQueue(ti)) => {
                if fi >= self.up_next.len() || ti >= self.up_next.len() {
                    return false;
                }
                let track = self.up_next.remove(fi);
                self.up_next.insert(ti, track);
                true
            }
            (UpcomingSource::Context(fi), UpcomingSource::Context(ti)) => {
                if fi == ti {
                    return false;
                }
                if self.shuffle {
                    let Some(fp) = self.shuffle_order.iter().position(|x| *x == fi) else {
                        return false;
                    };
                    let Some(tp) = self.shuffle_order.iter().position(|x| *x == ti) else {
                        return false;
                    };
                    if fp <= self.shuffle_pos || tp <= self.shuffle_pos {
                        return false;
                    }
                    let idx = self.shuffle_order.remove(fp);
                    self.shuffle_order.insert(tp, idx);
                    true
                } else {
                    if fi >= self.context_tracks.len()
                        || ti >= self.context_tracks.len()
                        || fi == self.context_index
                        || ti == self.context_index
                    {
                        return false;
                    }
                    let current = self.context_index;
                    let track = self.context_tracks.remove(fi);
                    self.context_tracks.insert(ti, track);
                    let mut c = current;
                    if fi < c {
                        c -= 1;
                    }
                    if ti <= c {
                        c += 1;
                    }
                    self.context_index = c.min(self.context_tracks.len().saturating_sub(1));
                    true
                }
            }
            (UpcomingSource::Autoplay(fi), UpcomingSource::Autoplay(ti)) => {
                if fi >= self.autoplay_tracks.len()
                    || ti >= self.autoplay_tracks.len()
                    || fi == ti
                    || self.autoplay_current == Some(fi)
                    || self.autoplay_current == Some(ti)
                {
                    return false;
                }
                let track = self.autoplay_tracks.remove(fi);
                self.autoplay_tracks.insert(ti, track);
                if let Some(cur) = self.autoplay_current {
                    let mut c = cur;
                    if fi < c {
                        c -= 1;
                    }
                    if ti <= c {
                        c += 1;
                    }
                    self.autoplay_current = Some(c);
                }
                true
            }
            _ => false,
        }
    }

    /// Selects an item from the current upcoming snapshot by index.
    pub fn select_upcoming(&mut self, upcoming_index: usize) -> Option<Track> {
        let items = self.upcoming(usize::MAX);
        let item = items.get(upcoming_index)?;
        match item.source {
            UpcomingSource::UserQueue(i) => {
                if i < self.up_next.len() {
                    let track = self.up_next.remove(i);
                    Some(track)
                } else {
                    None
                }
            }
            UpcomingSource::Context(idx) => self.play_context_index(idx),
            UpcomingSource::Autoplay(idx) => {
                if idx >= self.autoplay_tracks.len() {
                    return None;
                }
                self.autoplay_current = Some(idx);
                self.autoplay_next = idx + 1;
                self.autoplay_tracks.get(idx).cloned()
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Background engine

struct AutoplayJob {
    seed: String,
    rx: Receiver<Result<Vec<Track>, String>>,
}

struct Engine {
    output: Option<String>,
    shared: Arc<Mutex<Arc<PlayerState>>>,
    rx: Receiver<PlayerCommand>,
    api: ApiClient,
    cache: AudioCache,
    rt: tokio::runtime::Handle,
    queue: QueueModel,
    state: PlayerState,
    player: Option<AudioOutput>,
    pending: Option<Track>,
    pending_seek: Option<u64>,
    stop_requested: bool,
    prefetching: Arc<Mutex<HashSet<String>>>,
    prefetch_slots: Arc<tokio::sync::Semaphore>,
    autoplay: Option<AutoplayJob>,
    /// The track that has no station, so it is not asked for again.
    autoplay_suppress: Option<String>,
    eq: Arc<EqShared>,
    /// The pending track was chosen by playback finishing, not by a user action.
    pending_auto: bool,
    auto_skips: u8,
    device_losses: Vec<Instant>,
    crossfade_ms: u64,
    /// The next song starts under the end of this one, and takes this many seconds to come in.
    fade_in: Option<f32>,
    automix: Option<u32>,
    mixing: Option<automix::Mixing>,
    shapes: automix::Shapes,
    /// The names of artists as they were when the queue took them.
    names: u64,
}

impl Engine {
    fn new(
        shared: Arc<Mutex<Arc<PlayerState>>>,
        rx: Receiver<PlayerCommand>,
        api: ApiClient,
        cache: AudioCache,
        rt: tokio::runtime::Handle,
        eq: Arc<EqShared>,
    ) -> Self {
        Self {
            output: None,
            shared,
            rx,
            api,
            cache,
            rt,
            queue: QueueModel::new(),
            state: PlayerState::default(),
            player: None,
            pending: None,
            pending_seek: None,
            stop_requested: false,
            prefetching: Default::default(),
            prefetch_slots: Arc::new(tokio::sync::Semaphore::new(2)),
            autoplay: None,
            autoplay_suppress: None,
            eq,
            pending_auto: false,
            auto_skips: 0,
            device_losses: Vec::new(),
            crossfade_ms: 0,
            fade_in: None,
            automix: None,
            mixing: None,
            shapes: Default::default(),
            names: 0,
        }
    }

    /// The first song of an artist tells how they write their name, and all that is queued takes it.
    fn take_artist_names(&mut self) {
        let names = artist_names::revision();
        if std::mem::replace(&mut self.names, names) == names {
            return;
        }
        let q = &mut self.queue;
        let queued = q.context_tracks.iter_mut().chain(&mut q.up_next).chain(&mut q.autoplay_tracks).chain(&mut self.state.now_playing);
        if queued.filter_map(|t| artist_names::rename(t).then_some(())).count() > 0 {
            self.sync_queue_state();
            self.publish();
        }
    }

    fn can_autoplay(&self) -> bool {
        self.queue.auto_advance && self.queue.repeat == RepeatMode::Off
    }

    /// The track whose station continues the music.
    fn autoplay_seed(&self) -> Option<String> {
        let uri = &self.state.now_playing.as_ref()?.uri;
        uri.starts_with("wavly:track:").then(|| uri.clone())
    }

    /// Fetch the autoplay continuation in the background while the last
    /// context track is still playing, so the transition stays gapless.
    fn maybe_prefetch_autoplay(&mut self) {
        if !self.can_autoplay() || !self.queue.upcoming(1).is_empty() {
            return;
        }
        let Some(seed) = self.autoplay_seed() else {
            return;
        };
        if self.autoplay_suppress.as_ref() == Some(&seed) || self.autoplay.as_ref().is_some_and(|j| j.seed == seed) {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let (api, track) = (self.api.clone(), seed.clone());
        self.rt.spawn(async move {
            let _ = tx.send(catalog::load_autoplay(&api, &track).await.map_err(|e| e.to_string()));
        });
        self.autoplay = Some(AutoplayJob { seed, rx });
    }

    /// Moves a finished autoplay prefetch into the queue while the last context
    /// track is still playing. This makes manual Next work at the end and lets
    /// `upcoming` show the continuation immediately.
    fn absorb_autoplay(&mut self) {
        let fetched = match self.autoplay.as_ref() {
            Some(job) => Some((job.seed.clone(), job.rx.try_recv())),
            None => None,
        };
        let Some((key, res)) = fetched else {
            return;
        };
        match res {
            Ok(Ok(tracks)) => {
                self.autoplay = None;
                if self.queue.append_autoplay(tracks) > 0 {
                    self.sync_queue_state();
                    self.publish();
                    if self.state.playing && self.queue.auto_advance {
                        self.prefetch_next();
                    }
                }
            }
            Ok(Err(_)) | Err(TryRecvError::Disconnected) => {
                self.autoplay = None;
                self.autoplay_suppress = Some(key);
            }
            Err(TryRecvError::Empty) => {}
        }
    }

    fn empty_next(&mut self) {
        self.state.empty_next_serial = self.state.empty_next_serial.wrapping_add(1);
        self.publish();
    }

    /// Manual Next at the end of a context: fetch/attach autoplay and start it.
    fn next_from_autoplay(&mut self) -> bool {
        if !self.can_autoplay() || self.autoplay_seed().is_none() {
            self.empty_next();
            return false;
        }
        self.state.playing = false;
        self.state.paused = false;
        self.state.audio_loading = true;
        self.state.format_label = "Finding more music…".into();
        self.publish();
        self.fade_player();
        self.player = None;
        self.maybe_prefetch_autoplay();
        if let Some(tracks) = self.wait_for_autoplay() {
            if self.stop_requested || self.pending.is_some() {
                return true;
            }
            if self.queue.append_autoplay(tracks) > 0 {
                if let Some(t) = self.queue.next_track(true) {
                    self.sync_queue_state();
                    self.pending = Some(t);
                    self.pending_seek = None;
                    self.pending_auto = false;
                    self.auto_skips = 0;
                    return true;
                }
            }
        }
        if self.pending.is_some() || self.stop_requested {
            return true;
        }
        self.state.audio_loading = false;
        self.state.format_label.clear();
        self.empty_next();
        true
    }

    /// Waits for the prefetched autoplay batch while keeping player commands
    /// responsive. Returns `None` on stop/context change/error.
    fn wait_for_autoplay(&mut self) -> Option<Vec<Track>> {
        let started = Instant::now();
        loop {
            while let Ok(cmd) = self.rx.try_recv() {
                match cmd {
                    PlayerCommand::Stop => {
                        self.pending = None;
                        self.pending_seek = None;
                        self.stop_requested = true;
                        self.state.playing = false;
                        self.state.paused = false;
                        self.state.audio_loading = false;
                        self.state.position_ms = 0;
                        self.state.format_label.clear();
                        self.autoplay = None;
                        self.publish();
                        return None;
                    }
                    PlayerCommand::TogglePause => {}
                    other => {
                        let changes = self.apply_meta_command(other);
                        if changes {
                            self.autoplay = None;
                            self.state.audio_loading = false;
                            self.state.format_label.clear();
                            return None;
                        }
                    }
                }
            }
            let result = match self.autoplay.as_ref() {
                Some(job) => match job.rx.try_recv() {
                    Ok(res) => Some(res),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => {
                        Some(Err("autoplay worker stopped".to_string()))
                    }
                },
                None => return None,
            };
            if let Some(res) = result {
                self.autoplay = None;
                return match res {
                    Ok(tracks) if !tracks.is_empty() => Some(tracks),
                    _ => None,
                };
            }
            if started.elapsed() > Duration::from_secs(20) {
                self.autoplay = None;
                return None;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Has a track in the cache by the time it is played.
    fn prefetch_uri(&mut self, uri: &str) {
        let playing = self.state.is_playing() && self.state.now_playing.as_ref().is_some_and(|t| t.uri == uri);
        if playing || !uri.starts_with("wavly:track:") || self.cache.open(uri).is_some() {
            return;
        }
        if !self.prefetching.lock().is_ok_and(|mut p| p.insert(uri.to_string())) {
            return;
        }
        let (api, cache, slots, prefetching) = (self.api.clone(), self.cache.clone(), self.prefetch_slots.clone(), self.prefetching.clone());
        let uri = uri.to_string();
        self.rt.spawn(async move {
            if let Ok(_slot) = slots.acquire().await {
                if let Ok((format, data)) = stream::load(&api, &uri).await {
                    let key = uri.clone();
                    let _ = tokio::task::spawn_blocking(move || cache.put(&key, format, &data)).await;
                }
            }
            if let Ok(mut p) = prefetching.lock() {
                p.remove(&uri);
            }
        });
    }

    /// Warms the cache for the next queue item, so it starts without a network round trip.
    fn prefetch_next(&mut self) {
        if !self.queue.auto_advance || self.queue.repeat == RepeatMode::Track {
            return;
        }
        // Mixes of an hour are streamed when their time comes.
        if let Some(next) = self.queue.upcoming(1).into_iter().map(|u| u.track).find(|t| t.duration_ms <= 10 * 60 * 1000) {
            self.prefetch_uri(&next.uri)
        }
    }

    fn publish(&self) {
        let mut g = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        *g = Arc::new(self.state.clone());
    }

    fn sync_queue_state(&mut self) {
        self.state.context_uri = self.queue.context_uri.clone();
        self.state.context_label = self.queue.context_label.clone();
        self.state.context_len = self.queue.context_tracks.len();
        self.state.context_revision = self.queue.revision;
        self.state.context_index = self.queue.context_index;
        self.state.shuffle = self.queue.shuffle;
        self.state.repeat = self.queue.repeat;
        self.state.auto_advance = self.queue.auto_advance;
        self.state.upcoming = Arc::new(self.queue.upcoming(64));
    }

    fn fade_player(&mut self) {
        if self.state.ab_repeat_available || self.state.ab_repeat != AbRepeat::Off {
            self.state.ab_repeat_available = false;
            self.state.ab_repeat.clear();
            self.publish();
        }
        if let Some(player) = self.player.take() {
            player.fade_out(Duration::from_millis(190));
        }
    }

    fn fail(&mut self, message: String) {
        self.state.ab_repeat_available = false;
        self.state.ab_repeat.clear();
        self.state.audio_loading = false;
        self.state.playing = false;
        self.state.paused = false;
        self.state.error = Some(message);
        self.state.error_serial = self.state.error_serial.wrapping_add(1);
        self.player = None;
        self.publish();
    }

    /// Takes a track queued by a command received while the previous load was
    /// in flight. Returns `false` when loading should stop.
    fn take_loaded_pending(&mut self, track: &mut Track, auto: &mut bool) -> bool {
        match self.pending.take() {
            Some(next) => {
                *auto = self.pending_auto;
                self.pending_auto = false;
                *track = next;
                true
            }
            None => false,
        }
    }

    fn start_pending(&mut self, mut track: Track) {
        // Load/decrypt/decode with command draining between blocking stages.
        let mut auto = self.pending_auto;
        self.pending_auto = false;
        'load: loop {
            track = self.begin_track(track);
            if wavly_core::local_files::is_local_uri(&track.uri) {
                self.state.format_label = "Decoding local file…".into();
                self.publish();
                let decoded = match wavly_core::local_files::path_for_uri(&track.uri) {
                    Some(path) => StreamDecoder::file(&path),
                    None => Err("local file is not registered (run local-scan)".into()),
                };
                if self.drain_during_load() {
                    if self.take_loaded_pending(&mut track, &mut auto) {
                        continue 'load;
                    }
                    return;
                }
                match decoded {
                    Ok(audio) => self.play_stream(track, 100, audio),
                    Err(e) => self.fail(format!("Decode error: {e}")),
                }
                return;
            }
            let fetched = match self.cache.open(&track.uri) {
                Some((format, file)) => Ok((format, StreamDecoder::cached(file))),
                None => self.rt.block_on(stream::open(&self.api, &track.uri, &self.cache))
                    .map(|(format, file)| (format, stream::decoder(&file))),
            };
            if self.drain_during_load() {
                if self.take_loaded_pending(&mut track, &mut auto) {
                    continue 'load;
                }
                return;
            }
            let (format, decoded) = match fetched {
                Ok(v) => v,
                Err(e) => {
                    // A track that is not to be had must not halt auto-advance:
                    // skip it and try the following queue/autoplay entry.
                    if auto
                        && self.queue.auto_advance
                        && refused(&e)
                        && self.auto_skips < MAX_AUTO_SKIPS
                    {
                        if let Some(next) = self.queue.next_track(true) {
                            self.auto_skips = self.auto_skips.saturating_add(1);
                            self.sync_queue_state();
                            track = next;
                            continue 'load;
                        }
                    }
                    self.fail(format!("Playback error: {e}"));
                    return;
                }
            };
            match decoded {
                Ok(audio) => self.play_stream(track, format, audio),
                Err(e) => self.fail(format!("Decode error: {e}")),
            }
            return;
        }
    }

    fn audio_format_label(format: u32, sample_rate: u32) -> String {
        let label = match format {
            139 => "AAC 48 kbps",
            140 => "AAC 128 kbps",
            141 => "AAC 256 kbps",
            100 => "Local file",
            _ => "Audio",
        };
        if sample_rate > 0 {
            format!("{} · {:.1} kHz", label, sample_rate as f32 / 1000.0)
        } else {
            label.to_string()
        }
    }

    fn play_stream(&mut self, track: Track, format: u32, audio: StreamDecoder) {
        let sample_rate = audio.sample_rate();
        let output = AudioOutput::play_decoder(
            audio, track.duration_ms, self.output.as_deref(), self.eq.clone(), self.state.volume, &stream_title(&track),
        );
        self.start_output(output, track.duration_ms, format, sample_rate);
    }

    fn start_output(&mut self, output: Result<AudioOutput, String>, duration_ms: u64, format: u32, sample_rate: u32) {
        let player = match output {
            Ok(p) => p,
            Err(e) => {
                self.fail(format!("Audio output error: {e}"));
                return;
            }
        };
        let duration_ms = if duration_ms == 0 { player.total_ms() } else { duration_ms };
        self.auto_skips = 0;
        self.state.audio_loading = false;
        self.state.playing = true;
        self.state.paused = false;
        self.state.position_ms = 0;
        self.state.duration_ms = duration_ms;
        // Actual playable outputs share the existing seek API, regardless of source.
        // Unknown or short durations cannot form A/B.
        self.state.ab_repeat_available = self.state.ab_output_available(duration_ms);
        self.state.format_label = Self::audio_format_label(format, sample_rate);
        self.state.audio_backend = player.backend();
        self.state.error = None;
        if let Some(ms) = self.pending_seek.take() {
            let target = ms.min(duration_ms);
            let _ = player.seek_ms(target);
            self.state.position_ms = target;
        }
        if let Some(secs) = self.fade_in.take() {
            player.crossfade_in(secs)
        }
        self.publish();
        if let Some(track) = &self.state.now_playing {
            // Losing an entry of the history is not worth stopping the music for.
            let _ = self.api.library.played(track);
        }
        self.player = Some(player);
        self.run_active(duration_ms);
    }

    fn begin_track(&mut self, track: Track) -> Track {
        self.state.playback_generation = self.state.playback_generation.wrapping_add(1);
        self.state.ab_repeat_available = false;
        self.state.ab_repeat.clear();
        self.state.mix = None;
        self.state.now_playing = Some(track.clone());
        self.state.audio_loading = true;
        self.state.playing = false;
        self.state.paused = false;
        self.state.position_ms = self.pending_seek.unwrap_or_default().min(track.duration_ms);
        self.state.duration_ms = track.duration_ms;
        self.state.error = None;
        self.state.format_label.clear();
        self.stop_requested = false;
        self.publish();
        let (api, asked) = (self.api.clone(), track.clone());
        self.rt.spawn(async move { artist_names::ask(&api, &asked).await });
        track
    }

    /// Drains commands while a track is loading. Returns `true` if the current
    /// load was superseded by a new playback request or a stop.
    fn drain_during_load(&mut self) -> bool {
        let mut interrupted = false;
        while let Ok(cmd) = self.rx.try_recv() {
            match cmd {
                PlayerCommand::PlayContext {
                    label,
                    uri,
                    tracks,
                    start,
                } => {
                    self.queue.set_context(label, uri, tracks, start);
                    self.autoplay = None;
                    self.autoplay_suppress = None;
                    self.auto_skips = 0;
                    self.pending_auto = false;
                    self.sync_queue_state();
                    if let Some(t) = self.queue.current_track() {
                        self.pending = Some(t);
                        self.pending_seek = None;
                        interrupted = true;
                    }
                }
                PlayerCommand::PlayTrack(t) => {
                    self.queue.set_single(t.clone());
                    self.autoplay = None;
                    self.autoplay_suppress = None;
                    self.auto_skips = 0;
                    self.pending_auto = false;
                    self.sync_queue_state();
                    self.pending = Some(t);
                    self.pending_seek = None;
                    interrupted = true;
                }
                PlayerCommand::Next => {
                    if let Some(t) = self.queue.next_track(false) {
                        self.sync_queue_state();
                        self.pending = Some(t);
                        self.pending_seek = None;
                        self.auto_skips = 0;
                        self.pending_auto = false;
                        interrupted = true;
                    } else {
                        self.empty_next();
                    }
                }
                PlayerCommand::Previous => {
                    if let Some(t) = self.queue.previous_track() {
                        self.sync_queue_state();
                        self.pending = Some(t);
                        self.pending_seek = None;
                        self.auto_skips = 0;
                        self.pending_auto = false;
                        interrupted = true;
                    }
                }
                PlayerCommand::PlayUpcoming(i) => {
                    if let Some(t) = self.queue.select_upcoming(i) {
                        self.sync_queue_state();
                        self.pending = Some(t);
                        self.pending_seek = None;
                        self.auto_skips = 0;
                        self.pending_auto = false;
                        interrupted = true;
                    }
                }
                PlayerCommand::TogglePause => {}
                PlayerCommand::SetPaused(true) => {
                    self.pending = None;
                    self.state.paused = true;
                    self.state.audio_loading = false;
                    self.state.position_ms = self.pending_seek.unwrap_or_default();
                    interrupted = true;
                }
                PlayerCommand::Stop => {
                    self.pending = None;
                    self.pending_seek = None;
                    self.autoplay = None;
                    self.state.audio_loading = false;
                    self.state.playing = false;
                    self.state.paused = false;
                    self.stop_requested = true;
                    self.publish();
                    interrupted = true;
                }
                PlayerCommand::SeekMs(ms) => {
                    self.pending_seek = Some(ms);
                }
                other => {
                    self.apply_meta_command(other);
                }
            }
        }
        if interrupted {
            self.publish();
        }
        interrupted
    }

    /// Applies commands that don't need an active audio stream. Returns true if
    /// the command changed playback context / requested a new track.
    fn apply_meta_command(&mut self, cmd: PlayerCommand) -> bool {
        match cmd {
            PlayerCommand::Prefetch(uri) => self.prefetch_uri(&uri),
            PlayerCommand::SetCrossfade(ms) => self.crossfade_ms = ms,
            PlayerCommand::SetAutomix(bars) => self.automix = bars,
            PlayerCommand::SetBlockedArtists(artists) => {
                self.queue.set_blocked_artists(artists);
                self.sync_queue_state();
                self.publish();
            }
            PlayerCommand::SetVolume(v) => {
                self.state.volume = v.clamp(0.0, 1.5);
                self.publish();
            }
            PlayerCommand::SetEqualizer { enabled, gains } => {
                self.eq.set(enabled, &gains);
            }
            PlayerCommand::ToggleShuffle => {
                self.queue.toggle_shuffle();
                self.sync_queue_state();
                self.publish();
            }
            PlayerCommand::SetShuffle(on) => {
                self.queue.set_shuffle(on);
                self.sync_queue_state();
                self.publish();
            }
            PlayerCommand::CycleRepeat => {
                self.queue.cycle_repeat();
                self.sync_queue_state();
                self.publish();
            }
            PlayerCommand::SetRepeat(mode) => {
                self.queue.repeat = mode;
                self.sync_queue_state();
                self.publish();
            }
            PlayerCommand::ClearQueue => {
                self.queue.up_next.clear();
                self.sync_queue_state();
                self.publish();
            }
            PlayerCommand::SetOutput(id) => {
                if self.output == id { return false; }
                self.output = id;
                if let Some(stream) = self.player.take() {
                    self.pending_seek = Some(stream.position_ms());
                    stream.fade_out(Duration::from_millis(120));
                    if self.state.playing {
                        self.pending = self.state.now_playing.clone();
                        self.pending_auto = false;
                    }
                    return true;
                }
            }
            PlayerCommand::SetAutoAdvance(on) => {
                self.queue.auto_advance = on;
                self.state.auto_advance = on;
                self.publish();
            }
            PlayerCommand::AddToQueue(t) => {
                self.queue.add_to_queue(t);
                self.sync_queue_state();
                self.publish();
            }
            PlayerCommand::PlayNext(t) => {
                self.queue.play_next(t);
                self.sync_queue_state();
                self.publish();
            }
            PlayerCommand::PlayContext {
                label,
                uri,
                tracks,
                start,
            } => {
                self.queue.set_context(label, uri, tracks, start);
                self.autoplay = None;
                self.autoplay_suppress = None;
                self.auto_skips = 0;
                self.pending_auto = false;
                self.sync_queue_state();
                self.pending = self.queue.current_track();
                self.pending_seek = None;
                return true;
            }
            PlayerCommand::PlayTrack(t) => {
                self.queue.set_single(t.clone());
                self.autoplay = None;
                self.autoplay_suppress = None;
                self.auto_skips = 0;
                self.pending_auto = false;
                self.sync_queue_state();
                self.pending = Some(t);
                self.pending_seek = None;
                return true;
            }
            PlayerCommand::Next => {
                if let Some(t) = self.queue.next_track(false) {
                    self.sync_queue_state();
                    self.pending = Some(t);
                    self.pending_seek = None;
                    self.auto_skips = 0;
                    self.pending_auto = false;
                    return true;
                }
            }
            PlayerCommand::Previous => {
                if let Some(t) = self.queue.previous_track() {
                    self.sync_queue_state();
                    self.pending = Some(t);
                    self.pending_seek = None;
                    self.auto_skips = 0;
                    self.pending_auto = false;
                    return true;
                }
            }
            PlayerCommand::PlayUpcoming(i) => {
                if let Some(t) = self.queue.select_upcoming(i) {
                    self.sync_queue_state();
                    self.pending = Some(t);
                    self.pending_seek = None;
                    self.auto_skips = 0;
                    self.pending_auto = false;
                    return true;
                }
            }
            PlayerCommand::MoveUpcoming { from, to } => {
                if self.queue.move_upcoming(from, to) {
                    self.sync_queue_state();
                    self.publish();
                }
            }
            PlayerCommand::Stop => {
                self.pending = None;
                self.pending_seek = None;
                self.autoplay = None;
                self.stop_requested = true;
                self.state.ab_repeat_available = false;
                self.state.ab_repeat.clear();
                self.state.playing = false;
                self.state.paused = false;
                self.state.audio_loading = false;
                self.state.position_ms = 0;
                self.publish();
            }
            PlayerCommand::SetPaused(false) if !self.state.playing && !self.state.audio_loading => {
                self.pending = self.state.now_playing.clone();
                self.pending_auto = false;
                return self.pending.is_some();
            }
            PlayerCommand::TogglePause | PlayerCommand::SetPaused(_) => {
                // Handled by the active/idle loops.
            }
            PlayerCommand::SeekMs(_) | PlayerCommand::SetAbRepeat { .. } => {}
            PlayerCommand::Follow { tracks, index } => {
                self.queue.set_context("Listen Together".into(), PARTY.into(), tracks, index);
                self.autoplay = None;
                self.sync_queue_state();
                self.publish();
            }
            PlayerCommand::Restore {
                label,
                uri,
                tracks,
                index,
                position_ms,
                volume,
            } => {
                self.queue.set_context(label, uri, tracks, index);
                self.queue.up_next.clear();
                self.autoplay = None;
                self.autoplay_suppress = None;
                self.auto_skips = 0;
                self.pending_auto = false;
                self.state.volume = volume.clamp(0.0, 1.5);
                self.state.position_ms = position_ms;
                self.state.now_playing = self.queue.current_track();
                self.state.duration_ms = self.state.now_playing.as_ref().map_or(0, |t| t.duration_ms);
                self.state.ab_repeat_available = false;
                self.state.ab_repeat.clear();
                self.state.playback_generation = self.state.playback_generation.wrapping_add(1);
                self.pending_seek = (position_ms > 0).then_some(position_ms);
                self.sync_queue_state();
                self.publish();
            }
        }
        false
    }

    fn run_active(&mut self, mut duration_ms: u64) {
        self.mixing = None;
        let mut warmed = false;
        let (mut tick, mut heard) = (std::time::Instant::now(), 0);
        loop {
            let pos = self.player.as_ref().map_or(0, |p| p.position_ms());
            if self.mix(pos, duration_ms) {
                duration_ms = self.state.duration_ms;
                (warmed, heard) = (false, 0)
            }
            // Drain pending commands.
            loop {
                let cmd = match self.rx.try_recv() {
                    Ok(cmd) => cmd,
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        self.fade_player();
                        return;
                    }
                };
                match cmd {
                    PlayerCommand::SetPaused(paused) => {
                        if let Some(player) = self.player.as_ref() {
                            if paused { player.pause(); } else { player.resume(); }
                            self.state.paused = paused;
                            self.state.playing = !paused;
                            self.publish();
                        }
                    }
                    PlayerCommand::TogglePause => {
                        let toggled = if let Some(player) = self.player.as_ref() {
                            Some(player.toggle_pause())
                        } else {
                            None
                        };
                        if let Some(running) = toggled {
                            self.state.paused = !running;
                            self.state.playing = running;
                            self.publish();
                        }
                    }
                    PlayerCommand::SetVolume(v) => {
                        self.state.volume = v.clamp(0.0, 1.5);
                        if let Some(player) = self.player.as_ref() {
                            player.set_volume(self.state.volume);
                        }
                        self.publish();
                    }
                    PlayerCommand::SetAbRepeat { generation, action } => {
                        if self.unmix().is_some() {
                            // A jump to where it is lets go of the other song.
                            let _ = self.player.as_ref().map(|p| p.seek_ms(p.position_ms()));
                        }
                        if generation == self.state.playback_generation && self.state.ab_repeat_available {
                            if let Some(player) = self.player.as_ref() {
                                let position = player.position_ms();
                                if self.state.ab_repeat.apply(action, position, duration_ms) {
                                    // Apply B immediately, even while paused. Don't toggle playback.
                                    if let Some((start, _)) = self.state.ab_repeat.bounds() {
                                        if player.seek_ms(start).is_ok() {
                                            self.state.position_ms = start;
                                        } else {
                                            self.state.ab_repeat.clear();
                                        }
                                    }
                                    self.publish();
                                }
                            }
                        }
                    }
                    PlayerCommand::SeekMs(ms) => {
                        self.unmix();
                        let target = self.state.ab_repeat.seek_target(ms.min(duration_ms));
                        if let Some(player) = self.player.as_ref() {
                            if player.seek_ms(target).is_err() && self.state.ab_repeat != AbRepeat::Off {
                                self.state.ab_repeat.clear();
                                self.publish();
                                continue;
                            }
                        }
                        self.state.position_ms = target;
                        self.publish();
                    }
                    PlayerCommand::Stop => {
                        self.unmix();
                        self.stop_requested = true;
                        self.autoplay = None;
                        self.state.playing = false;
                        self.state.paused = false;
                        self.state.audio_loading = false;
                        self.state.position_ms = 0;
                        self.state.format_label.clear();
                        self.state.ab_repeat_available = false;
                        self.state.ab_repeat.clear();
                        self.publish();
                        self.fade_player();
                        return;
                    }
                    PlayerCommand::Next => {
                        if let Some(t) = self.mixed_in().or_else(|| self.queue.next_track(false)) {
                            self.sync_queue_state();
                            self.pending = Some(t);
                            self.pending_seek = None;
                            self.auto_skips = 0;
                            self.pending_auto = false;
                            self.fade_player();
                            return;
                        } else if self.next_from_autoplay() {
                            return;
                        }
                    }
                    PlayerCommand::Previous => {
                        self.unmix();
                        self.state.ab_repeat.clear();
                        let pos = self
                            .player
                            .as_ref()
                            .map(|p| p.position_ms())
                            .unwrap_or(0);
                        if pos > 3000 {
                            if let Some(player) = self.player.as_ref() {
                                let _ = player.seek_ms(0);
                            }
                            self.state.position_ms = 0;
                            self.publish();
                        } else if let Some(t) = self.queue.previous_track() {
                            self.sync_queue_state();
                            self.pending = Some(t);
                            self.pending_seek = None;
                            self.auto_skips = 0;
                            self.pending_auto = false;
                            self.fade_player();
                            return;
                        } else {
                            if let Some(player) = self.player.as_ref() {
                                let _ = player.seek_ms(0);
                            }
                            self.state.position_ms = 0;
                            self.publish();
                        }
                    }
                    other => {
                        let mixing = self.unmix();
                        let changes_track = self.apply_meta_command(other);
                        if changes_track {
                            self.fade_player();
                            return;
                        }
                        self.remix(mixing)
                    }
                }
            }
            if self.stop_requested || self.pending.is_some() {
                self.fade_player();
                return;
            }
            self.absorb_autoplay();
            self.maybe_prefetch_autoplay();
            self.take_artist_names();
            let Some(player) = self.player.as_ref() else {
                return;
            };
            let pos = player.position_ms();
            // Open the output again at the same place: now, or on the next press of play.
            if player.is_lost() {
                self.unmix();
                self.reopen_output(pos);
                return;
            }
            let pos = player.position_ms();
            let finished = player.is_finished();
            if self.state.ab_repeat != AbRepeat::Off && player.stream_error().is_some() {
                self.state.ab_repeat.clear();
                self.state.ab_repeat_available = false;
                self.publish();
            }
            if let Some(target) = self.state.ab_repeat.loop_target(pos, duration_ms, self.state.is_playing(), finished) {
                if player.stream_error().is_none() && player.seek_ms(target).is_ok() {
                    player.resume();
                    self.state.position_ms = target;
                    self.publish();
                    std::thread::sleep(Duration::from_millis(25));
                    continue;
                }
                // Failed loop seeks must not trap the player in a retry cycle.
                self.state.ab_repeat.clear();
                self.publish();
            }
            if finished {
                if let Some(m) = self.mixing.take() {
                    self.queue = m.into_before()
                }
                if let Some(error) = player.stream_error() {
                    self.fail(format!("Decode error: {error}"));
                    return;
                }
                // Repeat-one restarts in place.
                if self.queue.auto_advance && self.queue.repeat == RepeatMode::Track {
                    let _ = player.seek_ms(0);
                    player.resume();
                    self.state.position_ms = 0;
                    self.state.playing = true;
                    self.state.paused = false;
                    self.state.finished_serial = self.state.finished_serial.wrapping_add(1);
                    self.publish();
                    std::thread::sleep(Duration::from_millis(20));
                    continue;
                }
                let next = if self.queue.auto_advance {
                    self.queue.next_track(true)
                } else {
                    None
                };
                let want_autoplay =
                    next.is_none() && self.can_autoplay() && self.autoplay_seed().is_some();
                self.state.ab_repeat_available = false;
                self.state.ab_repeat.clear();
                self.state.playing = false;
                self.state.paused = false;
                self.state.position_ms = duration_ms;
                self.state.duration_ms = duration_ms;
                self.state.finished_serial = self.state.finished_serial.wrapping_add(1);
                if want_autoplay {
                    self.state.audio_loading = true;
                    self.state.format_label = "Finding more music…".into();
                    self.publish();
                    self.player = None;
                    self.maybe_prefetch_autoplay();
                    if let Some(tracks) = self.wait_for_autoplay() {
                        if self.stop_requested || self.pending.is_some() {
                            return;
                        }
                        if self.queue.append_autoplay(tracks) > 0 {
                            if let Some(t) = self.queue.next_track(true) {
                                self.sync_queue_state();
                                self.pending = Some(t);
                                self.pending_auto = true;
                                return;
                            }
                        }
                    }
                    if self.pending.is_some() || self.stop_requested {
                        return;
                    }
                    self.state.audio_loading = false;
                    self.state.format_label.clear();
                    self.publish();
                    return;
                }
                self.publish();
                if let Some(t) = next {
                    self.sync_queue_state();
                    self.pending = Some(t);
                    self.pending_auto = true;
                }
                self.player = None;
                return;
            }
            // After a sleep of the computer the last tick is long ago.
            let step = tick.elapsed().as_millis().min(1000) as u64;
            tick = std::time::Instant::now();
            heard += if self.state.playing { step } else { 0 };
            if let Some(track) = self.state.now_playing.as_ref().filter(|_| heard >= 5000) {
                self.api.library.replay.heard(track, heard, wavly_core::user_data::local_ms());
                heard = 0
            }
            let changed = self.state.position_ms != pos;
            self.state.position_ms = pos;
            self.state.duration_ms = duration_ms;
            // Wait out rapid skips, then warm the next track early enough to
            // cover slower links (especially Linux/WSL) before this one ends.
            if !warmed && self.state.playing && self.queue.auto_advance
                && self.queue.repeat != RepeatMode::Track
                && (pos >= 1500 || duration_ms.saturating_sub(pos) <= 12000) {
                warmed = true;
                self.prefetch_next();
            }
            if changed {
                self.publish();
            }
            if self.crossfade_due(pos, duration_ms) {
                if let (Some(next), Some(player)) = (self.queue.next_track(true), self.player.take()) {
                    let secs = duration_ms.saturating_sub(pos) as f32 / 1000.;
                    player.crossfade_out(secs);
                    self.fade_in = Some(secs);
                    self.state.finished_serial = self.state.finished_serial.wrapping_add(1);
                    self.sync_queue_state();
                    self.pending = Some(next);
                    self.pending_auto = true;
                    return;
                }
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    /// Whether the next song should start under the end of this one. It must be here already:
    /// loading it would turn the overlap into a gap.
    fn crossfade_due(&self, pos: u64, duration_ms: u64) -> bool {
        let left = duration_ms.saturating_sub(pos);
        // What AutoMix could not make sense of in time fades over at its end.
        let overlap = if self.automix.is_some() { self.crossfade_ms.max(6000) } else { self.crossfade_ms };
        // Songs shorter than three overlaps would be mostly fading.
        let due = overlap > 0 && left <= overlap && left > 500 && duration_ms >= overlap * 3;
        due && self.mixing.is_none() && self.state.playing
            && self.queue.auto_advance
            && self.queue.repeat != RepeatMode::Track
            && self.state.ab_repeat == AbRepeat::Off
            && self.queue.upcoming(1).first().is_some_and(|n| {
                wavly_core::local_files::is_local_uri(&n.track.uri) || self.cache.open(&n.track.uri).is_some()
            })
    }

    /// Continues on the device that is there now after the output was unplugged
    /// or reconfigured, while refusing to loop on a device that keeps vanishing.
    fn reopen_output(&mut self, position_ms: u64) {
        const WINDOW: Duration = Duration::from_secs(15);
        self.player = None;
        self.pending_seek = Some(position_ms);
        self.device_losses.retain(|at| at.elapsed() < WINDOW);
        self.device_losses.push(Instant::now());
        if !self.state.playing {
            // Paused: the next resume opens the output again.
            return;
        }
        if self.device_losses.len() > 4 {
            self.fail("Audio output error: the output device keeps disconnecting".into());
            return;
        }
        // Mostly it was a restart, which takes the server a moment.
        if !cfg!(test) {
            std::thread::sleep(Duration::from_secs(1));
        }
        self.pending = self.state.now_playing.clone();
        self.pending_auto = false;
    }

    fn run(mut self) {
        loop {
            // Wait for work while idle.
            if self.player.is_none() && self.pending.is_none() {
                match self.rx.recv() {
                    Ok(PlayerCommand::TogglePause) => {
                        if let Some(track) = self.state.now_playing.clone() {
                            self.pending = Some(track);
                        } else if let Some(track) = self.queue.current_track() {
                            self.pending = Some(track);
                        }
                        self.auto_skips = 0;
                        self.pending_auto = false;
                        continue;
                    }
                    Ok(PlayerCommand::SeekMs(ms)) if self.state.paused => {
                        self.state.position_ms = ms.min(self.state.duration_ms);
                        self.pending_seek = Some(self.state.position_ms);
                        self.publish();
                        continue;
                    }
                    Ok(PlayerCommand::SeekMs(ms)) => {
                        // If a track is loaded but currently idle (e.g. finished),
                        // restart it from the requested position.
                        if let Some(track) = self.state.now_playing.clone() {
                            self.pending = Some(track);
                            self.pending_seek = Some(ms);
                        }
                        self.auto_skips = 0;
                        self.pending_auto = false;
                        continue;
                    }
                    Ok(PlayerCommand::Next) => {
                        // Advance the existing queue first; only ask autoplay for
                        // a continuation when the queue is exhausted.
                        let changes = self.apply_meta_command(PlayerCommand::Next);
                        if !changes {
                            let _ = self.next_from_autoplay();
                        }
                        continue;
                    }
                    Ok(cmd) => {
                        let changes = self.apply_meta_command(cmd);
                        if !changes && self.pending.is_none() {
                            continue;
                        }
                    }
                    Err(_) => return,
                }
            }
            // Start pending tracks; commands received during loading can queue
            // another pending track.
            while let Some(track) = self.pending.take() {
                self.stop_requested = false;
                self.start_pending(track);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wavly_core::catalog::Track;

    fn track(id: &str) -> Track {
        Track {
            uri: format!("wavly:track:{id}"),
            title: id.into(),
            artist_names: "Artist".into(),
            playable: true,
            ..Default::default()
        }
    }

    fn artist_track(id: &str, artist: &str) -> Track {
        let mut t = track(id);
        t.artists = vec![wavly_core::catalog::ArtistRef {
            uri: format!("wavly:artist:{artist}"),
            name: artist.into(),
        }];
        t
    }

    #[test]
    fn blocked_artists_are_skipped_everywhere() {
        let mut q = QueueModel::new();
        q.set_blocked_artists(vec!["wavly:artist:a".into()]);
        let tracks = vec![
            artist_track("1", "a"),
            artist_track("2", "b"),
            artist_track("3", "a"),
            artist_track("4", "c"),
        ];
        q.set_context("Mix".into(), "wavly:playlist:1".into(), tracks, 1);
        q.add_to_queue(artist_track("q1", "a"));
        q.add_to_queue(artist_track("q2", "c"));
        let up: Vec<_> = q.upcoming(10).into_iter().map(|u| u.track.title).collect();
        assert_eq!(up, ["q2", "4"]);
        assert_eq!(q.next_track(true).unwrap().title, "q2");
        assert_eq!(q.next_track(true).unwrap().title, "4");
        assert!(q.next_track(true).is_none());
        assert_eq!(q.previous_track().unwrap().title, "2");
        assert!(q.previous_track().is_none());
        q.set_single(artist_track("5", "b"));
        assert_eq!(q.append_autoplay(vec![artist_track("x", "a"), artist_track("y", "b")]), 1);
        assert_eq!(q.next_track(true).unwrap().title, "y");
        q.set_blocked_artists(vec![]);
        q.set_context("Mix".into(), "wavly:playlist:1".into(), vec![artist_track("1", "a"), artist_track("2", "b")], 0);
        assert_eq!(q.next_track(true).unwrap().title, "2");
    }

    #[test]
    fn only_a_final_answer_skips_a_song() {
        let status = |status| CoreError::Status { status, body: String::new() };
        assert!(refused(&CoreError::Unplayable("Sign in to confirm your age".into())) && refused(&status(403)));
        assert!(!refused(&status(500)) && !refused(&status(429)));
    }

    #[test]
    fn context_next_previous_and_repeat() {
        let mut q = QueueModel::new();
        let tracks: Vec<Track> = (0..3).map(|i| track(&i.to_string())).collect();
        q.set_context("ctx".into(), "wavly:playlist:p".into(), tracks, 0);
        assert_eq!(q.next_track(true).unwrap().uri, "wavly:track:1");
        assert_eq!(q.next_track(true).unwrap().uri, "wavly:track:2");
        assert!(q.next_track(true).is_none());
        q.repeat = RepeatMode::Context;
        assert_eq!(q.next_track(true).unwrap().uri, "wavly:track:0");
        assert_eq!(q.previous_track().unwrap().uri, "wavly:track:2");
        assert_eq!(q.previous_track().unwrap().uri, "wavly:track:1");
        let up = q.upcoming(10);
        assert_eq!(up.len(), 3);
        assert_eq!(up[0].track.uri, "wavly:track:2");
        assert_eq!(up[1].track.uri, "wavly:track:0");
        assert_eq!(up[2].track.uri, "wavly:track:1");
    }

    #[test]
    fn user_queue_wins_over_context() {
        let mut q = QueueModel::new();
        q.set_context("ctx".into(), "c".into(), vec![track("a"), track("b")], 0);
        q.play_next(track("q1"));
        q.add_to_queue(track("q2"));
        let up = q.upcoming(10);
        assert_eq!(up[0].track.title, "q1");
        assert_eq!(up[1].track.title, "q2");
        assert_eq!(up[2].track.title, "b");
        assert_eq!(q.next_track(true).unwrap().title, "q1");
        assert_eq!(q.next_track(true).unwrap().title, "q2");
        assert_eq!(q.next_track(true).unwrap().title, "b");
        assert_eq!(q.context_index, 1);
    }

    #[test]
    fn shuffle_visits_every_track_once() {
        let mut q = QueueModel::new();
        q.set_shuffle(true);
        let tracks: Vec<Track> = (0..8).map(|i| track(&i.to_string())).collect();
        q.set_context("ctx".into(), "c".into(), tracks, 3);
        let mut seen = vec![3usize];
        for _ in 0..7 {
            let t = q.next_track(true).unwrap();
            let idx: usize = t.title.parse().unwrap();
            assert!(!seen.contains(&idx), "duplicate {idx}");
            seen.push(idx);
        }
        assert!(q.next_track(true).is_none());
        seen.sort();
        assert_eq!(seen, (0..8).collect::<Vec<_>>());
    }

    #[test]
    fn select_upcoming_user_and_context() {
        let mut q = QueueModel::new();
        q.set_context("ctx".into(), "c".into(), vec![track("a"), track("b"), track("c")], 0);
        q.add_to_queue(track("u"));
        let up = q.upcoming(10);
        assert_eq!(up.len(), 3); // u, b, c (context index 0 => next b)
        let picked = q.select_upcoming(0).unwrap();
        assert_eq!(picked.title, "u");
        assert!(q.up_next.is_empty());
        let picked = q.select_upcoming(1).unwrap(); // after removal upcoming = b, c
        assert_eq!(picked.title, "c");
        assert_eq!(q.context_index, 2);
    }

    #[test]
    fn autoplay_continues_after_context_end() {
        let mut q = QueueModel::new();
        q.set_context("ctx".into(), "wavly:playlist:p".into(), vec![track("a"), track("b")], 0);
        assert_eq!(q.next_track(true).unwrap().title, "b");
        assert!(q.next_track(true).is_none());
        assert_eq!(q.append_autoplay(vec![track("x"), track("y")]), 2);
        assert_eq!(q.append_autoplay(vec![track("x"), track("z")]), 1);
        let up = q.upcoming(10);
        assert_eq!(up.len(), 3);
        assert_eq!(up[0].track.title, "x");
        assert!(matches!(up[0].source, UpcomingSource::Autoplay(0)));
        assert_eq!(q.next_track(true).unwrap().title, "x");
        assert_eq!(q.current_track().unwrap().title, "x");
        assert_eq!(q.next_track(true).unwrap().title, "y");
        assert_eq!(q.previous_track().unwrap().title, "x");
        assert_eq!(q.previous_track().unwrap().title, "b");
        assert_eq!(q.current_track().unwrap().title, "b");
        assert_eq!(q.next_track(true).unwrap().title, "x");
        assert_eq!(q.next_track(true).unwrap().title, "y");
        assert_eq!(q.next_track(true).unwrap().title, "z");
        assert!(q.next_track(true).is_none());
    }

    #[test]
    fn shuffle_then_autoplay_keeps_context_order_intact() {
        let mut q = QueueModel::new();
        q.set_shuffle(true);
        let tracks: Vec<Track> = (0..4).map(|i| track(&i.to_string())).collect();
        q.set_context("ctx".into(), "wavly:playlist:p".into(), tracks, 0);
        for _ in 0..3 {
            assert!(q.next_track(true).is_some());
        }
        assert!(q.next_track(true).is_none());
        assert_eq!(q.append_autoplay(vec![track("x"), track("y")]), 2);
        let up = q.upcoming(10);
        assert_eq!(up.len(), 2);
        assert_eq!(up[0].track.title, "x");
        assert!(matches!(up[0].source, UpcomingSource::Autoplay(0)));
        assert_eq!(q.next_track(true).unwrap().title, "x");
        assert_eq!(q.next_track(true).unwrap().title, "y");
        assert!(q.next_track(true).is_none());
    }

    #[test]
    fn select_upcoming_autoplay_track() {
        let mut q = QueueModel::new();
        q.set_context("ctx".into(), "wavly:playlist:p".into(), vec![track("a")], 0);
        q.append_autoplay(vec![track("x"), track("y"), track("z")]);
        let up = q.upcoming(10);
        assert_eq!(up[0].track.title, "x");
        assert_eq!(up[1].track.title, "y");
        let picked = q.select_upcoming(1).unwrap();
        assert_eq!(picked.title, "y");
        assert_eq!(q.current_track().unwrap().title, "y");
        assert_eq!(q.next_track(true).unwrap().title, "z");
        assert_eq!(q.previous_track().unwrap().title, "y");
    }

    #[tokio::test]
    async fn the_queue_takes_a_name_that_is_learned_while_it_plays() {
        use wavly_core::{catalog::ArtistRef, library::Library};
        let dir = tempfile::tempdir().unwrap();
        let api = ApiClient::with_library(Arc::new(Library::open(&dir.path().join("l.json"), None)));
        let (_tx, rx) = mpsc::channel();
        let shared = Arc::new(Mutex::new(Arc::new(PlayerState::default())));
        let mut e = Engine::new(shared.clone(), rx, api, AudioCache::new(dir.path(), 1), tokio::runtime::Handle::current(), Default::default());
        let by = |id: &str| Track { artists: vec![ArtistRef { uri: "wavly:artist:UC_engine".into(), name: "Muhammad Tulus".into() }], ..artist_track(id, "Muhammad Tulus") };
        e.queue.set_context("Gajah".into(), String::new(), vec![by("a"), by("b")], 0);
        e.state.now_playing = e.queue.current_track();
        artist_names::learn("UC_engine", "Tulus");
        e.take_artist_names();
        let state = shared.lock().unwrap().clone();
        assert_eq!((state.now_playing.as_ref().unwrap().artist_names.as_str(), state.upcoming[0].track.artist_names.as_str()), ("Tulus", "Tulus"));
    }
}
