//! When AutoMix goes over into the next song. How it does that is in `wavly-audio/src/mix.rs`.

use super::*;
use wavly_audio::beats::{self, Shape};
use wavly_audio::mix::{Plan, LEAD};

/// The next song is handed to the output, and plays from the middle of the mix on.
pub(super) struct Mixing {
    song: Track,
    format: (u32, u32),
    /// The queue without it, for when it is called off.
    before: QueueModel,
    /// Songs the output had gone over to when it got this one.
    done: u32,
}
/// What is known of songs. `None` while it is found out, and if it could not be.
pub(super) type Shapes = Arc<Mutex<std::collections::HashMap<String, Option<Shape>>>>;

impl Mixing {
    pub(super) fn into_before(self) -> QueueModel {
        self.before
    }
}

impl Engine {
    fn decoder(&self, track: &Track) -> Option<(u32, StreamDecoder)> {
        if wavly_core::local_files::is_local_uri(&track.uri) {
            return Some((100, StreamDecoder::file(&wavly_core::local_files::path_for_uri(&track.uri)?).ok()?));
        }
        let (format, file) = self.cache.open(&track.uri)?;
        Some((format, StreamDecoder::cached(file).ok()?))
    }
    /// Gets to know a song as soon as all of it is here.
    fn shape(&self, track: &Track) -> Option<Shape> {
        let known = |s: &Shapes| s.lock().unwrap_or_else(|e| e.into_inner()).get(&track.uri).copied();
        if let Some(shape) = known(&self.shapes) {
            return shape;
        }
        let song = self.decoder(track)?.1;
        let (shapes, uri) = (self.shapes.clone(), track.uri.clone());
        let keep = move |s| { shapes.lock().unwrap_or_else(|e| e.into_inner()).insert(uri, s); };
        keep.clone()(None);
        self.rt.spawn_blocking(move || keep(beats::shape(song).ok()));
        None
    }
    /// Whether one song may go over into another now.
    fn may_mix(&self) -> bool {
        self.automix.is_some() && self.queue.auto_advance && self.queue.repeat != RepeatMode::Track && self.state.ab_repeat == AbRepeat::Off
    }
    /// Looks after the mix while a song plays. Returns whether it is another song now.
    pub(super) fn mix(&mut self, pos: u64, duration_ms: u64) -> bool {
        let Some(player) = &self.player else { return false };
        if let Some(m) = &self.mixing {
            if player.songs_done() == m.done {
                return false;
            }
            let Some(m) = self.mixing.take() else { return false };
            let (paused, here, total) = (self.state.paused, player.position_ms(), player.total_ms());
            let song = self.begin_track(m.song);
            self.state.audio_loading = false;
            (self.state.playing, self.state.paused) = (!paused, paused);
            (self.state.position_ms, self.state.duration_ms, self.state.mix) = (here, total, None);
            self.state.ab_repeat_available = self.state.ab_output_available(total);
            self.state.format_label = Self::audio_format_label(m.format.0, m.format.1);
            self.state.finished_serial = self.state.finished_serial.wrapping_add(1);
            self.sync_queue_state();
            self.publish();
            let _ = self.api.library.played(&song);
            return true;
        }
        let plan = self.plan(pos, duration_ms);
        let range = plan.as_ref().map(|(p, _)| ((p.out_at * 1000.) as u64, ((p.out_at + p.secs) * 1000.) as u64));
        if self.state.mix != range {
            self.state.mix = range;
            self.publish()
        }
        let Some((plan, next)) = plan.filter(|p| p.0.out_at - pos as f64 / 1000. < LEAD + 1.) else { return false };
        let Some((format, song)) = self.decoder(&next) else { return false };
        let before = self.queue.clone();
        if self.queue.next_track(true).is_none_or(|t| t.uri != next.uri) {
            self.queue = before;
            return false;
        }
        if let Some(player) = &self.player {
            let format = (format, song.sample_rate());
            let total = if next.duration_ms > 0 { next.duration_ms } else { (self.shape(&next).map_or(0., |s| s.secs) * 1000.) as u64 };
            self.mixing = Some(Mixing { song: next, format, before, done: player.songs_done() });
            player.go_over(song, plan, total)
        }
        false
    }
    fn plan(&self, pos: u64, duration_ms: u64) -> Option<(Plan, Track)> {
        // Whoever skips through songs is not looking for a mix, and an intro is too short for one.
        if !self.may_mix() || pos < 5000 || duration_ms < 45_000 {
            return None;
        }
        let next = self.queue.upcoming(1).into_iter().next()?.track;
        let (from, to) = (self.shape(self.state.now_playing.as_ref()?), self.shape(&next));
        Some((Plan::of(&from?, &to?, self.automix?, pos as f64 / 1000.)?, next))
    }
    /// The song a press of Next means while it is already coming in.
    pub(super) fn mixed_in(&mut self) -> Option<Track> {
        self.mixing.take().map(|m| m.song)
    }
    /// Takes the next song back, so that the queue is as the listener sees it.
    pub(super) fn unmix(&mut self) -> Option<Mixing> {
        let m = self.mixing.take()?;
        self.queue = m.before.clone();
        Some(m)
    }
    /// Goes on with a mix after the queue was changed, if the same song still comes next.
    pub(super) fn remix(&mut self, m: Option<Mixing>) {
        let Some(mut m) = m else { return };
        if self.may_mix() && self.queue.upcoming(1).first().is_some_and(|n| n.track.uri == m.song.uri) {
            m.before = self.queue.clone();
            self.queue.next_track(true);
            self.mixing = Some(m)
        } else if let Some(player) = &self.player {
            // A jump to where it is lets go of the other song.
            let _ = player.seek_ms(player.position_ms());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wavly_core::library::Library;

    /// 60 seconds at 120 beats a minute, as a file.
    fn song(freq: f32) -> Vec<u8> {
        const RATE: usize = 11_025;
        let data: Vec<u8> = (0..RATE * 60).flat_map(|n| {
            let t = n as f32 / RATE as f32;
            let on = (t * 2.).fract() / 2.;
            let kick = (on * 55. * std::f32::consts::TAU).sin() * (-on * 14.).exp() * 0.6;
            let bar = [1., 1.2, 1.5, 1.33][(t / 2.) as usize % 4];
            ((kick + (t * freq * bar * std::f32::consts::TAU).sin() * 0.1) * 32_000.) as i16
        }.to_le_bytes()).collect();
        let mut out = b"RIFF".to_vec();
        out.extend((36 + data.len() as u32).to_le_bytes());
        out.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        out.extend([RATE as u32, RATE as u32 * 2].map(u32::to_le_bytes).concat());
        out.extend(b"\x02\0\x10\0data");
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
        out
    }

    /// In real time, without sound: needs WAVLY_FIXTURE to be set, or it would be heard.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "takes half a minute"]
    async fn goes_over_into_the_next_song() {
        assert!(std::env::var_os("WAVLY_FIXTURE").is_some());
        let dir = tempfile::tempdir().unwrap();
        let cache = AudioCache::new(dir.path().join("audio"), 1 << 30);
        let track = |id: &str| Track { uri: format!("wavly:track:{id}"), title: id.into(), duration_ms: 60_000, playable: true, ..Default::default() };
        for (id, freq) in [("a", 440.), ("b", 330.), ("c", 392.)] {
            cache.put(&track(id).uri, 140, &song(freq)).unwrap()
        }
        let api = ApiClient::with_library(Arc::new(Library::open(&dir.path().join("library.json"), None)));
        let p = Player::spawn_with(api, cache);
        p.set_auto_advance(true);
        p.send(PlayerCommand::SetAutomix(Some(4)));
        p.play_context("list".into(), "wavly:playlist:x".into(), ["a", "b", "c"].map(track).to_vec(), 0);
        let until = |what: &'static str, secs: f32, done: Box<dyn Fn(&PlayerState) -> bool + Send>| {
            let p = p.clone();
            async move {
                let since = Instant::now();
                while !done(&p.snapshot()) {
                    let s = p.snapshot();
                    assert!(since.elapsed().as_secs_f32() < secs, "{what}: {:?} at {} ms, mix {:?}, next {:?}", s.now_playing.as_ref().map(|t| &t.title), s.position_ms, s.mix, s.upcoming.iter().map(|u| &u.track.title).collect::<Vec<_>>());
                    tokio::time::sleep(Duration::from_millis(20)).await
                }
            }
        };
        let plays = |id: &'static str| Box::new(move |s: &PlayerState| s.is_playing() && s.now_playing.as_ref().is_some_and(|t| t.title == id));
        until("a starts", 3., plays("a")).await;
        p.seek_ms(20_000);
        until("a mix is planned", 6., Box::new(|s| s.mix.is_some())).await;
        let (from, to) = p.snapshot().mix.unwrap();
        assert_eq!(to - from, 8000, "four bars");
        // The next song is another one before it is time, and then while it is already prepared.
        p.seek_ms(from - 2500);
        tokio::time::sleep(Duration::from_millis(900)).await;
        assert_eq!(p.snapshot().upcoming.first().unwrap().track.title, "b", "the queue looks as it did");
        p.play_next(track("c"));
        until("the queue has the other song first", 2., Box::new(|s| s.upcoming.first().is_some_and(|u| u.track.title == "c") && s.upcoming.len() == 3)).await;
        until("c comes in", 9., plays("c")).await;
        let s = p.snapshot();
        assert!((3500..16_000).contains(&s.position_ms), "half of the mix is over by then, and it started before a phrase: {}", s.position_ms);
        assert_eq!((s.upcoming.len(), s.duration_ms, s.finished_serial), (2, 60_000, 1));
        // The new song can be moved around in as any other.
        p.seek_ms(40_000);
        until("a jump", 1., Box::new(|s| s.position_ms > 40_100)).await;
        until("the next mix is planned", 6., Box::new(|s| s.mix.is_some())).await;
        p.seek_ms(p.snapshot().mix.unwrap().0 - 2300);
        tokio::time::sleep(Duration::from_millis(700)).await;
        p.next();
        until("a press goes to the song that is coming, not past it", 2., plays("b")).await;
        assert_eq!(p.snapshot().upcoming.len(), 1)
    }
}
