//! What AutoMix has to know of a song: where its beats, bars and phrases are at both ends, and
//! where it really starts and stops. A few tenths of a second of work, all of it here.

use crate::StreamDecoder;
use symphonia::core::dsp::{complex::Complex, fft::Fft};

/// Frames of the transform, about 46 ms, and the step between two, about 6 ms.
const N: usize = 512;
const HOP: usize = 64;
/// Seconds at each end that a grid is fitted to. A song may change its tempo in between.
const END: f64 = 100.;
/// Beats of a bar and of a phrase, as nearly all popular music has them.
pub const BAR: f64 = 4.;
pub const PHRASE: f64 = 32.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    /// Seconds from one beat to the next.
    pub beat: f64,
    /// Where some phrase starts, in seconds of the song.
    pub phrase: f64,
    /// 0 to 1. A wrong beat is worse than none, see `mix::SURE`.
    pub sure: f64,
}
impl Grid {
    pub fn bpm(&self) -> f64 {
        60. / self.beat
    }
    /// The last point of the grid of `beats` beats that is not after `t`.
    pub fn before(&self, t: f64, beats: f64) -> f64 {
        let step = beats * self.beat;
        self.phrase + ((t - self.phrase) / step + 1e-6).floor() * step
    }
    pub fn after(&self, t: f64, beats: f64) -> f64 {
        let step = beats * self.beat;
        self.phrase + ((t - self.phrase) / step - 1e-6).ceil() * step
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shape {
    pub head: Option<Grid>,
    pub tail: Option<Grid>,
    pub secs: f64,
    /// Where the song is at full strength for the first time, and for the last.
    pub starts: f64,
    pub ends: f64,
}

/// Reads a whole song.
pub fn shape(mut song: StreamDecoder) -> Result<Shape, String> {
    // A quarter of the usual rates is plenty for beats.
    let ch = song.channels;
    let step = (song.rate as usize / 11_000).max(1) * ch;
    let rate = song.rate as f64 / (step / ch) as f64;
    let (mut mono, mut rest) = (Vec::with_capacity(rate as usize * 240), Vec::new());
    loop {
        rest.extend_from_slice(song.samples());
        let whole = rest.len() / step * step;
        mono.extend(rest[..whole].chunks_exact(step).map(|c| c.iter().sum::<f32>() / step as f32));
        rest.drain(..whole);
        if !song.advance()? {
            break;
        }
    }
    Ok(shape_of(&mono, rate))
}

fn shape_of(mono: &[f32], rate: f64) -> Shape {
    let secs = mono.len() as f64 / rate;
    let cut = |from: f64, to: f64| &mono[(from * rate) as usize..((to * rate) as usize).min(mono.len())];
    let from = (secs - END).max(0.);
    let first = |bpm| grid(cut(0., secs.min(END)), rate, bpm);
    let last = |bpm| grid(cut(from, secs), rate, bpm).map(|g| Grid { phrase: g.phrase + from, ..g });
    let mut head = first(None);
    let mut tail = if from == 0. { head } else { last(None) };
    if let (Some(a), Some(b)) = (head, tail) {
        // A song that seems to change its tempo mostly has one that was misheard at one end.
        if (a.beat / b.beat - 1.).abs() > 0.02 {
            if a.sure > b.sure { tail = last(Some(a.bpm())).filter(|g| g.sure > 0.3).or(tail) } else { head = first(Some(b.bpm())).filter(|g| g.sure > 0.3).or(head) }
        }
    }
    let (starts, ends) = strength(mono, rate, head.or(tail).map_or(4., |g| g.beat * 16.));
    Shape { head, tail, secs, starts, ends }
}

/// Where a song is loud for the first and the last time, in windows of `window` seconds.
fn strength(mono: &[f32], rate: f64, window: f64) -> (f64, f64) {
    let secs = mono.len() as f64 / rate;
    let loud: Vec<f32> = mono.chunks((window * rate) as usize).map(|c| (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt()).collect();
    let bar = loud.iter().fold(0f32, |m, x| m.max(*x)) * 0.6;
    let full = |n: &usize| loud[*n] >= bar && loud[n + 1] >= bar;
    let pairs = 0..loud.len().saturating_sub(1);
    let starts = pairs.clone().find(full).map_or(0., |n| n as f64 * window);
    let ends = pairs.rev().find(full).map_or(secs, |n| (n + 2) as f64 * window);
    // A song that is quiet for longer than this is quiet on purpose.
    (starts.min(secs / 3.), ends.clamp(secs / 2., secs))
}

/// The beats of a stretch of sound, if it has a steady one: at any tempo, or near `bpm`.
fn grid(mono: &[f32], rate: f64, bpm: Option<f64>) -> Option<Grid> {
    const BINS: usize = N / 2;
    let count = mono.len().checked_sub(N)? / HOP;
    let fps = rate / HOP as f64;
    if (count as f64) < fps * 12. {
        return None;
    }
    let fft = Fft::new(N);
    let window: Vec<f32> = (0..N).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / N as f32).cos()).collect();
    let mut frame = vec![Complex::new(0., 0.); N];
    // The loudness of every note, as the ear has it: by its logarithm.
    let mut notes = vec![0f32; count * BINS];
    for (n, out) in notes.chunks_exact_mut(BINS).enumerate() {
        for (z, (x, w)) in frame.iter_mut().zip(mono[n * HOP..].iter().zip(&window)) {
            *z = Complex::new(x * w, 0.)
        }
        fft.fft_inplace(&mut frame);
        for (o, z) in out.iter_mut().zip(&frame) {
            *o = (1. + 40. * (z.re * z.re + z.im * z.im).sqrt()).ln()
        }
    }
    // What starts anew in each frame, and how much of that is a kick. Every register counts the
    // same, however many bins it has, or a hat between two beats would drown the kick on them.
    let bin = |hz: f64| ((hz / rate * N as f64).round() as usize).clamp(1, BINS);
    let bands = [30., 150., 400., 1000., 2500., 5500.].map(bin);
    let mut starts = vec![0f32; count];
    let mut kicks = vec![0f32; count];
    for n in 3..count {
        let (now, then) = (&notes[n * BINS..][..BINS], &notes[(n - 3) * BINS..][..BINS]);
        let rise = |r: std::ops::Range<usize>| r.map(|k| (now[k] - then[k]).max(0.)).sum::<f32>();
        let parts: Vec<f32> = bands.windows(2).map(|b| rise(b[0]..b[1]) / (b[1] - b[0]).max(1) as f32).collect();
        kicks[n] = parts[0];
        starts[n] = parts.iter().sum::<f32>() + parts[0] * 2.
    }
    let beats = level(&starts, (fps * 0.4) as usize);
    let sum: f64 = beats.iter().map(|x| *x as f64).sum();
    if sum <= 0. {
        return None;
    }

    // Songs repeat after a beat, and after two and four. The ear prefers a tempo near 120.
    let like = |lag: usize| {
        let same = |lag: usize| beats[lag..].iter().zip(&beats).map(|(a, b)| a * b).sum::<f32>() / (count - lag) as f32;
        let bpm = 60. * fps / lag as f64;
        let ear = (-0.5 * ((bpm / 122.).log2() / 0.55).powi(2)).exp() as f32;
        (same(lag) + 0.7 * same(lag * 2) + 0.7 * same(lag * 4)) * ear
    };
    let mut lags: Vec<(usize, f32)> = ((60. * fps / 185.) as usize..=(60. * fps / 68.) as usize).map(|lag| (lag, like(lag))).collect();
    let peak = |n: usize| (n == 0 || lags[n - 1].1 <= lags[n].1) && (n + 1 == lags.len() || lags[n + 1].1 < lags[n].1);
    let peaks: Vec<bool> = (0..lags.len()).map(peak).collect();
    lags = lags.into_iter().zip(peaks).filter(|l| l.1).map(|l| l.0).collect();
    lags.sort_by(|a, b| b.1.total_cmp(&a.1));
    lags.truncate(6);
    if let Some(bpm) = bpm {
        lags = vec![((60. * fps / bpm).round() as usize, 1.)]
    }

    // Exactly: the length on which the starts of the whole stretch fall together best.
    let turn = |from: usize, to: usize, period: f64| {
        let w = std::f64::consts::TAU / period;
        beats[from..to].iter().zip(from..).filter(|(b, _)| **b > 0.).fold((0., 0.), |(c, s), (b, n)| {
            let (y, x) = (w * n as f64).sin_cos();
            (c + *b as f64 * x, s + *b as f64 * y)
        })
    };
    // Halves of a beat too: an intro may have nothing but the hats between the beats.
    let pull = |period: f64| [period, period / 2.].iter().map(|p| { let (c, s) = turn(0, count, *p); c.hypot(s) }).sum::<f64>();
    let nearest = |near: f64, reach: f64, steps: i32| {
        let tries = (-steps..=steps).map(|k| near * (1. + reach * k as f64 / steps as f64));
        tries.map(|p| (p, pull(p))).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((near, 0.))
    };
    // Two thirds of a tempo repeat nearly as well, but nothing falls together on them.
    let near = lags.iter().map(|l| nearest(l.0 as f64, 0.03, 60)).max_by(|a, b| {
        let ear = |p: f64| (-0.5 * ((60. * fps / p / 122.).log2() / 0.6).powi(2)).exp();
        (a.1 * ear(a.0)).total_cmp(&(b.1 * ear(b.0)))
    })?;
    let period = nearest(nearest(near.0, 0.0012, 24).0, 0.0001, 10).0;

    // The beat is where most starts, not halfway to the next one.
    const SLOTS: usize = 64;
    let mut wheel = [0f64; SLOTS];
    for (n, b) in beats.iter().enumerate() {
        wheel[((n as f64 / period).fract() * SLOTS as f64) as usize % SLOTS] += *b as f64
    }
    let at = |k: usize| wheel[k % SLOTS];
    let smooth: Vec<f64> = (0..SLOTS).map(|k| at(k + SLOTS - 1) + 2. * at(k) + at(k + 1)).collect();
    let top = (0..SLOTS).max_by(|a, b| smooth[*a].total_cmp(&smooth[*b]))?;
    let near = |k: usize| smooth[k % SLOTS];
    let (a, b, c) = (near(top + SLOTS - 1), near(top), near(top + 1));
    let bend = if a - 2. * b + c < 0. { 0.5 * (a - c) / (a - 2. * b + c) } else { 0. };
    let first = (top as f64 + 0.5 + bend) / SLOTS as f64 * period;

    // Sure is what stays in step from one part to the next, stands out, and is not as strong
    // between two beats.
    const PARTS: usize = 5;
    let part = count / PARTS;
    let (c, s, all) = (0..PARTS).fold((0., 0., 1e-9), |(c, s, all), n| {
        let (x, y) = turn(n * part, (n + 1) * part, period / 2.);
        (c + x, s + y, all + x.hypot(y))
    });
    let steady: f64 = c.hypot(s) / all;
    let clear = smooth[top] / (smooth.iter().sum::<f64>() / SLOTS as f64);
    let apart = 1. - near(top + SLOTS / 2) / smooth[top];
    let sure = steady.powi(3) * ((clear - 1.) / 2.).clamp(0., 1.) * (0.5 + 0.5 * apart);
    #[cfg(test)]
    println!("{:.2} bpm: steady {steady:.2}, clear {clear:.2}, apart {apart:.2}, sure {sure:.2}", 60. * fps / period);

    // Bars start where the harmony moves and the kick is strongest, phrases where most changes.
    let whole = ((count as f64 - first) / period) as usize;
    let spot = |n: usize| first + n as f64 * period;
    let color: Vec<Vec<f32>> = (0..whole).map(|n| {
        let (from, to) = (spot(n) as usize, (spot(n + 1) as usize).min(count));
        let mut sum = vec![0f32; BINS];
        for f in (from..to).step_by(4) {
            sum.iter_mut().zip(&notes[f * BINS..][..BINS]).for_each(|(s, x)| *s += x)
        }
        let len = sum.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-6);
        sum.iter_mut().for_each(|x| *x /= len);
        sum
    }).collect();
    let moved = |a: usize, b: usize| 1. - color[a].iter().zip(&color[b]).map(|(x, y)| x * y).sum::<f32>();
    let hit = |n: usize| { let f = spot(n) as usize; kicks[f.saturating_sub(3)..(f + 4).min(count)].iter().fold(0f32, |m, x| m.max(*x)) };
    let best = |from: usize, step: usize, tries: usize, score: &dyn Fn(usize) -> f32| {
        (0..tries).map(|k| from + k * step / tries).max_by(|a, b| {
            let mean = |k: usize| { let at: Vec<f32> = (k..whole).step_by(step).filter(|n| *n > 0).map(score).collect(); at.iter().sum::<f32>() / at.len().max(1) as f32 };
            mean(*a).total_cmp(&mean(*b))
        }).unwrap_or(from)
    };
    let (moves, hits): (Vec<f32>, Vec<f32>) = (0..whole).map(|n| (if n > 0 { moved(n - 1, n) } else { 0. }, hit(n))).unzip();
    let mean = |v: &[f32]| (v.iter().sum::<f32>() / v.len().max(1) as f32).max(1e-6);
    let (m, h) = (mean(&moves), mean(&hits));
    let bar = best(0, 4, 4, &|n| moves[n] / m + 0.7 * hits[n] / h);
    // The four beats before a phrase against the four after it.
    let phrase = best(bar, 32, 8, &|n| if n >= 4 && n + 4 <= whole { (0..4).map(|k| moved(n - 4 + k, n + k)).sum() } else { 0. });

    // The middle of the frame in which the rise was seen is a little after the rise.
    let secs = |f: f64| (f * HOP as f64 + N as f64 * 0.5) / rate;
    Some(Grid { beat: period / fps, phrase: secs(spot(phrase)), sure })
}

/// What rises above its surroundings.
fn level(x: &[f32], reach: usize) -> Vec<f32> {
    let mut sum = vec![0f64; x.len() + 1];
    for (n, v) in x.iter().enumerate() {
        sum[n + 1] = sum[n] + *v as f64
    }
    x.iter().enumerate().map(|(n, v)| {
        let (a, b) = (n.saturating_sub(reach), (n + reach).min(x.len()));
        (v - ((sum[b] - sum[a]) / (b - a) as f64) as f32 * 1.15).max(0.)
    }).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A band of three: a kick on every beat, a hat between them, a chord for every bar. The first
    /// eight bars and the last four are quiet, without the kick.
    pub fn band(bpm: f64, bars: usize, rate: f64, lead: f64) -> Vec<f32> {
        let beat = 60. / bpm;
        let len = ((lead + bars as f64 * 4. * beat) * rate) as usize;
        let chords = [[220., 261.6, 329.6], [174.6, 220., 261.6], [261.6, 329.6, 392.], [196., 246.9, 293.7]];
        let mut noise = 1u32;
        (0..len).map(|n| {
            let t = n as f64 / rate - lead;
            noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            if t < 0. { return 0. }
            let bar = (t / beat / 4.) as usize;
            let full = (8..bars - 4).contains(&bar);
            let on = (t / beat).fract() * beat;
            let off = (t / beat + 0.5).fract() * beat;
            let tone = |f: f64, t: f64| (t * f * std::f64::consts::TAU).sin();
            let kick = if full { tone(52. + 60. * (-on * 40.).exp(), on) * (-on * 14.).exp() * 0.6 } else { 0. };
            let hat = (noise as f64 / u32::MAX as f64 - 0.5) * (-off * 60.).exp() * 0.25;
            // Another part of the song sounds an octave higher.
            let up = if bar / 8 % 2 == 1 { 2. } else { 1. };
            let chord: f64 = chords[bar % 4].iter().map(|f| tone(f * up, t)).sum::<f64>() * if full { 0.09 } else { 0.03 };
            (kick + hat + chord) as f32
        }).collect()
    }

    #[test]
    fn finds_beats_bars_and_phrases() {
        for (bpm, lead) in [(124., 0.31), (96.5, 0.), (174., 0.12)] {
            let rate = 11_025.;
            let s = shape_of(&band(bpm, 64, rate, lead), rate);
            for g in [s.head.unwrap(), s.tail.unwrap()] {
                assert!((g.bpm() - bpm).abs() < 0.05, "{bpm}: {g:?}");
                let off = |beats: f64| { let step = beats * g.beat; ((g.phrase - lead) / step + 0.5).rem_euclid(1.) * step - step / 2. };
                assert!(off(1.).abs() < 0.012, "{bpm}: a beat is off by {:.3} s", off(1.));
                assert!(off(4.).abs() < 0.012, "{bpm}: a bar is off by {:.3} s", off(4.));
                assert!(off(32.).abs() < 0.012, "{bpm}: a phrase is off by {:.3} s", off(32.));
                assert!(g.sure > 0.6, "{bpm}: {g:?}")
            }
            let bar = 240. / bpm;
            assert!((s.starts - (lead + 8. * bar)).abs() < 4.1 * bar && (s.ends - (lead + 60. * bar)).abs() < 4.1 * bar, "{bpm}: {s:?}")
        }
    }

    #[test]
    fn has_no_beat_for_what_has_none() {
        let rate = 11_025.;
        let mut noise = 1u32;
        let hiss: Vec<f32> = (0..rate as usize * 60).map(|_| { noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); noise as f32 / u32::MAX as f32 - 0.5 }).collect();
        assert!(shape_of(&hiss, rate).head.is_none_or(|g| g.sure < 0.2), "{:?}", shape_of(&hiss, rate));
        assert_eq!(shape_of(&vec![0.; rate as usize * 60], rate).head, None);
        assert_eq!(shape_of(&hiss[..5000], rate).head, None)
    }

    /// `WAVLY_SONGS=folder cargo test -p wavly-audio --release real_songs -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a folder of songs"]
    fn real_songs() {
        for f in std::fs::read_dir(std::env::var("WAVLY_SONGS").unwrap()).unwrap().flatten() {
            let Ok(song) = std::fs::File::open(f.path()).map_err(|e| e.to_string()).and_then(StreamDecoder::cached) else { continue };
            let start = std::time::Instant::now();
            let s = shape(song).unwrap();
            let g = |g: Option<Grid>| g.map_or("no beat".into(), |g| format!("{:.2} bpm, sure {:.2}", g.bpm(), g.sure));
            println!("{:?}: {:.0} s, full from {:.0} to {:.0}; {} / {} ({:.2} s)", f.file_name(), s.secs, s.starts, s.ends, g(s.head), g(s.tail), start.elapsed().as_secs_f32())
        }
    }
}
