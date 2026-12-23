//! A song as a picture to share, in the styles and sizes of the web version (`ShareMusicModal.tsx`).
//! The preview and the file are drawn by the same code, only their scale differs.
use super::*;

const STYLES: [&str; 4] = ["Aura", "Glass", "Vinyl", "Poster"];
const FORMATS: [(&str, f32, f32); 3] = [("Card", 1080., 1350.), ("Story", 1080., 1920.), ("Square", 1080., 1080.)];
// Places in the two lists.
const AURA: usize = 0;
const GLASS: usize = 1;
const VINYL: usize = 2;
const STORY: usize = 1;
const SQUARE: usize = 2;
const MOST_LINES: usize = 4;
/// Its paper, and the ink on it. The hint of blue keeps light looks from turning it over.
const PAPER: Color = Color::hex(0xf4f1ea);
const INK: Color = Color::hex(0x16151a);

type Pixels = (u32, u32, Arc<Vec<u8>>);
/// Everything a card is made of that comes from the cover.
#[derive(Clone)]
pub struct Picture {
    /// The cover, its colors run into each other, the cover behind frosted glass, a record, grain.
    sheets: [Pixels; 5],
    colors: Colors,
    /// There was a cover.
    art: bool,
}
#[derive(Clone, Copy)]
struct Colors {
    /// Paper and ink in the hue of the cover.
    paper: Color,
    ink: Color,
    accent: Color,
    /// The strongest colors, from light to dark.
    five: [Color; 5],
}
pub struct Sheet {
    track: Track,
    style: usize,
    format: usize,
    /// Lines of the lyrics on it, in the order they are sung.
    lines: Vec<usize>,
    words: bool,
    /// `None` while it loads.
    art: Option<(Picture, [ImageId; 5])>,
    busy: bool,
}
impl Sheet {
    #[cfg(test)]
    pub fn ready(&self) -> bool {
        self.art.is_some()
    }
}
/// Everything that is drawn.
struct Card<'a> {
    title: &'a str,
    artist: &'a str,
    album: &'a str,
    /// Milliseconds: where the song is, and how long.
    time: (u64, u64),
    style: usize,
    format: usize,
    lines: Vec<&'a str>,
    colors: Colors,
    art: bool,
    images: [ImageId; 5],
}

// ----- what the cover gives -----

fn hsl([r, g, b]: [f32; 3]) -> (f32, f32, f32) {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let (l, d) = ((max + min) * 0.5, max - min);
    if d <= f32::EPSILON { return (0., 0., l) }
    let s = if l > 0.5 { d / (2. - max - min) } else { d / (max + min) };
    let h = if max == r { (g - b) / d + if g < b { 6. } else { 0. } } else if max == g { (b - r) / d + 2. } else { (r - g) / d + 4. };
    (h / 6., s, l)
}
fn of_hsl(h: f32, s: f32, l: f32) -> Color {
    let q = if l < 0.5 { l * (1. + s) } else { l + s - l * s };
    let p = 2. * l - q;
    let part = |t: f32| match t.rem_euclid(1.) {
        t if t < 1. / 6. => p + (q - p) * 6. * t,
        t if t < 0.5 => q,
        t if t < 2. / 3. => p + (q - p) * (2. / 3. - t) * 6.,
        _ => p,
    };
    Color::rgba(part(h + 1. / 3.), part(h), part(h - 1. / 3.), 1.)
}
fn unit(p: &image::Rgba<u8>) -> [f32; 3] {
    [p.0[0], p.0[1], p.0[2]].map(|c| c as f32 / 255.)
}
fn luma([r, g, b]: [f32; 3]) -> f32 {
    r * 0.299 + g * 0.587 + b * 0.114
}

/// The strongest colors of a cover. An average would be mud.
fn colors(cover: &image::RgbaImage) -> Colors {
    let small = image::imageops::thumbnail(cover, 40, 40);
    let dots: Vec<[f32; 3]> = small.pixels().map(unit).collect();
    // Five centers that move to the middle of what is closest to them. They start far apart.
    let far = |a: [f32; 3], b: [f32; 3]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>();
    let mut mid = vec![dots[dots.len() / 2]];
    while mid.len() < 5 {
        let next = dots.iter().max_by(|a, b| { let d = |x: [f32; 3]| mid.iter().map(|m| far(*m, x)).fold(f32::MAX, f32::min); d(**a).total_cmp(&d(**b)) }).unwrap();
        mid.push(*next)
    }
    let mut size = [0f32; 5];
    for _ in 0..8 {
        let mut sum = [([0f32; 3], 0f32); 5];
        for d in &dots {
            let n = (0..5).min_by(|a, b| far(mid[*a], *d).total_cmp(&far(mid[*b], *d))).unwrap();
            for i in 0..3 { sum[n].0[i] += d[i] }
            sum[n].1 += 1.
        }
        for n in 0..5 {
            if sum[n].1 > 0. { mid[n] = sum[n].0.map(|c| c / sum[n].1) }
            size[n] = sum[n].1 / dots.len() as f32
        }
    }
    // The hue that strikes: vivid, and not only a speck.
    let strikes = |n: usize| { let (_, s, l) = hsl(mid[n]); s * (1. - (l - 0.5).abs() * 1.4).max(0.05) * (0.25 + size[n]) };
    let (h, s, _) = hsl(mid[(0..5).max_by(|a, b| strikes(*a).total_cmp(&strikes(*b))).unwrap()]);
    let grey = s < 0.12;
    let mut five = mid.clone();
    five.sort_by(|a, b| luma(*b).total_cmp(&luma(*a)));
    let tone = |s: f32, l: f32| of_hsl(h, if grey { 0.03 } else { s }, l);
    Colors { paper: tone(0.42, 0.86), ink: tone(0.5, 0.13), accent: tone(0.62, 0.42), five: std::array::from_fn(|n| Color::rgba(five[n][0], five[n][1], five[n][2], 1.)) }
}

/// The cover as if its colors were wet: vivid, and dark enough for white words on any cover.
fn mesh(cover: &image::RgbaImage) -> image::RgbaImage {
    let small = image::imageops::thumbnail(cover, 48, 48);
    let mut soft = image::imageops::blur(&small, 7.5);
    let mean = soft.pixels().map(|p| luma(unit(p))).sum::<f32>() / 2304.;
    let k = (mean.clamp(0.2, 0.34) / mean.max(0.02)).min(2.2);
    for p in soft.pixels_mut() {
        let c = unit(p);
        let l = luma(c);
        for (out, c) in p.0.iter_mut().zip(c) { *out = (((l + (c - l) * 1.7) * k).clamp(0., 0.62) * 255.) as u8 }
    }
    image::imageops::resize(&soft, 540, 540, image::imageops::FilterType::CatmullRom)
}
/// A record from above, in the light of a window. Its label is drawn over the middle.
fn record() -> image::RgbaImage {
    let n = 900;
    image::RgbaImage::from_fn(n, n, |x, y| {
        let (dx, dy) = ((x as f32 + 0.5) / n as f32 * 2. - 1., (y as f32 + 0.5) / n as f32 * 2. - 1.);
        let r = dx.hypot(dy);
        let edge = ((1. - r) * n as f32 * 0.5).clamp(0., 1.);
        let grooves = if (0.38..0.965).contains(&r) { (r * 640.).sin() * 0.012 + if [0.52, 0.66, 0.81].iter().any(|g| (r - g).abs() < 0.0035) { -0.035 } else { 0. } } else { 0. };
        // Grooves mirror a lamp as two fans of light.
        let turn = dy.atan2(dx) + 0.72;
        let fans = turn.cos().abs().powi(26) * 0.26 + (turn + 0.5).cos().abs().powi(60) * 0.1;
        let shine = if r > 0.36 { fans * (0.75 + (r * 640.).sin() * 0.25) } else { 0. };
        let rim = if r > 0.975 { 0.07 } else { 0. };
        let c = ((0.062 + grooves + shine + rim).clamp(0., 1.) * 255.) as u8;
        image::Rgba([c, c, (c as f32 * 1.04).min(255.) as u8, (edge * 255.) as u8])
    })
}
/// Film grain. Without it a soft gradient looks like plastic.
fn grain() -> image::RgbaImage {
    let mut seed = 0x9e37_79b9u32;
    image::RgbaImage::from_fn(256, 256, |_, _| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let c = if seed & 1 == 0 { 0 } else { 255 };
        image::Rgba([c, c, c, (seed >> 8) as u8])
    })
}
impl Picture {
    fn new(cover: Option<image::DynamicImage>) -> Self {
        let art = cover.is_some();
        // Without a cover the card is dressed in the colors of Wavly.
        let cover = cover.map_or_else(
            || image::RgbaImage::from_fn(64, 64, |x, y| { let t = (x + y) as f32 / 126.; let c = Color::hex(0xfa2d55).lerp(Color::hex(0x8b5cf6), t).to_array(); image::Rgba([c[0], c[1], c[2], 1.].map(|c| (c * 255.) as u8)) }),
            |c| c.into_rgba8(),
        );
        let frost = image::imageops::blur(&image::imageops::thumbnail(&cover, 160, 160), 5.5);
        let colors = colors(&cover);
        let mesh = mesh(&cover);
        let pack = |i: image::RgbaImage| (i.width(), i.height(), Arc::new(i.into_raw()));
        Self { sheets: [pack(cover), pack(mesh), pack(frost), pack(record()), pack(grain())], colors, art }
    }
    fn upload(&self, ctx: &mut Context) -> [ImageId; 5] {
        std::array::from_fn(|n| { let (w, h, rgba) = &self.sheets[n]; ctx.add_image(*w, *h, rgba.to_vec()) })
    }
}

// ----- the four cards -----

/// A card while it is drawn: everything is measured in its pixels, wherever it is on screen.
struct Pen<'a> {
    a: Rect,
    k: f32,
    card: &'a Card<'a>,
}
impl Pen<'_> {
    fn at(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        rect(self.a.left() + x * self.k, self.a.top() + y * self.k, w * self.k, h * self.k)
    }
    /// Lays words out, and returns them with their height.
    fn set(&self, ui: &mut Ui, s: &str, size: f32, weight: Weight, w: f32, lines: usize) -> (std::rc::Rc<rust_glass::text::TextLayout>, f32) {
        let l = clamp(ui, s, size * self.k, weight, w * self.k, lines);
        let h = l.size.y / self.k;
        (l, h)
    }
    fn put(&self, ui: &mut Ui, l: &std::rc::Rc<rust_glass::text::TextLayout>, x: f32, y: f32, c: Color) {
        ui.painter().text(self.at(x, y, 0., 0.).min, l, c)
    }
    /// The same, in the middle of `x` and to its left.
    fn put_mid(&self, ui: &mut Ui, l: &std::rc::Rc<rust_glass::text::TextLayout>, x: f32, y: f32, c: Color) {
        self.put(ui, l, x - l.size.x / self.k * 0.5, y, c)
    }
    fn put_end(&self, ui: &mut Ui, l: &std::rc::Rc<rust_glass::text::TextLayout>, x: f32, y: f32, c: Color) {
        self.put(ui, l, x - l.size.x / self.k, y, c)
    }
    fn cover(&self, ui: &mut Ui, b: Rect, corner: impl Into<Corner>) {
        ui.painter().image(b, corner, self.card.images[0], crop(1., b), Color::WHITE);
        if !self.card.art { ui.painter().icon(b.center(), b.width() * 0.3, Icon::WavlyWave, Color::WHITE); ui.painter().icon(b.center(), b.width() * 0.3, Icon::WavlyNote, Color::WHITE) }
    }
    fn grain(&self, ui: &mut Ui, strength: f32) {
        let (_, w, h) = FORMATS[self.card.format];
        for x in 0..(w / 256.).ceil() as usize {
            for y in 0..(h / 256.).ceil() as usize {
                ui.painter().image(self.at(x as f32 * 256., y as f32 * 256., 256., 256.), 0., self.card.images[4], UV, Color::WHITE.fade(strength))
            }
        }
    }
    /// The logo and the name. Returns how wide they are.
    fn mark(&self, ui: &mut Ui, x: f32, mid: f32, size: f32, c: Color) -> f32 {
        let b = self.at(x, mid - size * 0.5, size, size);
        ui.painter().icon(b.center(), size * 1.05 * self.k, Icon::WavlyWave, c);
        ui.painter().icon(b.center(), size * 1.05 * self.k, Icon::WavlyNote, c);
        let (l, h) = self.set(ui, "Wavly", size * 0.62, Weight::ExtraBold, 300., 1);
        self.put(ui, &l, x + size * 1.14, mid - h * 0.5, c);
        size * 1.14 + l.size.x / self.k
    }
    fn mark_width(&self, ui: &mut Ui, size: f32) -> f32 {
        size * 1.14 + self.set(ui, "Wavly", size * 0.62, Weight::ExtraBold, 300., 1).0.size.x / self.k
    }
    /// The chosen lines, as large as they fit. Returns their layouts, the gap between them, and how high they are.
    fn lyrics(&self, ui: &mut Ui, largest: f32, w: f32, room: f32) -> (Vec<(std::rc::Rc<rust_glass::text::TextLayout>, f32)>, f32, f32) {
        let mut size = largest;
        loop {
            let set: Vec<_> = self.card.lines.iter().map(|s| self.set(ui, s, size, Weight::ExtraBold, w, 3)).collect();
            let gap = size * 0.34;
            let tall = set.iter().map(|l| l.1 + gap).sum::<f32>() - gap;
            if tall <= room || size < 34. { return (set, gap, tall) }
            size *= 0.93
        }
    }
}

impl Card<'_> {
    fn draw(&self, ui: &mut Ui, a: Rect) {
        let pen = Pen { a, k: a.width() / FORMATS[self.format].1, card: self };
        let old = ui.mask;
        ui.mask = ui.painter().add_mask(a, 0., false, Default::default());
        match self.style {
            AURA => self.aura(ui, &pen),
            GLASS => self.glass(ui, &pen),
            VINYL => self.vinyl(ui, &pen),
            _ => self.poster(ui, &pen),
        }
        ui.mask = old
    }
    /// One of three: for the card, the story, the square.
    fn by(&self, card: f32, story: f32, square: f32) -> f32 {
        [card, story, square][self.format]
    }
    fn size(&self) -> (f32, f32) {
        (FORMATS[self.format].1, FORMATS[self.format].2)
    }
    fn length(&self) -> String {
        if self.time.1 > 0 { format_ms(self.time.1) } else { String::new() }
    }

    /// The cover in a room lit by its own colors.
    fn aura(&self, ui: &mut Ui, p: &Pen) {
        let (w, h) = self.size();
        ui.painter().image(p.a, 0., self.images[1], crop(1., p.a), Color::WHITE);
        ui.painter().gradient(p.a, 0., Color::BLACK.fade(0.), Color::BLACK.fade(0.42), vec2(0., 1.));
        p.grain(ui, 0.075);
        let white = Color::WHITE;
        let bottom = self.by(70., 210., 62.);
        if self.lines.is_empty() {
            let z = self.by(780., 850., 590.);
            let (title, th) = p.set(ui, self.title, self.by(66., 74., 54.), Weight::ExtraBold, w - 150., 2);
            let (artist, ah) = p.set(ui, self.artist, self.by(34., 38., 30.), Weight::Medium, w - 200., 1);
            let gap = self.by(58., 70., 44.);
            let tall = z + gap + th + 14. + ah;
            let y = ((h - bottom - 40. - tall) * 0.5).max(56.);
            let b = p.at((w - z) * 0.5, y, z, z);
            let r = 44. * p.k;
            ui.painter().shadow(b.translate(vec2(0., 44. * p.k)), r, 90. * p.k, Color::BLACK.fade(0.5));
            p.cover(ui, b, r);
            ui.painter().stroke(b, r, 2. * p.k, white.fade(0.16));
            // Lines in the middle need their layout in the middle too, so each is set alone.
            let mut at = y + z + gap;
            for line in split(ui, p, self.title, self.by(66., 74., 54.), w - 150.) {
                p.put_mid(ui, &line.0, w * 0.5, at, white);
                at += line.1
            }
            let _ = title;
            p.put_mid(ui, &artist, w * 0.5, y + z + gap + th + 14., white.fade(0.72))
        } else {
            let pad = 84.;
            let z = 132.;
            let foot = h - bottom - z - 64.;
            let (set, gap, tall) = p.lyrics(ui, self.by(88., 96., 72.), w - pad * 2., foot - self.by(110., 260., 80.) - 60.);
            let mut y = self.by(110., 260., 80.) + (foot - self.by(110., 260., 80.) - 60. - tall) * 0.5;
            for (l, lh) in &set {
                p.put(ui, l, pad, y, white);
                y += lh + gap
            }
            p.cover(ui, p.at(pad, foot, z, z), 26. * p.k);
            let (l, lh) = p.set(ui, self.title, 38., Weight::ExtraBold, w - pad * 2. - z - 30., 1);
            p.put(ui, &l, pad + z + 30., foot + z * 0.5 - lh - 1., white);
            let (l, _) = p.set(ui, self.artist, 30., Weight::Medium, w - pad * 2. - z - 30., 1);
            p.put(ui, &l, pad + z + 30., foot + z * 0.5 + 5., white.fade(0.7))
        }
        let m = p.mark_width(ui, 44.);
        let x = if self.lines.is_empty() { (w - m) * 0.5 } else { w - 84. - m };
        p.mark(ui, x, h - bottom, 44., white.fade(0.85));
    }

    /// The cover as far as it goes, and a player of frosted glass over it.
    fn glass(&self, ui: &mut Ui, p: &Pen) {
        let (w, h) = self.size();
        let white = Color::WHITE;
        let quote = !self.lines.is_empty();
        ui.painter().image(p.a, 0., self.images[if quote { 2 } else { 0 }], crop(1., p.a), white);
        ui.painter().gradient(p.a, 0., Color::BLACK.fade(if quote { 0.2 } else { 0.1 }), Color::BLACK.fade(0.36), vec2(0., 1.));
        p.grain(ui, 0.05);
        // The part of the cover behind a pane, out of focus.
        let uv = crop(1., p.a);
        let pane = |ui: &mut Ui, x: f32, y: f32, pw: f32, ph: f32, radius: f32| {
            let b = p.at(x, y, pw, ph);
            let r = radius * p.k;
            ui.painter().shadow(b.translate(vec2(0., 26. * p.k)), r, 56. * p.k, Color::BLACK.fade(0.36));
            let part = |v: f32, whole: f32| v / whole;
            let from = uv.min + vec2(uv.width() * part(x, w), uv.height() * part(y, h));
            let u = Rect::from_min_size(from, vec2(uv.width() * part(pw, w), uv.height() * part(ph, h)));
            ui.painter().image(b, r, self.images[2], u, white);
            ui.painter().gradient(b, r, white.fade(0.2), Color::BLACK.fade(0.3), vec2(0., 1.));
            ui.painter().fill(b, r, Color::BLACK.fade(0.2));
            // Light catches the upper rim.
            ui.painter().stroke(b, r, 2.5 * p.k, white.fade(0.3))
        };
        let side = self.by(56., 60., 48.);
        let low = self.by(56., 240., 48.);
        let pw = w - side * 2.;
        let inner = 50.;
        if quote {
            let room = h - low - self.by(56., 240., 48.) - 330.;
            let (set, gap, tall) = p.lyrics(ui, self.by(74., 80., 62.), pw - inner * 2., room);
            let ph = tall + 270.;
            let y = (h - ph) * 0.5;
            pane(ui, side, y, pw, ph, 60.);
            let mut at = y + 58.;
            for (l, lh) in &set {
                p.put(ui, l, side + inner, at, white);
                at += lh + gap
            }
            let z = 104.;
            let foot = y + ph - inner - z;
            p.cover(ui, p.at(side + inner, foot, z, z), 22. * p.k);
            let m = p.mark_width(ui, 40.);
            let names = pw - inner * 2. - z - 26. - m - 30.;
            let (l, lh) = p.set(ui, self.title, 34., Weight::ExtraBold, names, 1);
            p.put(ui, &l, side + inner + z + 26., foot + z * 0.5 - lh, white);
            let (l, _) = p.set(ui, self.artist, 27., Weight::Medium, names, 1);
            p.put(ui, &l, side + inner + z + 26., foot + z * 0.5 + 5., white.fade(0.72));
            p.mark(ui, side + pw - inner - m, foot + z * 0.5, 40., white.fade(0.9));
            return;
        }
        let (title, th) = p.set(ui, self.title, self.by(56., 60., 50.), Weight::ExtraBold, pw - inner * 2., 2);
        let (artist, ah) = p.set(ui, self.artist, 33., Weight::Medium, pw - inner * 2., 1);
        let ph = 46. + th + 8. + ah + 40. + 8. + 14. + 32. + 20. + 66. + 40.;
        let y = h - low - ph;
        pane(ui, side, y, pw, ph, 60.);
        let mut at = y + 46.;
        p.put(ui, &title, side + inner, at, white);
        at += th + 8.;
        p.put(ui, &artist, side + inner, at, white.fade(0.74));
        at += ah + 40.;
        let line = pw - inner * 2.;
        let part = if self.time.1 > 0 { (self.time.0 as f32 / self.time.1 as f32).clamp(0., 1.) } else { 0. };
        ui.painter().fill(p.at(side + inner, at, line, 8.), Corner::Capsule, white.fade(0.28));
        ui.painter().fill(p.at(side + inner, at, (line * part).max(8.), 8.), Corner::Capsule, white);
        at += 22.;
        let (l, _) = p.set(ui, &format_ms(self.time.0), 25., Weight::Semibold, 200., 1);
        p.put(ui, &l, side + inner, at, white.fade(0.72));
        let (l, _) = p.set(ui, &self.length(), 25., Weight::Semibold, 200., 1);
        p.put_end(ui, &l, side + inner + line, at, white.fade(0.72));
        at += 52. + 33.;
        for (x, size, i) in [(-132., 52., Icon::Backward), (0., 66., Icon::Play), (132., 52., Icon::Forward)] {
            ui.painter().icon(p.at(w * 0.5 + x, at, 0., 0.).min, size * p.k, i, white)
        }
        let m = p.mark_width(ui, 40.);
        let top = self.by(56., 240., 48.);
        pane(ui, side, top, m + 56., 72., 36.);
        p.mark(ui, side + 27., top + 36., 40., white);
    }

    /// A record on its way out of the sleeve, on paper in the hue of the cover.
    fn vinyl(&self, ui: &mut Ui, p: &Pen) {
        let (w, h) = self.size();
        let c = &self.colors;
        ui.painter().gradient(p.a, 0., c.paper.lerp(Color::hex(0xfffdf6), 0.35), c.paper, vec2(0.35, 1.));
        p.grain(ui, 0.085);
        let pad = 84.;
        let quote = !self.lines.is_empty();
        let z = if quote { self.by(400., 520., 330.) } else { self.by(650., 660., 480.) };
        let (size, most) = (self.by(82., 96., 62.), 2);
        let (title, th) = p.set(ui, self.title, size, Weight::ExtraBold, w - pad * 2., most);
        let foot = h - self.by(78., 210., 66.);
        let y = if quote || self.format == SQUARE { self.by(84., 230., 66.) } else {
            let tall = z + 64. + th + 16. + 46.;
            ((foot - 60. - tall) * 0.5).max(70.)
        };
        // The record lies under the sleeve, and both throw a shadow to the lower right.
        let r = z * 0.94;
        let disc = p.at(pad + z - r * 0.53, y + (z - r) * 0.5, r, r);
        ui.painter().shadow(disc.translate(vec2(14. * p.k, 26. * p.k)), Corner::Capsule, 34. * p.k, c.ink.fade(0.4));
        ui.painter().image(disc, 0., self.images[3], UV, Color::WHITE);
        let label = Rect::from_center_size(disc.center(), Vec2::splat(disc.width() * 0.35));
        p.cover(ui, label, Corner::Capsule);
        ui.painter().stroke(label, Corner::Capsule, 3. * p.k, Color::BLACK.fade(0.35));
        ui.painter().fill(Rect::from_center_size(disc.center(), Vec2::splat(disc.width() * 0.032)), Corner::Capsule, c.paper);
        let sleeve = p.at(pad, y, z, z);
        ui.painter().shadow(sleeve.translate(vec2(10. * p.k, 26. * p.k)), 6. * p.k, 46. * p.k, c.ink.fade(0.5));
        p.cover(ui, sleeve, 6. * p.k);
        // A sleeve is open on the side of the record: its edge is a thin shade.
        ui.painter().gradient(p.at(pad + z - 16., y, 16., z), 0., Color::BLACK.fade(0.), Color::BLACK.fade(0.28), vec2(1., 0.));
        ui.painter().stroke(sleeve, 6. * p.k, 1.5 * p.k, Color::WHITE.fade(0.22));

        let line = |ui: &mut Ui, y: f32| ui.painter().fill(p.at(pad, y, w - pad * 2., 2.5), 0., c.ink.fade(0.22));
        if quote {
            let from = y + z + self.by(56., 80., 44.);
            let (set, gap, _) = p.lyrics(ui, self.by(92., 100., 64.), w - pad * 2., foot - 92. - from);
            let mut at = from;
            for (l, lh) in &set {
                p.put(ui, l, pad, at, c.ink);
                at += lh + gap
            }
        } else {
            let at = y + z + self.by(64., 72., 40.);
            p.put(ui, &title, pad - 3., at, c.ink);
            let (l, _) = p.set(ui, self.artist, self.by(38., 42., 32.), Weight::Semibold, w - pad * 2., 1);
            p.put(ui, &l, pad, at + th + 12., c.accent)
        }
        line(ui, foot - 40.);
        let m = p.mark_width(ui, 42.);
        p.mark(ui, w - pad - m, foot + 8., 42., c.ink);
        let info = if quote { format!("{} — {}", self.title, self.artist) } else { [self.album.to_owned(), self.length()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("  ·  ") };
        let (l, lh) = p.set(ui, &info, 28., Weight::Semibold, w - pad * 2. - m - 40., 1);
        p.put(ui, &l, pad, foot + 8. - lh * 0.5, c.ink.fade(0.72))
    }

    /// A print for the wall, with the colors of the cover as a strip.
    fn poster(&self, ui: &mut Ui, p: &Pen) {
        let (w, h) = self.size();
        ui.painter().fill(p.a, 0., PAPER);
        p.grain(ui, 0.07);
        let pad = 78.;
        let wide = w - pad * 2.;
        let square = self.format == SQUARE;
        let quote = !self.lines.is_empty();
        let top = self.by(78., 220., 72.);
        let foot = h - self.by(74., 220., 66.);
        let five = &self.colors.five;
        let mut y;
        if quote {
            let z = self.by(250., 300., 210.);
            p.cover(ui, p.at(pad, top, z, z), 0.);
            for (n, c) in five.iter().enumerate() { ui.painter().fill(p.at(pad + z + 16., top + z / 5. * n as f32, 46., z / 5. + 1.), 0., *c) }
            let (l, _) = p.set(ui, self.title, 40., Weight::ExtraBold, wide - z - 100., 2);
            let (by, bh) = p.set(ui, self.artist, 29., Weight::Medium, wide - z - 100., 1);
            p.put(ui, &l, pad + z + 96., top - 4., INK);
            p.put(ui, &by, pad + z + 96., top + z - bh, INK.fade(0.6));
            let from = top + z + 70.;
            let (set, gap, tall) = p.lyrics(ui, self.by(94., 108., 74.), wide, foot - 96. - from);
            y = from + (foot - 96. - from - tall) * 0.5;
            for (l, lh) in &set {
                p.put(ui, l, pad - 3., y, INK);
                y += lh + gap
            }
        } else {
            let z = if square { 610. } else { wide };
            p.cover(ui, p.at(pad, top, z, z), 0.);
            if square {
                let x = pad + z + 18.;
                for (n, c) in five.iter().enumerate() { ui.painter().fill(p.at(x, top + z / 5. * n as f32, wide - z - 18., z / 5. + 1.), 0., *c) }
                y = top + z + 34.
            } else {
                for (n, c) in five.iter().enumerate() { ui.painter().fill(p.at(pad + wide / 5. * n as f32, top + z + 16., wide / 5. + 1., self.by(30., 46., 0.)), 0., *c) }
                y = top + z + 16. + self.by(30. + 26., 46. + 56., 0.)
            }
            let (l, lh) = p.set(ui, self.title, self.by(62., 104., 58.), Weight::ExtraBold, wide, if self.format == STORY { 3 } else { 1 });
            p.put(ui, &l, pad - 3., y, INK);
            y += lh + self.by(0., 14., 0.);
            let (l, _) = p.set(ui, self.artist, self.by(37., 46., 34.), Weight::Medium, wide, 1);
            p.put(ui, &l, pad, y + 2., INK.fade(0.66))
        }
        ui.painter().fill(p.at(pad, foot - 42., wide, 3.), 0., INK);
        let m = p.mark_width(ui, 42.);
        p.mark(ui, w - pad - m, foot + 6., 42., INK);
        let (l, lh) = p.set(ui, self.album, 26., Weight::Semibold, wide - m - 200., 1);
        p.put(ui, &l, pad, foot + 6. - lh * 0.5, INK);
        let x = pad + if self.album.is_empty() { 0. } else { l.size.x / p.k + 28. };
        let (l, lh) = p.set(ui, &self.length(), 26., Weight::Semibold, 160., 1);
        p.put(ui, &l, x, foot + 6. - lh * 0.5, INK.fade(0.5))
    }
}
/// The lines a title breaks into, each laid out alone, so that each can stand in the middle.
fn split(ui: &mut Ui, p: &Pen, s: &str, size: f32, w: f32) -> Vec<(std::rc::Rc<rust_glass::text::TextLayout>, f32)> {
    let whole = p.set(ui, s, size, Weight::ExtraBold, 1e5, 1);
    if whole.0.size.x / p.k <= w { return vec![whole] }
    // Two lines of about the same width look better than a long one and a word.
    let words: Vec<&str> = s.split_whitespace().collect();
    let cut = (1..words.len()).min_by(|a, b| {
        let mut widest = |n: usize| [words[..n].join(" "), words[n..].join(" ")].iter().map(|s| p.set(ui, s, size, Weight::ExtraBold, 1e5, 1).0.size.x).fold(0., f32::max);
        widest(*a).total_cmp(&widest(*b))
    });
    match cut {
        Some(n) => [words[..n].join(" "), words[n..].join(" ")].iter().map(|s| p.set(ui, s, size, Weight::ExtraBold, w, 1)).collect(),
        None => vec![p.set(ui, s, size, Weight::ExtraBold, w, 1)],
    }
}

impl Jobs {
    fn card_art(&self, t: &Track) {
        let (j, uri, url) = (self.clone(), t.uri.clone(), t.art.pick(1200));
        tokio::spawn(async move {
            let bytes = match url { Some(url) => j.api.get_public_bytes(&url).await.ok(), None => None };
            let picture = tokio::task::spawn_blocking(move || {
                let img = bytes.and_then(|b| image::load_from_memory(&b).ok());
                // A video has a wide picture. The cards want the middle of it.
                Picture::new(img.map(|i| { let z = i.width().min(i.height()); i.crop_imm((i.width() - z) / 2, (i.height() - z) / 2, z, z).resize(z.min(1200), z.min(1200), image::imageops::FilterType::Lanczos3) }))
            }).await.ok();
            j.send(Event::CardArt(uri, picture))
        });
    }
}

impl Desk {
    pub fn share_song(&mut self, t: &Track) {
        self.v.menu = None;
        self.jobs.card_art(t);
        self.ensure(&Route::Lyrics(t.uri.clone()));
        self.v.share = Some(Sheet { track: t.clone(), style: AURA, format: 0, lines: Vec::new(), words: false, art: None, busy: false })
    }
    pub fn card_art(&mut self, ctx: &mut Context, uri: &str, picture: Option<Picture>) {
        if let Some(s) = self.v.share.as_mut().filter(|s| s.track.uri == uri) {
            s.art = picture.map(|p| { let ids = p.upload(ctx); (p, ids) })
        }
        ctx.request_repaint()
    }
    pub fn card_done(&mut self, ctx: &mut Context, done: Result<&'static str, &'static str>) {
        if let Some(s) = &mut self.v.share { s.busy = false }
        match done {
            Ok(line) => ctx.toast(Some(Icon::Check), line),
            Err(why) => ctx.toast(Some(Icon::Warning), why),
        }
    }
    pub fn share_sheet(&mut self, ctx: &mut Context) {
        let Some(mut s) = self.v.share.take() else { return };
        let page = self.pages.get(&Route::Lyrics(s.track.uri.clone())).cloned();
        let sung: Vec<&str> = match page.as_deref() {
            Some(Page::Lyrics(l)) => l.lines.iter().map(|l| l.words.trim()).filter(|w| w.chars().count() > 1).collect(),
            _ => Vec::new(),
        };
        s.lines.retain(|n| *n < sung.len());
        let time = if self.audio.now_playing.as_ref().is_some_and(|t| t.uri == s.track.uri) { (self.audio.position_ms, self.audio.duration_ms.max(s.track.duration_ms)) } else { (0, s.track.duration_ms) };
        let size = vec2(800., 600f32.min(ctx.screen.height() - 40.));
        let (mut save, mut copy) = (false, false);
        let ((), close) = over(ctx, "share", size, tr("Share song"), false, |ui| {
            ui.spacing = 0.;
            let a = ui.available();
            let rail = 252f32.min(a.width() * 0.45);
            let stage = Rect { min: a.min, max: vec2(a.right() - rail - 22., a.bottom()) };
            ui.painter().fill(stage, 14., Color::black(0.3));
            let (_, w, h) = FORMATS[s.format];
            let room = stage.shrink(18.);
            let k = (room.width() / w).min(room.height() / h);
            let b = Rect::from_center_size(stage.center(), vec2(w * k, h * k));
            ui.painter().shadow(b.translate(vec2(0., 8.)), 0., 26., Color::black(0.45));
            // Its greys are its own, whatever the look of the app.
            ui.ctx.stay_dark(true);
            match card_of(&s, &sung, time) {
                Some(card) => card.draw(ui, b),
                None => { ui.painter().fill(b, 0., Color::hex(0x1b1b21)); spinner(ui, b.center(), 0.9) }
            }
            ui.ctx.stay_dark(false);

            let side = Rect { min: vec2(a.right() - rail, a.top()), max: a.max };
            ui.in_rect("rail", side, |ui| {
                ui.spacing = 0.;
                let w = ui.available_width();
                let line = format!("{} · {}", s.track.title, s.track.artist_names);
                let a = row(ui, 20.);
                text(ui, a, &line, 12., Weight::Regular, muted_color());
                ui.space(12.);
                let a = row(ui, 34.);
                ui.in_rect("format", a, |ui| ui.add(Segmented::new(&mut s.format, &FORMATS.map(|f| tr(f.0))).width(w)));
                ui.space(16.);
                let tw = (w - 30.) / 4.;
                let th = tw * 1.25;
                let a = row(ui, th + 24.);
                for (n, label) in STYLES.iter().enumerate() {
                    let b = sub(a, (tw + 10.) * n as f32, 0., tw, th);
                    let (r, h) = hit(ui, ("style", n), b, tr(label));
                    let on = s.style == n;
                    // Small ones of the cards themselves.
                    ui.ctx.stay_dark(true);
                    match card_of(&s, &sung, time) {
                        Some(card) => Card { style: n, format: 0, lines: Vec::new(), ..card }.draw(ui, b),
                        None => ui.painter().fill(b, 0., Color::hex(0x26262e)),
                    }
                    ui.ctx.stay_dark(false);
                    ui.painter().stroke(b.expand2(Vec2::splat(if on { 3. } else { 0. })), if on { 4. } else { 0. }, if on { 2. } else { 1. }, if on { text_color() } else { Color::white(0.12 + 0.25 * h) });
                    center(ui, sub(b, 0., th + 7., tw, 16.), tr(label), 11., if on { Weight::Semibold } else { Weight::Medium }, if on { text_color() } else { muted_color() });
                    if r.clicked() { s.style = n }
                }
                ui.space(14.);
                let foot = 88.;
                if !sung.is_empty() {
                    let a = row(ui, 32.);
                    let label = if s.lines.is_empty() { tr("Add lyrics").to_owned() } else { tf("Lyrics, {count} of {most}", &[("count", &s.lines.len().to_string()), ("most", &MOST_LINES.to_string())]) };
                    let lw = ui.ctx.measure(&label, 12., Weight::Semibold).x + 26.;
                    if chip(ui, "words", sub(a, 0., 0., lw, 30.), &label, 12., s.words || !s.lines.is_empty()) { s.words ^= true }
                    if !s.lines.is_empty() && chip(ui, "no-words", sub(a, lw + 8., 0., 60., 30.), tr("Clear"), 12., false) { s.lines.clear() }
                    ui.space(8.);
                    let h = ui.available_height() - foot - 10.;
                    if s.words && h > 60. {
                        let a = row(ui, h);
                        ui.painter().fill(a, 12., Color::white(0.04));
                        ui.in_rect("lines", a.shrink(6.), |ui| ScrollArea::new().id("lines").height(h - 12.).show_rows(ui, 30., sung.len(), |ui, range| {
                            ui.spacing = 0.;
                            for n in range {
                                let b = row(ui, 30.);
                                let (r, h) = hit(ui, ("line", n), b, sung[n]);
                                let on = s.lines.contains(&n);
                                ui.painter().fill(b, 7., if on { text_color().fade(0.92) } else { Color::white(0.07 * h) });
                                text(ui, sub(b, 9., 0., b.width() - 16., 30.), sung[n], 12., if on { Weight::Semibold } else { Weight::Regular }, if on { ink_color() } else { muted_color().lerp(text_color(), h) });
                                if r.clicked() {
                                    if on { s.lines.retain(|x| *x != n) } else {
                                        if s.lines.len() == MOST_LINES { s.lines.remove(0); }
                                        s.lines.push(n);
                                        s.lines.sort()
                                    }
                                }
                            }
                        }))
                    }
                }
                let b = sub(side, 0., side.height() - 80., side.width(), 36.);
                let label = if s.busy { tr("Drawing…") } else { tr("Save picture") };
                let ready = !s.busy && s.art.is_some();
                save = pill(ui, "save", b, label, Some(Icon::Download), true) && ready;
                let half = (side.width() - 8.) * 0.5;
                copy = pill(ui, "copy", sub(side, 0., side.height() - 38., half, 36.), tr("Copy"), Some(Icon::Copy), false) && ready;
                if pill(ui, "link", sub(side, half + 8., side.height() - 38., half, 36.), tr("Link"), Some(Icon::Link), false) {
                    ui.ctx.copy_text(format!("{}/track/{}", wavly_core::account::WEB, s.track.uri.rsplit(':').next().unwrap_or_default()));
                    ui.ctx.toast(Some(Icon::Copy), tr("Link copied"))
                }
            })
        });
        self.v.editing = true;
        if save || copy {
            s.busy = true;
            let j = self.jobs.clone();
            let (track, style, format) = (s.track.clone(), s.style, s.format);
            let lines: Vec<String> = s.lines.iter().map(|n| sung[*n].to_owned()).collect();
            let Some(art) = s.art.as_ref().map(|a| a.0.clone()) else { return };
            tokio::task::spawn_blocking(move || {
                let (w, h, rgba) = paint(&track, style, format, &lines, time, &art);
                let done = if copy { copy_picture(w, h, rgba) } else { save_picture(&track, style, format, w, h, rgba) };
                j.send(Event::Card(done.ok_or(if copy { tr("Couldn’t copy the picture.") } else { tr("Couldn’t save changes. Check the free space on your drive.") })))
            });
        }
        if close {
            if let Some((_, ids)) = s.art { for id in ids { ctx.remove_image(id) } }
            ctx.set_focus(None);
            self.v.editing = false
        } else {
            self.v.share = Some(s)
        }
    }

    /// Gives a playlist from here a link that everybody can open.
    pub fn publish(&mut self, ctx: &mut Context, uri: String) {
        if self.jobs.api.account.session().is_none() {
            ctx.toast(Some(Icon::User), tr("Sign in to your Wavly account first."));
            return self.go(Route::Profile(String::new()));
        }
        ctx.toast(Some(Icon::Clock), tr("Making a link…"));
        self.jobs.publish(uri)
    }
}
fn card_of<'a>(s: &'a Sheet, sung: &[&'a str], time: (u64, u64)) -> Option<Card<'a>> {
    let (picture, images) = s.art.as_ref()?;
    Some(card(&s.track, s.style, s.format, s.lines.iter().map(|n| sung[*n]).collect(), time, picture, *images))
}
fn card<'a>(t: &'a Track, style: usize, format: usize, lines: Vec<&'a str>, time: (u64, u64), p: &Picture, images: [ImageId; 5]) -> Card<'a> {
    Card { title: &t.title, artist: &t.artist_names, album: t.album.as_ref().map_or("", |a| &a.name), time, style, format, lines, colors: p.colors, art: p.art, images }
}

/// The card at its full size, without a window.
fn paint(t: &Track, style: usize, format: usize, lines: &[String], time: (u64, u64), art: &Picture) -> (u32, u32, Vec<u8>) {
    let (_, w, h) = FORMATS[format];
    let mut ctx = Context::new();
    ctx.theme.dark = true;
    fonts(&mut ctx);
    let images = art.upload(&mut ctx);
    let card = card(t, style, format, lines.iter().map(String::as_str).collect(), time, art, images);
    let rgba = rust_glass::raster::picture(&mut ctx, w as u32, h as u32, |ctx| {
        let a = ctx.screen;
        region(ctx, "card", a, |ui| card.draw(ui, a))
    });
    (w as u32, h as u32, rgba)
}
fn save_picture(t: &Track, style: usize, format: usize, w: u32, h: u32, rgba: Vec<u8>) -> Option<&'static str> {
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_raw(w, h, rgba)?.write_to(&mut png, image::ImageFormat::Png).ok()?;
    let name: String = t.title.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).take(40).collect();
    let name = name.split('-').filter(|s| !s.is_empty()).collect::<Vec<_>>().join("-");
    let file = format!("wavly-{name}-{}-{}.png", STYLES[style].to_lowercase(), FORMATS[format].0.to_lowercase());
    native::save_download(&file, png.get_ref()).map(|_| tr("Picture saved in Downloads"))
}
fn copy_picture(w: u32, h: u32, rgba: Vec<u8>) -> Option<&'static str> {
    rust_glass::app::copy_image(w, h, rgba).then(|| tr("Picture copied"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_is_drawn_without_a_window() {
        let looks = std::env::var_os("WAVLY_CARDS").map(PathBuf::from);
        // A real cover next to where the pictures go, for somebody who looks at them.
        let cover = looks.as_ref().and_then(|d| image::open(d.join("cover.jpg")).ok()).unwrap_or_else(|| {
            image::DynamicImage::ImageRgba8(image::RgbaImage::from_fn(300, 300, |x, _| if x > 200 { image::Rgba([30, 30, 34, 255]) } else { image::Rgba([200, 40, 60, 255]) }))
        });
        let art = Picture::new(Some(cover));
        if looks.is_none() {
            let [r, g, b, _] = art.colors.accent.to_array();
            assert!(r > g * 1.8 && r > b * 1.5, "{r} {g} {b}");
        }
        let words = |k: &str, or: &str| std::env::var(k).unwrap_or(or.into());
        let t = Track { uri: "wavly:track:x".into(), title: words("CARD_TITLE", "Monokrom"), artist_names: words("CARD_ARTIST", "Tulus"), album: Some(AlbumRef { name: words("CARD_ALBUM", "Monokrom"), ..Default::default() }), duration_ms: 214_000, ..Default::default() };
        let lines: Vec<String> = words("CARD_LINES", "Lembaran foto hitam putih").split('|').map(str::to_owned).collect();
        // Drawing takes seconds without optimization, so all of them only for somebody who looks.
        for (style, format, quote) in (0..24).map(|n| (n % 4, n / 4 % 3, n >= 12)).filter(|c| looks.is_some() || matches!(c, (0, 0, false) | (3, 1, true))) {
            let (w, h, rgba) = paint(&t, style, format, if quote { &lines } else { &[] }, (71_000, 214_000), &art);
            assert_eq!((w as f32, h as f32, rgba.len()), (FORMATS[format].1, FORMATS[format].2, (w * h * 4) as usize));
            let kinds: HashSet<&[u8]> = rgba.chunks_exact(4).step_by(97).collect();
            assert!(kinds.len() > 100, "something is on it");
            if let Some(dir) = &looks {
                image::RgbaImage::from_raw(w, h, rgba).unwrap().save(dir.join(format!("card-{style}-{format}-{}.png", quote as u8))).unwrap()
            }
        }
    }
}
