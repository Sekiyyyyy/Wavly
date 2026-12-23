//! Makes the player obey the party, and the party obey this player.
//!
//! In a party a press does not reach the player. It goes to the server, and what the server says
//! then is what every device does, this one too. So two people who press at once can not end up
//! in different places, and nothing done here can come back as a press.

use super::*;
use wavly_core::party::{Party, Playback, Song, State, Trouble, UPCOMING};

/// The context of what a party plays.
pub const PARTY: &str = "wavly:party";
/// AutoPlay keeps this many songs waiting.
const SUPPLY: usize = 10;
/// Being this far off after a press is heard, so it is put right at once.
const EXACT: i64 = 120;
/// Later on only this much is worth a jump in the sound.
const DRIFT: i64 = 1200;

#[derive(Default)]
pub(super) struct Together {
    pub party: Party,
    /// This device is paused, and the party is not.
    resting: Arc<AtomicBool>,
}
use std::sync::atomic::{AtomicBool, Ordering};

impl Together {
    pub fn rest(&self) {
        self.resting.store(self.party.active(), Ordering::Relaxed)
    }
    /// Takes what is a matter of the party, and hands the rest back for the player.
    pub fn take(&self, now: &PlayerState, cmd: PlayerCommand) -> Option<PlayerCommand> {
        use PlayerCommand::*;
        if !self.party.with(|s| s.code.is_some() && s.live) {
            return Some(cmd);
        }
        let s = self.party.state();
        match cmd {
            Prefetch(_) | SetVolume(_) | SetEqualizer { .. } | SetCrossfade(_) | SetAutomix(_) | SetBlockedArtists(_) | SetOutput(_) => return Some(cmd),
            SetAbRepeat { .. } | Restore { .. } | Follow { .. } => return None,
            ToggleShuffle | SetShuffle(_) | CycleRepeat | SetRepeat(_) | SetAutoAdvance(_) => {
                self.party.tell(Trouble::Refused("A party has one order for everybody. Shuffle and repeat are back after it.".into()));
                return None;
            }
            _ => (),
        }
        let party = &self.party;
        if s.locked() {
            match cmd {
                TogglePause | SetPaused(_) | Stop => {
                    let rest = match cmd { SetPaused(rest) => rest, Stop => true, _ => !self.resting.load(Ordering::Relaxed) };
                    self.resting.store(rest, Ordering::Relaxed);
                    // What it wakes up to is where the party is by then.
                    return rest.then_some(SetPaused(true));
                }
                _ => party.tell(Trouble::Refused("The host controls the music in this party.".into())),
            }
            return None;
        }
        // Whoever comes back to a party that plays on only means this device.
        if self.resting.swap(false, Ordering::Relaxed) && matches!(cmd, TogglePause | SetPaused(false)) && s.playback.is_playing {
            return None;
        }
        let at = s.at();
        let start = |t: &Track| match Song::of(t, false) {
            Some(song) => {
                // What somebody queued by hand carries on after it.
                let rest = s.upcoming().iter().filter(|q| !q.from_autoplay).take(UPCOMING).cloned();
                let queue: Vec<Song> = std::iter::once(song).chain(rest).collect();
                // The queue first: a song that points into an order nobody has yet plays the wrong one.
                party.set_queue(&queue, 0);
                party.set_track(&queue[0], 0, 0, true)
            }
            None => party.tell(Trouble::Refused("Files on this device can’t be played in a party.".into())),
        };
        let pause = |rest: bool| if rest { party.pause(now.position_ms) } else { party.play(s.position()) };
        match cmd {
            // Nothing plays yet, so the party gets what is here.
            TogglePause | SetPaused(false) if s.playback.track.is_none() => now.now_playing.iter().for_each(start),
            PlayContext { tracks, start: n, .. } => tracks.get(n).into_iter().for_each(start),
            PlayTrack(t) => start(&t),
            TogglePause => pause(s.playback.is_playing),
            SetPaused(rest) => pause(rest),
            Stop => pause(true),
            SeekMs(ms) => party.seek(ms),
            Next => step(party, &s, at.map(|n| n + 1)),
            Previous if now.position_ms > 3000 || at.unwrap_or(0) == 0 => party.seek(0),
            Previous => step(party, &s, at.map(|n| n - 1)),
            PlayUpcoming(n) => step(party, &s, at.map(|at| at + 1 + n)),
            MoveUpcoming { from, to } => {
                if let Some(at) = at { party.move_song(at + 1 + from, at + 1 + to) }
            }
            PlayNext(t) | AddToQueue(t) if at.is_none() => start(&t),
            PlayNext(t) => match Song::of(&t, false) { Some(song) => party.add(&[song], true), None => start(&t) },
            AddToQueue(t) => match Song::of(&t, false) { Some(song) => party.add(&[song], false), None => start(&t) },
            ClearQueue => party.clear(),
            _ => (),
        }
        None
    }
}
/// Has the party play the song at a place of its queue.
fn step(party: &Party, s: &State, n: Option<usize>) {
    if let Some((n, song)) = n.and_then(|n| Some((n, s.queue.items.get(n)?))) {
        party.set_track(song, n, 0, true)
    }
}

/// Follows a party until it is over.
pub(super) struct Follower {
    player: Player,
    api: ApiClient,
    /// What played before, and how. It comes back afterwards.
    before: Arc<PlayerState>,
    /// The song that was handed to the player, and when.
    given: Option<(String, Instant)>,
    /// The queue that was.
    queue: i64,
    /// The press everybody lands on, how often to try, and when the player has settled again.
    press: (i64, u64, String),
    tries: u8,
    settled: Instant,
    /// Milliseconds a jump of this player takes.
    late: i64,
    strikes: u8,
    /// The state after which the next song was asked for.
    asked: Option<i64>,
    /// The song AutoPlay was asked to go on from.
    supplied: String,
}

impl Follower {
    pub fn start(player: Player, api: ApiClient) {
        let before = player.snapshot();
        let mut me = Self {
            player, api, before, given: None, queue: -1, press: Default::default(), tries: 0,
            settled: Instant::now(), late: 0, strikes: 0, asked: None, supplied: String::new(),
        };
        me.player.together.resting.store(false, Ordering::Relaxed);
        for cmd in [PlayerCommand::SetShuffle(false), PlayerCommand::SetRepeat(RepeatMode::Off), PlayerCommand::SetAutoAdvance(false)] {
            me.order(cmd)
        }
        tokio::spawn(async move {
            let party = me.party().clone();
            while party.active() {
                let wait = me.tick();
                let _ = tokio::time::timeout(wait, party.changed()).await;
            }
            me.back()
        });
    }
    fn party(&self) -> &Party {
        &self.player.together.party
    }
    /// Past the party.
    fn order(&self, cmd: PlayerCommand) {
        let _ = self.player.tx.send(cmd);
    }
    fn back(&self) {
        let b = &self.before;
        self.order(PlayerCommand::Stop);
        self.order(PlayerCommand::SetShuffle(b.shuffle));
        self.order(PlayerCommand::SetRepeat(b.repeat));
        self.order(PlayerCommand::SetAutoAdvance(b.auto_advance));
        if let Some(t) = &b.now_playing {
            // shortcut: what was played before it is gone, keep the whole context if that is missed.
            let tracks = std::iter::once(t.clone()).chain(b.upcoming.iter().map(|u| u.track.clone())).collect();
            let (label, uri) = (b.context_label.clone(), b.context_uri.clone());
            self.order(PlayerCommand::Restore { label, uri, tracks, index: 0, position_ms: b.position_ms, volume: self.player.snapshot().volume });
            if b.is_playing() {
                self.order(PlayerCommand::SetPaused(false))
            }
        }
    }
    /// Brings the player to where the party is. Returns when to look again.
    fn tick(&mut self) -> Duration {
        let usual = Duration::from_millis(250);
        let s = self.party().state();
        if !s.synced() {
            return usual;
        }
        let p = self.player.snapshot();
        let Some(song) = s.playback.track.clone() else {
            self.seed(&s, &p);
            return usual;
        };
        self.supply(&s, &song);
        if p.now_playing.as_ref().is_none_or(|t| t.uri != song.uri()) {
            self.give(&s, &song, p.volume);
            return Duration::from_millis(60);
        }
        self.given = None;
        // The host's own song plays on when it becomes that of the party.
        if (self.queue != s.queue.seq || p.context_uri != PARTY) && s.at().is_some() {
            self.queue = s.queue.seq;
            let (tracks, index) = order(&s, &song);
            self.order(PlayerCommand::Follow { tracks, index });
            if let Some(next) = s.upcoming().first() {
                self.order(PlayerCommand::Prefetch(next.uri()))
            }
        }
        if p.audio_loading || Instant::now() < self.settled {
            return Duration::from_millis(60);
        }
        if self.player.together.resting.load(Ordering::Relaxed) {
            return usual;
        }
        let (here, want) = (p.position_ms as i64, s.position() as i64);
        if !s.playback.is_playing {
            if p.is_playing() {
                self.order(PlayerCommand::SetPaused(true))
            } else if p.paused && (here - want).abs() > 400 {
                self.order(PlayerCommand::SeekMs(want as u64));
                self.settle(400)
            }
            return usual;
        }
        let wait = s.until_start();
        if !wait.is_zero() {
            // Late is what this is there to avoid, so not the next look but the very moment.
            return wait;
        }
        let end = p.duration_ms.max(1) as i64;
        if !p.is_playing() && !p.paused && here >= end && want > end - 3000 {
            self.ended(&s);
            return usual;
        }
        if !p.is_playing() {
            // What can't be played here would be asked for again and again.
            if p.error.is_some() && self.press == press(&s.playback) {
                return usual;
            }
            // A player at rest starts by itself where it is told to go.
            self.order(PlayerCommand::SeekMs((want + self.late) as u64));
            if p.paused {
                self.order(PlayerCommand::SetPaused(false))
            }
            self.press = press(&s.playback);
            self.tries = 3;
            self.settle(500);
            return Duration::from_millis(60);
        }
        let off = here - want;
        if self.press != press(&s.playback) {
            self.press = press(&s.playback);
            self.tries = 3
        } else if self.tries > 0 && self.tries < 3 {
            // It landed late by this much, so the next jump goes further.
            self.late = (self.late - off).clamp(0, 1500)
        }
        // The names of songs come with their length, and the sound itself may be a little longer.
        if want >= end - 1500 || off.abs() <= if self.tries > 0 { EXACT } else { DRIFT } {
            (self.tries, self.strikes) = (0, 0);
            return usual;
        }
        if self.tries == 0 {
            self.strikes += 1;
            if self.strikes < 3 {
                return usual;
            }
            (self.strikes, self.tries) = (0, 3)
        }
        self.tries -= 1;
        self.order(PlayerCommand::SeekMs((want + self.late) as u64));
        self.settle(600);
        usual
    }
    fn settle(&mut self, ms: u64) {
        self.settled = Instant::now() + Duration::from_millis(ms)
    }
    /// Hands the song of the party to the player, which waits with it for the common start.
    fn give(&mut self, s: &State, song: &Song, volume: f32) {
        let uri = song.uri();
        if self.given.as_ref().is_some_and(|g| g.0 == uri && g.1.elapsed() < Duration::from_secs(5)) {
            return;
        }
        self.given = Some((uri, Instant::now()));
        self.queue = s.queue.seq;
        let (tracks, index) = order(s, song);
        self.order(PlayerCommand::Stop);
        self.order(PlayerCommand::Restore { label: "Listen Together".into(), uri: PARTY.into(), tracks, index, position_ms: s.position(), volume })
    }
    /// A new party plays nothing yet. Its host brings what plays here.
    fn seed(&mut self, s: &State, p: &PlayerState) {
        if !s.you.is_host || self.asked.replace(s.playback.seq) == Some(s.playback.seq) {
            return;
        }
        let mine = p.upcoming.iter().filter(|u| !matches!(u.source, UpcomingSource::Context(_)));
        let mine = mine.filter_map(|u| Song::of(&u.track, matches!(u.source, UpcomingSource::Autoplay(_))));
        if let Some(now) = p.now_playing.as_ref().and_then(|t| Song::of(t, false)) {
            let queue: Vec<Song> = std::iter::once(now).chain(mine.take(UPCOMING)).collect();
            self.party().set_queue(&queue, 0);
            self.party().set_track(&queue[0], 0, p.position_ms, p.is_playing())
        }
    }
    /// The song is over here. One member moves the party on, and the others wait for it a while.
    fn ended(&mut self, s: &State) {
        let seq = s.playback.seq;
        if self.asked == Some(seq) || s.locked() || s.upcoming().is_empty() {
            return;
        }
        if !s.leads() && self.strikes < 8 {
            self.strikes += 1;
            return;
        }
        self.strikes = 0;
        self.asked = Some(seq);
        step(self.party(), s, s.at().map(|n| n + 1))
    }
    /// Keeps similar songs waiting in the queue, if this is the member who does that.
    fn supply(&mut self, s: &State, song: &Song) {
        let waiting = s.upcoming().iter().filter(|q| q.from_autoplay).count();
        let due = s.playback.autoplay_enabled && s.at().is_some() && waiting < SUPPLY && s.leads();
        if !due || self.supplied == song.video_id {
            return;
        }
        self.supplied = song.video_id.clone();
        let (api, party, uri) = (self.api.clone(), self.party().clone(), song.uri());
        tokio::spawn(async move {
            let Ok(found) = catalog::load_autoplay(&api, &uri).await else { return };
            let s = party.state();
            let known = |id: &str| s.queue.items.iter().any(|q| q.video_id == id);
            let fresh: Vec<Song> = found.iter().filter_map(|t| Song::of(t, true)).filter(|q| !known(&q.video_id)).take(SUPPLY - waiting).collect();
            if s.playback.track.is_some_and(|t| t.uri() == uri) && !fresh.is_empty() {
                party.add(&fresh, false)
            }
        });
    }
}
fn press(p: &Playback) -> (i64, u64, String) {
    (p.anchor_ms, p.position_ms, p.track.as_ref().map(|t| t.video_id.clone()).unwrap_or_default())
}
/// The songs of the party with the place of the one that plays. One that is not in the queue is
/// played on its own, never the first of the queue instead.
fn order(s: &State, song: &Song) -> (Vec<Track>, usize) {
    match s.at() {
        Some(at) => (s.queue.items.iter().map(Song::track).collect(), at),
        None => (vec![song.track()], 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wavly_core::library::Library;

    /// Quiet noise, so nothing takes it for the end.
    fn wav(secs: u32) -> Vec<u8> {
        let data: Vec<u8> = (0..8000 * secs).flat_map(|n| ((n % 7) as i16).to_le_bytes()).collect();
        let mut out = b"RIFF".to_vec();
        out.extend((36 + data.len() as u32).to_le_bytes());
        out.extend(b"WAVEfmt ");
        out.extend(16u32.to_le_bytes());
        out.extend([1u16, 1].map(u16::to_le_bytes).concat());
        out.extend([8000u32, 16000].map(u32::to_le_bytes).concat());
        out.extend([2u16, 16].map(u16::to_le_bytes).concat());
        out.extend(b"data");
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
        out
    }
    async fn until(what: &str, secs: f32, done: impl Fn() -> bool) {
        let since = Instant::now();
        while !done() {
            assert!(since.elapsed().as_secs_f32() < secs, "{what}");
            tokio::time::sleep(Duration::from_millis(30)).await
        }
    }

    /// Two players without sound and the real server of the Wavly repository (`backend`), named in
    /// WAVLY_PARTY_TEST. Also needs WAVLY_FIXTURE, or it would be heard.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn two_devices_stay_together() {
        let server = std::env::var("WAVLY_PARTY_TEST").expect("the address of a server");
        assert!(std::env::var_os("WAVLY_FIXTURE").is_some());
        let dir = tempfile::tempdir().unwrap();
        let device = |name: &str| {
            let api = ApiClient::with_library(Arc::new(Library::open(&dir.path().join(format!("{name}.json")), None)));
            let cache = AudioCache::new(dir.path().join(name).join("audio"), 1 << 30);
            for id in ["a", "b", "own"] {
                cache.put(&format!("wavly:track:{id}"), 140, &wav(9)).unwrap()
            }
            (Player::spawn_with(api.clone(), cache), api)
        };
        let song = |id: &str| Track { uri: format!("wavly:track:{id}"), title: id.into(), duration_ms: 9000, playable: true, ..Default::default() };
        let (host, host_api) = device("host");
        let (guest, guest_api) = device("guest");
        let plays = |p: &Player, id: &str| p.snapshot().now_playing.as_ref().is_some_and(|t| t.title == id);
        let apart = || (host.snapshot().position_ms as i64 - guest.snapshot().position_ms as i64).abs();

        host.play_track(song("a"));
        guest.play_track(song("own"));
        until("both play on their own", 2., || host.snapshot().is_playing() && guest.snapshot().is_playing()).await;
        guest.send(PlayerCommand::SetPaused(true));
        let code = host.party().create(&server, "Host", None, false).await.unwrap();
        host.follow_party(host_api);
        assert_eq!(guest.party().join(&server, "ZZZZZZ", "Guest", None).await, Err(Trouble::Gone));
        assert_eq!(Party::preview(&server, &code).await.unwrap().host_name, "Host");
        guest.party().join(&server, &code, "Guest", None).await.unwrap();
        guest.follow_party(guest_api);
        until("the guest hears the song of the host", 4., || plays(&guest, "a") && guest.snapshot().is_playing()).await;
        tokio::time::sleep(Duration::from_millis(1500)).await;
        eprintln!("playing: {} ms apart", apart());
        assert!(host.snapshot().is_playing() && apart() < 200, "{} ms apart", apart());

        guest.add_to_queue(song("b"));
        guest.toggle_pause();
        until("a press of the guest pauses the host", 2., || host.snapshot().paused && guest.snapshot().paused).await;
        host.seek_ms(6000);
        until("a jump while paused", 2., || apart() < 50 && guest.snapshot().position_ms.abs_diff(6000) < 50).await;
        guest.rest();
        host.toggle_pause();
        until("the party goes on without one who rests", 2., || host.snapshot().is_playing() && guest.snapshot().paused).await;
        guest.toggle_pause();
        until("both go on", 2., || host.snapshot().is_playing() && guest.snapshot().is_playing()).await;
        tokio::time::sleep(Duration::from_millis(900)).await;
        eprintln!("after a jump: {} ms apart", apart());
        assert!(apart() < 200, "{} ms apart", apart());
        assert_eq!(host.snapshot().upcoming.len(), 1);

        until("the next song follows on both", 6., || plays(&host, "b") && plays(&guest, "b") && host.snapshot().is_playing() && guest.snapshot().is_playing()).await;
        assert_eq!(host.party().with(|s| s.playback.queue_index), 1, "and only one song further");
        host.party().set_host_only(true);
        until("the guest is told", 2., || guest.party().with(State::locked)).await;
        guest.seek_ms(0);
        assert!(matches!(guest.party().news(), Some(Trouble::Refused(_))));
        guest.toggle_pause();
        until("a listener may rest", 2., || guest.snapshot().paused).await;
        tokio::time::sleep(Duration::from_millis(600)).await;
        assert!(host.snapshot().is_playing() && guest.snapshot().paused);
        guest.toggle_pause();
        until("and comes back to where the party is", 2., || guest.snapshot().is_playing()).await;
        tokio::time::sleep(Duration::from_millis(900)).await;
        eprintln!("back: {} ms apart", apart());
        assert!(apart() < 200, "{} ms apart", apart());

        let id = host.party().with(|s| s.members.iter().find(|m| !m.is_host).unwrap().member_id.clone());
        host.party().kick(&id);
        until("the guest gets their own music back", 3., || plays(&guest, "own") && !guest.party().active()).await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        let s = guest.snapshot();
        assert!(!s.is_playing() && s.auto_advance, "playing {}, paused {}, loading {}, auto {}", s.playing, s.paused, s.audio_loading, s.auto_advance);
        assert_eq!(guest.party().news(), Some(Trouble::Kicked));
        assert_eq!(guest.party().join(&server, &code, "Guest", None).await, Err(Trouble::Kicked));
        host.party().leave().await;
        until("so does the host", 3., || plays(&host, "a") && host.snapshot().is_playing()).await
    }
}
