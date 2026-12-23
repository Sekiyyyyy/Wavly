//! How sung words move: the timing Wavly's lyrics have had since the web version, whose view is
//! `am-lyrics`. Everything here is a function of the time, so seeking needs no special care.
use super::*;
use rust_glass::paint::Sung;

/// Words rise by this many points and stay up until their line is over.
const RISE: f32 = 3.;
/// The light reaches into the next word this long before it is sung.
const AHEAD: f32 = 120.;
/// Silence that is worth three dots.
pub const GAP: u64 = 7000;

/// Where a mass on a spring is `t` seconds after it was let go one unit away from its rest.
fn spring(t: f32, frequency: f32, damping: f32) -> f32 {
    let omega = (frequency * frequency - damping * damping).sqrt();
    (-damping * t).exp() * ((omega * t).cos() + damping / omega * (omega * t).sin())
}
/// The way from 0 to 1 without going past it.
fn approach(t: f32, response: f32) -> f32 {
    if t <= 0. { return 0. }
    let phase = std::f32::consts::TAU * t / response.max(0.001);
    1. - (1. + phase) * (-phase).exp()
}

/// A line of lyrics that slides to its new place. Lines further down follow a little later.
#[derive(Clone, Copy, Default)]
pub struct Slide {
    position: f32,
    velocity: f32,
    at: f64,
    delay: f32,
}
impl Slide {
    const FREQUENCY: f32 = 10.;
    const DAMPING: f32 = 9.;
    const TIME: f32 = 1.2;

    fn pose(&self, now: f64) -> (f32, f32) {
        let t = (now - self.at) as f32 - self.delay;
        if t <= 0. { return (self.position, self.velocity) }
        if t >= Self::TIME { return (0., 0.) }
        let (f, d) = (Self::FREQUENCY, Self::DAMPING);
        let omega = (f * f - d * d).sqrt();
        let (sin, cos) = (omega * t).sin_cos();
        let decay = (-d * t).exp();
        let (p, v) = (self.position, self.velocity);
        (decay * (p * cos + (v + d * p) / omega * sin), decay * (v * cos - (d * v + f * f * p) / omega * sin))
    }
    /// How far the line still is from its place.
    pub fn away(&self, now: f64) -> f32 {
        self.pose(now).0
    }
    pub fn moving(&self, now: f64) -> bool {
        self.position.abs() + self.velocity.abs() > 0.1 && ((now - self.at) as f32) < self.delay + Self::TIME
    }
    /// Its place moved by `by` points; `steps` is how many lines it is behind the one that leads.
    pub fn push(&mut self, now: f64, by: f32, steps: usize) {
        let (position, velocity) = self.pose(now);
        let delay = if self.moving(now) { (self.delay - (now - self.at) as f32).max(0.) } else { steps.min(4) as f32 * 0.05 };
        *self = Self { position: position + by, velocity, at: now, delay }
    }
}

struct Part {
    /// First byte.
    at: usize,
    from: u64,
    until: u64,
}
/// A word, as the syllables it is sung in.
struct Word {
    start: usize,
    stop: usize,
    from: u64,
    until: u64,
    parts: Vec<Part>,
    letters: usize,
    /// Short and held for a second or more: its letters swell one after the other.
    held: bool,
}
fn far_east(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}')
}
fn joined(c: char) -> bool {
    matches!(c, '\u{590}'..='\u{8ff}')
}

fn words(line: &lyrics::LyricLine, end: u64) -> Vec<Word> {
    let mut out: Vec<Word> = Vec::new();
    let mut at = 0;
    for word in line.words.split_inclusive(char::is_whitespace) {
        let (start, text) = (at, word.trim_end());
        at += word.len();
        let first = line.syllables.partition_point(|s| s.start < start);
        let parts: Vec<Part> = line.syllables[first..]
            .iter()
            .enumerate()
            .take_while(|(_, s)| s.start < start + word.len())
            .map(|(n, s)| {
                let next = line.syllables.get(first + n + 1).map_or(end, |s| s.start_ms);
                Part { at: s.start, from: s.start_ms, until: s.end_ms.unwrap_or(next).max(s.start_ms + 1) }
            })
            .collect();
        let (Some(from), Some(until)) = (parts.first().map(|p| p.from), parts.last().map(|p| p.until)) else {
            // A syllable that spans words: they are one to the eye.
            if let Some(last) = out.last_mut() { last.stop = start + text.len() }
            continue;
        };
        let letters = text.chars().count();
        let held = until - from >= 1000 && letters <= 7 && !text.chars().any(|c| far_east(c) || joined(c));
        out.push(Word { start, stop: start + text.len(), from, until, parts, letters, held });
    }
    // Some sources let words overlap. The light is through with one when the next begins.
    for n in 1..out.len() {
        let next = out[n].from;
        let word = &mut out[n - 1];
        if next > word.from { word.until = word.until.min(next) }
    }
    out
}

/// How each letter of `line` looks at `now`. `size` is the size of the text and `x` tells where a
/// byte is in it; `lit` is how much the line is the one that is sung.
pub fn letters(line: &lyrics::LyricLine, end: u64, now: u64, size: f32, lit: f32, x: impl Fn(usize) -> f32) -> impl Fn(usize) -> Sung {
    let words = words(line, end);
    let text = line.words.clone();
    let looks: Vec<(f32, f32)> = words
        .iter()
        .map(|w| {
            let extra = ((w.letters as f32 - 6.) / 10.).clamp(0., 1.) * 0.45;
            let feather = size * if text[w.start..w.stop].chars().any(far_east) { 0.3 } else { 0.75 + extra };
            let left = x(w.start);
            if now >= w.until { return (f32::INFINITY, feather) }
            if now < w.from {
                let ahead = 1. - ((w.from - now) as f32 / AHEAD).min(1.);
                return (left - feather * (1. - ahead), feather);
            }
            let mut edge = left;
            for (n, p) in w.parts.iter().enumerate() {
                let to = x(w.parts.get(n + 1).map_or(w.stop, |p| p.at));
                let until = p.until.min(w.until).max(p.from + 1);
                if now >= until {
                    edge = to
                } else if now > p.from {
                    edge += (to - edge) * (now - p.from) as f32 / (until - p.from) as f32
                }
            }
            (edge, feather)
        })
        .collect();
    move |byte| {
        let n = words.partition_point(|w| w.start <= byte).saturating_sub(1);
        let (Some(w), Some(&(edge, feather))) = (words.get(n), looks.get(n)) else { return Sung::REST };
        let mut s = Sung { edge, feather, ..Sung::REST };
        if now < w.from { return s }
        let t = (now - w.from) as f32 / 1000.;
        if !w.held {
            s.shift.y = -RISE * lit * if t >= 2. { 1. } else { 1. - spring(t, 14f32.sqrt(), 3.5) };
            return s;
        }
        let (long, count) = ((w.until - w.from) as f32 / 1000., w.letters.max(1) as f32);
        let index = text[w.start..byte.clamp(w.start, w.stop)].chars().count() as f32;
        let t = t - (index + 1.) * (long / count * 0.35).min(0.35);
        let (hold, response) = (2. * long / count, long.min(3.));
        let force = (long - 1.).clamp(0., 1.);
        let swell = force * approach(t, response) * (1. - approach(t - hold, response));
        s.shift = vec2((index - (count - 1.) / 2.) * 0.05 * size * swell, -(RISE * approach(t, response) + 2.5 * swell)) * lit;
        s.grow = 1. + 0.1 * swell * lit;
        // Lights up quickly and dies away slowly.
        let phase = t / (hold + 2. * response);
        let light = [(0., 0.), (0.15, 0.8), (0.3, 1.), (0.6, 0.3), (1., 0.)];
        let glow = light.windows(2).find(|p| (p[0].0..p[1].0).contains(&phase)).map_or(0., |p| p[0].1 + (p[1].1 - p[0].1) * (phase - p[0].0) / (p[1].0 - p[0].0));
        s.glow = 0.45 * ((long - 1.) / 0.5).clamp(0., 1.) * glow * lit;
        s
    }
}

/// When a line is over: when it says so, or when the next one begins.
pub fn line_end(l: &lyrics::Lyrics, n: usize, duration: u64) -> u64 {
    let next = l.lines.get(n + 1).map_or(duration, |p| p.start_ms);
    let start = l.lines[n].start_ms;
    l.lines[n].end_ms.filter(|end| *end > start).map_or(next, |end| if next > start { end.min(next) } else { end }).max(start + 1)
}
/// The silence before line `n`, if it is a long one.
pub fn gap_before(l: &lyrics::Lyrics, n: usize, duration: u64) -> Option<(u64, u64)> {
    let from = if n == 0 { 0 } else { line_end(l, n - 1, duration) };
    let until = l.lines[n].start_ms;
    (until >= from + GAP).then_some((from, until))
}
/// The line to move to. It is chosen a moment early, so that it is there when its first word comes.
pub fn leading(l: &lyrics::Lyrics, now: u64, duration: u64) -> Option<usize> {
    let current = playback::active_line(l, now);
    let ahead = current.filter(|n| n + 1 < l.lines.len()).map_or(350, |n| l.lines[n + 1].start_ms.saturating_sub(line_end(l, n, duration)).clamp(350, 500));
    playback::active_line(l, now + ahead)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn line(words: &str, syllables: &[(usize, u64, u64)]) -> lyrics::LyricLine {
        let syllables = syllables.iter().map(|s| lyrics::Syllable { start: s.0, start_ms: s.1, end_ms: Some(s.2) }).collect();
        lyrics::LyricLine { start_ms: 1000, end_ms: Some(9000), words: words.into(), syllables, ..Default::default() }
    }
    /// Every byte is ten points wide.
    fn at(l: &lyrics::LyricLine, now: u64, byte: usize) -> Sung {
        letters(l, 9000, now, 30., 1., |b| b as f32 * 10.)(byte)
    }

    #[test]
    fn light_runs_from_left_to_right_word_by_word() {
        let l = line("Tes éa mi", &[(0, 1000, 1400), (4, 1500, 1700), (6, 1700, 1900), (8, 2000, 2400)]);
        assert_eq!(at(&l, 1200, 0).edge, 15., "half of the first word");
        assert!(at(&l, 1200, 5).edge < 40. - 20., "the second one is dark");
        assert!(at(&l, 1440, 4).edge > at(&l, 1400, 4).edge, "but its light comes ahead of it");
        assert_eq!(at(&l, 1600, 4).edge, 50., "half of its first syllable");
        assert_eq!(at(&l, 1950, 4).edge, f32::INFINITY);
        assert_eq!(at(&l, 2200, 9).edge, 90., "after a letter of two bytes too");
    }

    #[test]
    fn words_rise_and_stay_up() {
        let l = line("one two", &[(0, 1000, 1400), (4, 1500, 1900)]);
        assert_eq!(at(&l, 1000, 0).shift.y, 0.);
        let (early, late) = (at(&l, 1300, 0).shift.y, at(&l, 4000, 0).shift.y);
        assert!(early < 0. && late == -RISE, "{early} {late}");
        assert_eq!(at(&l, 1300, 4).shift.y, 0.);
        assert_eq!(at(&l, 1300, 0).grow, 1.);
    }

    #[test]
    fn a_held_word_swells_letter_by_letter() {
        let l = line("love", &[(0, 1000, 3000)]);
        let (first, last) = (at(&l, 1900, 0), at(&l, 1900, 3));
        assert!(first.grow > last.grow && last.grow >= 1. && first.grow < 1.11, "{first:?} {last:?}");
        assert!(first.glow > 0. && first.glow <= 0.45);
        let over = at(&l, 20_000, 0);
        assert!((over.grow - 1.).abs() < 1e-3 && over.glow == 0. && (over.shift.y + RISE).abs() < 0.01, "{over:?}");
    }

    #[test]
    fn lines_arrive_one_after_the_other() {
        let (mut first, mut third) = (Slide::default(), Slide::default());
        first.push(10., 100., 0);
        third.push(10., 100., 2);
        assert_eq!((first.away(10.), third.away(10.05)), (100., 100.));
        assert!(first.away(10.15) < third.away(10.15));
        assert!(first.moving(10.5) && !first.moving(12.) && first.away(12.) == 0.);
        // Another line begins while this one still moves: no jump.
        let before = first.away(10.2);
        first.push(10.2, 50., 0);
        assert!((first.away(10.2) - before - 50.).abs() < 0.01);
    }

    #[test]
    fn long_silence_shows_and_the_next_line_leads_early() {
        let mut l = lyrics::Lyrics::default();
        l.lines = vec![line("a", &[]), line("b", &[])];
        (l.lines[0].start_ms, l.lines[0].end_ms) = (8000, Some(9000));
        (l.lines[1].start_ms, l.lines[1].end_ms) = (20_000, None);
        assert_eq!(gap_before(&l, 0, 30_000), Some((0, 8000)));
        assert_eq!(gap_before(&l, 1, 30_000), Some((9000, 20_000)));
        assert_eq!(line_end(&l, 1, 30_000), 30_000);
        assert_eq!((leading(&l, 19_400, 30_000), leading(&l, 19_600, 30_000)), (Some(0), Some(1)));
    }
}
