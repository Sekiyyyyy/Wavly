//! AutoMix: one song goes over into the next as a DJ would do it, on the beat, at one tempo, and
//! with only one bass at a time. Both are mixed here before they reach the output, so they stay
//! together to the sample.
//!
//! The rules (phrases, how long, how far a tempo may bend, the swap of the bass) are those of
//! AutoMix by David Finnegan, https://github.com/heydavidf/automix, AGPL-3.0, as the web version
//! of Wavly has them (`web/docs/automix.md`). How beats are found and songs are mixed is not.

use crate::beats::{Shape, BAR, PHRASE};
use crate::StreamDecoder;

/// Below this a beat is more often wrong than right, and a plain fade is better than a bad mix.
const SURE: f64 = 0.2;
/// A mix is made at least this long before it is heard.
pub const LEAD: f64 = 2.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Style {
    /// Beat on beat. The new song is stretched to the tempo of the old one.
    Beats,
    /// The tempos are too far apart. One is filtered away and the other comes out of the filter.
    Filter,
    /// No beat to go by.
    Fade,
}

/// All in seconds of the songs, except for `secs`, which is time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    pub style: Style,
    pub out_at: f64,
    pub in_at: f64,
    pub secs: f64,
    /// How much faster than usual the new song is played at first.
    pub rate: f64,
    /// How long a bar takes, for the swap of the bass.
    bar: f64,
}

impl Plan {
    /// Plans a mix of at most `bars` bars. `here` is where the old song is now. `None` if there is
    /// too little left of it.
    pub fn of(from: &Shape, to: &Shape, bars: u32, here: f64) -> Option<Self> {
        let lead = here + LEAD;
        let end = from.secs - 0.3;
        let old = from.tail.filter(|g| g.sure >= SURE);
        let new = to.head.filter(|g| g.sure >= SURE);
        let Some(old) = old else {
            let secs = 12f64.min(from.secs / 3.).min(to.secs / 3.).min(end - lead);
            return (secs > 1.).then_some(Self { style: Style::Fade, out_at: end - secs, in_at: 0., secs, rate: 1., bar: 2. });
        };
        let bar = old.beat * BAR;
        // 64 bpm fits 128 as well as 128 does.
        let rate = new.map(|n| {
            let raw = n.beat / old.beat;
            [raw, raw / 2., raw * 2.].into_iter().min_by(|a, b| (a - 1.).abs().total_cmp(&(b - 1.).abs())).unwrap_or(raw)
        }).filter(|r| (0.9..=1.25).contains(r));
        let bars = match (rate, new.map_or(0., |n| n.sure).min(old.sure)) {
            (None, _) => bars.min(8),
            (_, sure) if sure >= 0.6 => bars,
            (_, sure) if sure >= 0.45 => bars.min(8),
            _ => bars.min(4),
        };
        let mut secs = bars as f64 * bar;
        // Songs may be quiet for long at the end. Nobody should miss a whole verse for that.
        let ends = from.ends.max(from.secs - 40.);
        let mut out_at = old.before(ends - secs, PHRASE).min(old.before(end - secs, PHRASE));
        if out_at < lead {
            out_at = old.after(lead, PHRASE);
            if out_at + secs > end {
                out_at = old.after(lead, BAR);
                secs = secs.min(((end - out_at) / bar).floor() * bar);
            }
        }
        if secs < bar {
            return None;
        }
        let first = new.map_or(0., |n| n.after(0., BAR));
        Some(match (new, rate) {
            (Some(new), Some(rate)) => {
                // The new song is at full strength when the old one is gone.
                let in_at = new.after(to.starts, PHRASE) - secs * rate;
                Self { style: Style::Beats, out_at, in_at: in_at.max(first), secs, rate, bar }
            }
            _ => Self { style: Style::Filter, out_at, in_at: first, secs, rate: 1., bar },
        })
    }
}

/// A song as the output wants it: at its rate, and for its speakers.
struct Voice {
    reader: StreamDecoder,
    out_rate: u64,
    channels: usize,
    packet: Result<bool, String>,
    buf: Vec<f32>,
    phase: u64,
}
impl Voice {
    fn seek(&mut self, frame: u64) {
        self.buf.clear();
        self.phase = 0;
        self.packet = self.reader.seek(frame.saturating_mul(self.reader.rate as u64) / self.out_rate)
    }
    /// Appends up to `space` samples, as many as one more packet gives. `false` at the end.
    fn pull(&mut self, out: &mut Vec<f32>, space: usize) -> bool {
        let (src_rate, src_ch) = (self.reader.rate as u64, self.reader.channels);
        // Carry the last source frame and fractional phase across packet boundaries.
        if matches!(self.packet, Ok(true)) && self.phase / self.out_rate + 1 >= (self.buf.len() / src_ch) as u64 {
            self.buf.extend_from_slice(self.reader.samples());
            self.packet = self.reader.advance();
        }
        let ready = matches!(self.packet, Ok(true));
        let frames = self.buf.len() / src_ch;
        let full = out.len() + space;
        while out.len() < full {
            let i = (self.phase / self.out_rate) as usize;
            if i >= frames || (ready && i + 1 == frames) {
                break;
            }
            let frac = (self.phase % self.out_rate) as f32 / self.out_rate as f32;
            for c in 0..self.channels {
                let sc = c % src_ch;
                let a = self.buf[i * src_ch + sc];
                let b = self.buf[(i + 1).min(frames - 1) * src_ch + sc];
                out.push(a + (b - a) * frac);
            }
            self.phase += src_rate;
        }
        let used = (self.phase / self.out_rate).min(frames as u64);
        self.phase -= used * self.out_rate;
        self.buf.drain(..used as usize * src_ch);
        ready || !self.buf.is_empty()
    }
}

/// A voice that can play faster or slower at the same pitch (WSOLA): short pieces laid over each
/// other, each moved a little to where it fits the last one best.
struct Deck {
    voice: Voice,
    /// What was read and may still be needed, and which frame of the song it starts with.
    input: Vec<f32>,
    base: u64,
    /// The piece that ends the last one, and where in `input` the next one should start.
    tail: Vec<f32>,
    next: f64,
    /// Played as it is.
    straight: bool,
    over: bool,
    /// Pieces that were made and not taken yet.
    made: Vec<f32>,
}
impl Deck {
    fn new(reader: StreamDecoder, out_rate: u32, channels: usize) -> Self {
        let voice = Voice { reader, out_rate: out_rate as u64, channels, packet: Ok(true), buf: Vec::new(), phase: 0 };
        Self { voice, input: Vec::new(), base: 0, tail: Vec::new(), next: 0., straight: true, over: false, made: Vec::new() }
    }
    fn seek(&mut self, frame: u64) {
        self.voice.seek(frame);
        for v in [&mut self.input, &mut self.tail, &mut self.made] { v.clear() }
        (self.base, self.next, self.straight, self.over) = (frame, 0., true, false)
    }
    /// The frame of the song that is taken next.
    fn at(&self, rate: f64) -> f64 {
        self.base as f64 + self.next - (self.made.len() / self.voice.channels) as f64 * rate
    }
    /// Appends up to `space` samples as they are. `false` at the end.
    fn pull(&mut self, out: &mut Vec<f32>, space: usize) -> bool {
        let before = out.len();
        let ready = std::mem::take(&mut self.made);
        let rest = if ready.is_empty() { &mut self.input } else { self.made = ready; &mut self.made };
        if !rest.is_empty() {
            out.extend(rest.drain(..space.min(rest.len())));
        } else {
            self.over = !self.voice.pull(out, space);
        }
        self.base += ((out.len() - before) / self.voice.channels) as u64;
        !self.over
    }
    /// Appends `frames` frames at `rate`, with silence after the end of the song.
    fn stretch(&mut self, out: &mut Vec<f32>, frames: usize, rate: f64) {
        let ch = self.voice.channels;
        let want = out.len() + frames * ch;
        if self.straight && rate == 1. {
            while out.len() < want && self.pull(out, want - out.len()) {}
            return out.resize(want, 0.);
        }
        self.straight = false;
        while self.made.len() < frames * ch {
            self.piece(rate)
        }
        out.extend(self.made.drain(..frames * ch))
    }
    fn piece(&mut self, rate: f64) {
        let ch = self.voice.channels;
        // 20 ms, and the search a bit less than half of that to both sides.
        let half = (self.voice.out_rate / 50) as usize;
        let reach = half * 2 / 5;
        let need = (self.next as usize + reach + half * 2 + 5) * ch;
        while !self.over && self.input.len() < need {
            self.over = !self.voice.pull(&mut self.input, half * 8 * ch)
        }
        if self.input.len() < need {
            self.input.resize(need, 0.)
        }
        let goal = self.next.round() as usize;
        let input = &self.input;
        let from = if self.tail.is_empty() { goal } else {
            let like = |at: usize, step: usize| {
                let (mut same, mut power) = (0f32, 1e-6f32);
                for i in (0..half * ch).step_by(step * ch) {
                    let x = input[at * ch + i];
                    same += x * self.tail[i];
                    power += x * x
                }
                same / power.sqrt()
            };
            let best = |r: std::ops::RangeInclusive<usize>, by: usize, step: usize| r.step_by(by).max_by(|a, b| like(*a, step).total_cmp(&like(*b, step))).unwrap_or(goal);
            let near = best(goal.saturating_sub(reach)..=goal + reach, 4, 4);
            best(near.saturating_sub(3)..=near + 3, 1, 2)
        };
        for f in 0..half {
            let up = 0.5 - 0.5 * (std::f32::consts::PI * f as f32 / half as f32).cos();
            for c in 0..ch {
                let i = f * ch + c;
                let old = self.tail.get(i).copied().unwrap_or(input[from * ch + i]);
                self.made.push(old + (input[from * ch + i] - old) * up)
            }
        }
        self.tail.clear();
        self.tail.extend_from_slice(&input[(from + half) * ch..(from + half * 2) * ch]);
        self.next += half as f64 * rate;
        // From here on nothing before the end of this piece or the next search is needed.
        let done = (from + half).min((self.next as usize).saturating_sub(reach));
        if done > half * 16 {
            self.input.drain(..done * ch);
            self.base += done as u64;
            self.next -= done as f64
        }
    }
    /// Goes back to playing the song as it is, from where the last piece ends.
    fn straighten(&mut self) {
        let ch = self.voice.channels;
        if self.straight || self.tail.is_empty() {
            self.straight = true;
            return;
        }
        // The tail is a copy of the input, so the end of the last piece is found by where it is.
        let half = self.tail.len() / ch;
        let near = (self.next as usize).saturating_sub(half)..=(self.next as usize + half).min(self.input.len() / ch - half);
        let at = near.min_by_key(|at| (self.input[at * ch..(at + half) * ch].iter().zip(&self.tail).map(|(a, b)| (a - b).abs()).sum::<f32>() * 1e4) as u64).unwrap_or(0);
        let mut rest = self.input.split_off(at * ch);
        self.base += at as u64;
        let made = std::mem::take(&mut self.made);
        self.base = self.base.saturating_sub((made.len() / ch) as u64);
        self.input = made;
        self.input.append(&mut rest);
        self.tail.clear();
        (self.next, self.straight) = (0., true)
    }
}

/// The filters of one speaker.
#[derive(Clone, Copy, Default)]
struct Strip([f32; 4]);
/// How a song sounds at one moment of the mix.
#[derive(Clone, Copy)]
struct Tone {
    low: f32,
    high: f32,
    /// Cuts away what is below (`true`) or above, by this much per sample.
    sweep: Option<(bool, f32)>,
}
impl Strip {
    fn run(&mut self, x: f32, t: Tone, k: [f32; 2]) -> f32 {
        let s = &mut self.0;
        s[0] += k[0] * (x - s[0]);
        let mut y = x - (1. - t.low) * s[0];
        s[1] += k[1] * (y - s[1]);
        y -= (1. - t.high) * (y - s[1]);
        if let Some((up, k)) = t.sweep {
            for s in &mut s[2..] {
                *s += k * (y - *s);
                y = if up { y - *s } else { *s }
            }
        }
        y
    }
}

/// From this frame of the output on, the song is at `at` and moves on by `rate` a frame.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Mark {
    pub after: u64,
    /// How many songs were gone over to by then.
    pub song: u32,
    pub at: f64,
    pub rate: f64,
    pub duration_ms: u64,
}

struct Mix {
    deck: Deck,
    plan: Plan,
    duration_ms: u64,
    /// The frame of the old song it starts at, how many it takes, and how many are done.
    from: u64,
    len: u64,
    done: u64,
    strips: Vec<[Strip; 2]>,
}

/// Makes the sound of a player: a song, and the way over to the next one.
pub(crate) struct Maker {
    deck: Deck,
    rate: u32,
    channels: usize,
    mix: Option<Mix>,
    /// The tempo a song came in at, and how many frames ago. It finds back to its own.
    glide: Option<(f64, u64)>,
    song: u32,
    duration_ms: u64,
    /// Frames made since the last jump.
    made: u64,
    pub marks: Vec<Mark>,
}
const GLIDE_SECS: f64 = 24.;

impl Maker {
    pub fn new(reader: StreamDecoder, rate: u32, channels: usize) -> Self {
        Self { deck: Deck::new(reader, rate, channels), rate, channels, mix: None, glide: None, song: 0, duration_ms: 0, made: 0, marks: Vec::new() }
    }
    /// Lets another song follow. It is let go of again if somebody jumps to another place.
    pub fn follow(&mut self, reader: StreamDecoder, plan: Plan, duration_ms: u64) {
        let mut deck = Deck::new(reader, self.rate, self.channels);
        let frames = |secs: f64| (secs.max(0.) * self.rate as f64) as u64;
        deck.seek(frames(plan.in_at));
        self.mix = Some(Mix { deck, plan, duration_ms, from: frames(plan.out_at), len: frames(plan.secs).max(1), done: 0, strips: vec![Default::default(); self.channels] })
    }
    /// Jumps in the song that is heard, `heard` being how many were gone over to by now.
    pub fn seek(&mut self, frame: u64, heard: u32) {
        if let Some(m) = self.mix.take().filter(|_| heard > self.song) {
            self.deck = m.deck;
            self.song = heard
        }
        self.glide = None;
        self.made = 0;
        self.marks.clear();
        self.deck.seek(frame)
    }
    pub fn error(&self) -> Option<&String> {
        self.deck.voice.packet.as_ref().err()
    }
    /// Appends up to `space` samples. `false` when there is nothing left to play.
    pub fn make(&mut self, out: &mut Vec<f32>, space: usize) -> bool {
        let before = out.len();
        let ch = self.channels;
        let mut more = true;
        // At most a tenth of a second at once, so a jump is never waited for.
        let space = space.min(self.rate as usize / 10 * ch);
        if let Some((rate, since)) = self.glide {
            // Steps of a quarter of a second are too small to be heard.
            let left = 1. - since as f64 / (self.rate as f64 * GLIDE_SECS);
            let rate = if left <= 0. { 1. } else { 1. + (rate - 1.) * left };
            let frames = (space / ch).min(self.rate as usize / 4);
            self.mark(rate, 0);
            if left <= 0. {
                self.deck.straighten();
                self.glide = None;
                self.mark(1., 0)
            } else {
                self.deck.stretch(out, frames, rate);
                more = !self.deck.over || self.deck.made.iter().any(|x| *x != 0.);
                self.glide = Some((self.glide.map_or(1., |g| g.0), since + frames as u64))
            }
        } else if let Some(m) = self.mix.as_mut() {
            let here = self.deck.base;
            if m.done == 0 && here < m.from {
                if !self.deck.pull(out, space.min((m.from - here) as usize * ch)) {
                    // The song was over sooner than it said.
                    m.from = here
                }
            } else {
                self.blend(out, space / ch)
            }
        } else {
            more = self.deck.pull(out, space)
        }
        self.made += ((out.len() - before) / ch) as u64;
        more
    }
    /// Tells where the song is from the next frame on. `ahead` frames are out, but not counted.
    fn mark(&mut self, rate: f64, ahead: u64) {
        let deck = self.mix.as_ref().map_or(&self.deck, |m| &m.deck);
        let at = if deck.straight { deck.base as f64 } else { deck.at(rate) };
        self.marks.push(Mark { after: self.made + ahead, song: self.song, at, rate, duration_ms: self.duration_ms })
    }
    fn blend(&mut self, out: &mut Vec<f32>, space: usize) {
        let Some(m) = self.mix.as_mut() else { return };
        let half = m.len / 2;
        let left = if m.done < half { half - m.done } else { m.len - m.done };
        let frames = (space as u64).min(left) as usize;
        let (mut old, mut new) = (Vec::new(), Vec::new());
        self.deck.stretch(&mut old, frames, 1.);
        m.deck.stretch(&mut new, frames, m.plan.rate);
        let rate = self.rate as f32;
        let k = |hz: f64| 1. - (-std::f64::consts::TAU * hz / rate as f64).exp() as f32;
        let shelves = [k(250.), k(4000.)];
        // How deep the bass of one of them goes, while the other has it.
        let deep = if m.plan.secs > m.plan.bar * 7.5 || m.plan.style == Style::Filter { -12f32 } else { -6. };
        let gain = |db: f32| 10f32.powf(db / 20.);
        let bar = (m.plan.bar / m.plan.secs).min(1.);
        for (n, (a, b)) in old.chunks(32 * self.channels).zip(new.chunks(32 * self.channels)).enumerate() {
            let x = (m.done + n as u64 * 32) as f64 / m.len as f64;
            let swap = ((x - 0.5) / bar + 0.5).clamp(0., 1.) as f32;
            let sweep = |from: f64, to: f64| k(from * (to / from).powf(x));
            let x = x as f32;
            let [ta, tb] = match m.plan.style {
                Style::Fade => [Tone { low: 1., high: 1., sweep: None }; 2],
                Style::Beats => [
                    Tone { low: gain(deep * swap), high: gain(-8. * x), sweep: None },
                    Tone { low: gain(deep * (1. - swap)), high: gain(-8. * (1. - x)), sweep: None },
                ],
                Style::Filter => [
                    Tone { low: gain(deep * swap), high: 1., sweep: Some((true, sweep(20., 1800.))) },
                    Tone { low: gain(deep * (1. - swap)), high: 1., sweep: Some((false, sweep(350., 60_000.))) },
                ],
            };
            for (i, (a, b)) in a.chunks_exact(self.channels).zip(b.chunks_exact(self.channels)).enumerate() {
                let turn = ((m.done + n as u64 * 32 + i as u64) as f32 / m.len as f32) * std::f32::consts::FRAC_PI_2;
                let (up, down) = turn.sin_cos();
                for ((x, y), s) in a.iter().zip(b).zip(&mut m.strips) {
                    out.push(s[0].run(*x, ta, shelves) * down + s[1].run(*y, tb, shelves) * up)
                }
            }
        }
        m.done += frames as u64;
        let (done, len, plan, duration_ms) = (m.done, m.len, m.plan, m.duration_ms);
        if done == half {
            // From the middle on this is the new song.
            self.song += 1;
            self.duration_ms = duration_ms;
            self.mark(plan.rate, frames as u64)
        }
        if done >= len {
            self.deck = self.mix.take().unwrap().deck;
            self.glide = (plan.rate != 1.).then_some((plan.rate, 0));
            if self.glide.is_none() { self.deck.straighten() }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::beats::{shape, tests::band};

    const RATE: u32 = 44_100;
    fn wav(samples: &[f32]) -> Vec<u8> {
        let data: Vec<u8> = samples.iter().flat_map(|x| ((x * 32_767.) as i16).to_le_bytes()).collect();
        let mut wav = b"RIFF".to_vec();
        wav.extend((data.len() as u32 + 36).to_le_bytes());
        wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        wav.extend([RATE, RATE * 2].map(u32::to_le_bytes).concat());
        wav.extend(b"\x02\0\x10\0data");
        wav.extend((data.len() as u32).to_le_bytes());
        wav.extend(data);
        wav
    }
    fn open(wav: &[u8]) -> StreamDecoder {
        StreamDecoder::open(Box::new(std::io::Cursor::new(wav.to_vec())), "wav").unwrap()
    }

    #[test]
    fn plans_on_the_phrases() {
        let g = |bpm: f64, phrase: f64, sure: f64| Some(crate::beats::Grid { beat: 60. / bpm, phrase, sure });
        let song = |head, tail| Shape { head, tail, secs: 200., starts: 16., ends: 190. };
        let (a, b) = (song(None, g(120., 1., 0.9)), song(g(125., 0.5, 0.9), None));
        let p = Plan::of(&a, &b, 16, 30.).unwrap();
        assert_eq!((p.style, p.secs), (Style::Beats, 32.));
        assert!((p.rate - 0.96).abs() < 1e-9 && ((p.out_at - 1.) / 16.).fract() < 1e-9 && p.out_at + p.secs <= 190.);
        assert_eq!(p.in_at, 0.5, "the new song has not that much of a beginning");
        // The listener jumped to near the end.
        let late = Plan::of(&a, &b, 16, 180.).unwrap();
        assert!(late.out_at >= 182. && late.out_at + late.secs <= 199.7 && (late.secs / 2.).fract() == 0., "{late:?}");
        assert_eq!(Plan::of(&a, &b, 16, 197.), None);
        // Unsure, too far apart, half the tempo, and no beat at all.
        assert_eq!(Plan::of(&a, &song(g(125., 0.5, 0.3), None), 16, 30.).unwrap().secs, 8.);
        assert_eq!(Plan::of(&a, &song(g(90., 0.5, 0.9), None), 16, 30.).unwrap().style, Style::Filter);
        assert!((Plan::of(&a, &song(g(61., 0.5, 0.9), None), 16, 30.).unwrap().rate - 120. / 122.).abs() < 1e-9);
        assert_eq!(Plan::of(&song(None, None), &b, 16, 30.).unwrap().style, Style::Fade)
    }

    #[test]
    fn a_stretched_tone_keeps_its_pitch() {
        let tone: Vec<f32> = (0..RATE * 6).map(|n| (n as f32 * std::f32::consts::TAU * 220. / RATE as f32).sin() * 0.8).collect();
        let mut deck = Deck::new(open(&wav(&tone)), RATE, 1);
        let mut out = Vec::new();
        deck.stretch(&mut out, RATE as usize * 3, 1.2);
        assert!((deck.at(1.2) - RATE as f64 * 3.6).abs() < 2., "{}", deck.at(1.2));
        deck.straighten();
        let at = deck.base;
        deck.pull(&mut out, 5000);
        assert!((at as f64 - RATE as f64 * 3.6).abs() < 500., "{at}");
        let jump = out.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0., f32::max);
        assert!(jump < 0.04, "a jump of {jump}, and the tone itself makes steps of 0.025");
        let waves = out.windows(2).filter(|w| w[0] < 0. && w[1] >= 0.).count() as f32 / (out.len() as f32 / RATE as f32);
        assert!((waves - 220.).abs() < 2., "{waves} Hz")
    }

    /// The kicks of both songs fall together, and the new one is told of in the middle.
    #[test]
    fn two_songs_on_one_beat() {
        let (a, b) = (wav(&band(120., 48, RATE as f64, 0.2)), wav(&band(126., 48, RATE as f64, 0.35)));
        let (from, to) = (shape(open(&a)).unwrap(), shape(open(&b)).unwrap());
        let plan = Plan::of(&from, &to, 8, 40.).unwrap();
        assert_eq!(plan.style, Style::Beats, "{from:?} {to:?}");
        // How far a time of a song made by `band` is from a beat.
        let off = |t: f64, bpm: f64, lead: f64| ((t - lead) * bpm / 60. + 0.5).rem_euclid(1.) - 0.5;
        assert!(off(plan.out_at, 120., 0.2).abs() < 0.03 && off(plan.in_at, 126., 0.35).abs() < 0.03, "{plan:?}");

        let mut maker = Maker::new(open(&a), RATE, 2);
        maker.seek(40 * RATE as u64, 0);
        maker.follow(open(&b), plan, 96_000);
        let mut out = Vec::new();
        while out.len() < 2 * RATE as usize * 70 && maker.make(&mut out, 9000) {}
        let frame = |t: f64| ((t - 40.) * RATE as f64) as usize;
        assert!(out.iter().all(|x| x.is_finite() && x.abs() < 1.5));
        let mark = maker.marks[0];
        assert_eq!((mark.song, mark.duration_ms), (1, 96_000));
        assert!((mark.after as i64 - frame(plan.out_at + plan.secs / 2.) as i64).abs() < 5);
        assert!((mark.at / RATE as f64 - (plan.in_at + plan.secs / 2. * plan.rate)).abs() < 0.001);
        // While it mixes the beats of the new song are those of the old one.
        for k in 0..32 {
            let t = k as f64 * 0.5;
            assert!((off(plan.in_at + t * plan.rate, 126., 0.35) - off(plan.out_at + t, 120., 0.2)).abs() < 0.04)
        }
        // Afterwards it has found back to its own tempo.
        let last = maker.marks.last().unwrap();
        assert_eq!(last.rate, 1.);
        assert!(maker.glide.is_none() && maker.deck.straight && maker.mix.is_none());
        let played = last.at / RATE as f64 - plan.in_at;
        let took = last.after as f64 / RATE as f64 - (plan.out_at - 40.);
        assert!((played - (plan.secs * plan.rate + GLIDE_SECS * (1. + plan.rate) / 2.)).abs() < 0.3 && (took - plan.secs - GLIDE_SECS).abs() < 0.3, "{played} in {took}")
    }

    #[test]
    fn a_jump_lets_go_of_the_next_song() {
        let song = wav(&band(120., 24, RATE as f64, 0.));
        let plan = Plan { style: Style::Fade, out_at: 2., in_at: 0., secs: 4., rate: 1., bar: 2. };
        let made = |heard: u32| {
            let mut m = Maker::new(open(&song), RATE, 2);
            m.follow(open(&song), plan, 48_000);
            let mut out = Vec::new();
            while out.len() < 2 * 5 * RATE as usize { m.make(&mut out, 9000); }
            m.seek(RATE as u64, heard);
            (m.song, m.mix.is_none(), m.deck.base)
        };
        assert_eq!(made(0), (1, true, RATE as u64));
        assert_eq!(made(1), (1, true, RATE as u64))
    }
}
