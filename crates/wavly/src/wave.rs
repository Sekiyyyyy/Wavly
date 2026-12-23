//! The liquid wave of the full screen player: five colors taken from the cover, and how fast they
//! roll. The numbers are those of `MeshBackdrop.tsx` and `meshPalette.ts` of the web version.
use super::*;

pub type Rgb = [f32; 3];
pub type Palette = [Rgb; 5];

/// What rolls before a cover is there.
const FIRST: Palette = [[12., 11., 20.], [36., 20., 56.], [22., 34., 62.], [148., 38., 86.], [84., 52., 168.]];
const FADE: f64 = 1.2;

#[derive(Default)]
pub struct Flow {
    from: Palette,
    to: Option<Palette>,
    since: f64,
    seconds: f32,
    speed: f32,
    last: f64,
}

fn luma(c: Rgb) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}
fn chroma(c: Rgb) -> f32 {
    c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
}
fn distance(a: Rgb, b: Rgb) -> f32 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] * 0.3 + d[1] * d[1] * 0.59 + d[2] * d[2] * 0.11).sqrt()
}
/// More color, and only as bright as white words can stand on.
fn tune(c: Rgb, color: f32, low: f32, high: f32) -> Rgb {
    let grey = luma(c);
    let c = c.map(|v| grey + (v - grey) * color);
    let now = luma(c).max(1.);
    c.map(|v| (v * now.clamp(low, high) / now).clamp(0., 255.))
}

/// The means of a 4 by 4 grid over an RGBA picture.
pub fn cells(w: u32, h: u32, rgba: &[u8]) -> [Rgb; 16] {
    let (w, h) = (w as usize, h as usize);
    std::array::from_fn(|n| {
        let (mut sum, mut count) = ([0.; 3], 0f32);
        let (x0, y0) = (n % 4 * w / 4, n / 4 * h / 4);
        for y in (y0..y0 + h / 4).step_by((h / 64).max(1)) {
            for x in (x0..x0 + w / 4).step_by((w / 64).max(1)) {
                let Some(p) = rgba.get((y * w + x) * 4..(y * w + x) * 4 + 3) else { continue };
                (0..3).for_each(|i| sum[i] += p[i] as f32);
                count += 1.
            }
        }
        let c = sum.map(|v| v / count.max(1.));
        let grey = luma(c);
        let dim = if grey > 0.38 * 255. { 0.38 * 255. / grey } else { 1. };
        c.map(|v| ((grey + (v - grey) * 1.3) * dim).clamp(0., 255.))
    })
}

/// A deep shadow, two tones of the body and two accents that differ.
pub fn palette(cells: &[Rgb; 16]) -> Palette {
    let mut by_light = *cells;
    by_light.sort_by(|a, b| luma(*a).total_cmp(&luma(*b)));
    let dark = by_light[0];
    let most = |rate: &dyn Fn(Rgb) -> f32| cells.iter().copied().rev().max_by(|a, b| rate(*a).total_cmp(&rate(*b))).unwrap_or(dark);
    let first = most(&|c| chroma(c) * 1.4 + luma(c) * 0.35);
    let second = most(&|c| distance(c, first) * 1.45 + chroma(c) * 0.9);
    // A cover of one color gets a neighbor of it, or nothing would seem to move.
    let second = if distance(second, first) < 24. { [first[2] * 0.92 + 12., first[0] * 0.85 + 10., first[1] * 1.05 + 22.] } else { second };
    [
        [dark[0] * 0.42, dark[1] * 0.42, dark[2] * 0.48],
        tune(by_light[6], 1.18, 28., 86.),
        tune(by_light[11], 1.24, 38., 102.),
        tune(first, 1.38, 52., 138.),
        tune(second, 1.32, 48., 128.),
    ]
}

impl Flow {
    /// Colors and time for this frame.
    pub fn step(&mut self, now: f64, cover: Option<Palette>, playing: bool, still: bool) -> ([Color; 5], f32) {
        let dt = (now - self.last).clamp(0., 0.1) as f32;
        self.last = now;
        let shown = |s: &Self| {
            let x = 1. - (1. - ((now - s.since) / FADE).clamp(0., 1.) as f32).powi(3);
            let to = s.to.unwrap_or(FIRST);
            std::array::from_fn::<Rgb, 5, _>(|n| std::array::from_fn(|i| s.from[n][i] + (to[n][i] - s.from[n][i]) * x))
        };
        if self.to.is_none() {
            (self.from, self.to, self.seconds) = (cover.unwrap_or(FIRST), Some(cover.unwrap_or(FIRST)), 2.5)
        } else if let Some(next) = cover.filter(|c| Some(*c) != self.to) {
            (self.from, self.to, self.since) = (shown(self), Some(next), now)
        }
        let speed = if playing { 1. } else { 0.36 };
        self.speed += (speed - self.speed) * (dt * 3.2).min(1.);
        if !still {
            self.seconds += dt * self.speed
        }
        (shown(self).map(|c| Color::rgba(c[0] / 255., c[1] / 255., c[2] / 255., 1.)), self.seconds)
    }
    /// The colors still change, also when nothing else moves.
    pub fn fading(&self, now: f64) -> bool {
        now - self.since < FADE
    }
}

#[test]
fn a_wave_has_the_colors_of_the_cover_and_never_glares() {
    // Left half red, right half blue, as bright as can be.
    let picture: Vec<u8> = (0..64 * 64).flat_map(|i| if i % 64 < 32 { [255, 0, 0, 255] } else { [0, 80, 255, 255] }).collect();
    let p = palette(&cells(64, 64, &picture));
    let (a, b) = (p[3], p[4]);
    assert!(a[0] > a[2] && b[2] > b[0] || a[2] > a[0] && b[0] > b[2], "both colors are in it: {p:?}");
    assert!(p.iter().all(|c| luma(*c) < 139.), "{p:?}");
    let grey = palette(&cells(8, 8, &[128; 8 * 8 * 4]));
    assert!(distance(grey[3], grey[4]) > 5., "one color still moves: {grey:?}");

    let mut flow = Flow::default();
    let (first, start) = flow.step(10., Some(p), true, false);
    let (_, later) = flow.step(10.1, Some(p), true, false);
    assert!(later > start);
    let (fading, _) = flow.step(10.2, Some(grey), true, true);
    assert_eq!(fading, first, "a new cover fades in");
    assert_ne!(flow.step(12., Some(grey), true, true).0, first);
    assert!(!flow.fading(12.));
}
