//! Lyrics on the card, in the column and over half of the window. How the words move is in `sung.rs`.
use super::*;
use rust_glass::{paint::Sung, widgets::scroll::{scroll_position, set_scroll_offset}};
use std::{cell::RefCell, rc::Rc};
use sung::{gap_before, leading, letters, line_end, Slide};

/// Where lyrics are drawn: a few lines on a card, a column, or half the window.
#[derive(Clone, Copy, PartialEq, Hash)]
pub enum Size {
    Card,
    Panel,
    Cinema,
}

/// What moves between frames.
#[derive(Default)]
struct Motion {
    leads: Option<usize>,
    rows: Vec<Slide>,
    /// The reader scrolled. Until this moment the lines stay where they were put.
    hands_off: f64,
}
/// How bright and how sharp a line is, by how far it is from the one that is sung.
const DIM: [f32; 4] = [0.8, 0.7, 0.58, 0.46];
/// White that waits to be sung.
const WAITS: f32 = 0.55;

impl Desk {
    pub fn verse(&mut self, ui: &mut Ui, a: Rect, song: &Track, pos: u64, at: Size) {
        let key = Route::Lyrics(song.uri.clone());
        if song.uri.starts_with("wavly:track:") {
            self.ensure(&key)
        }
        let page = self.pages.get(&key).cloned();
        let Some(Page::Lyrics(l)) = page.as_deref() else {
            if self.loading.contains_key(&key) {
                spinner(ui, a.center(), 1.);
                return;
            }
            center(ui, a, &self.no_lyrics(&song.uri), 21., Weight::Bold, text_color());
            if song.uri.starts_with("wavly:track:")
                && pill(
                    ui,
                    "retry",
                    Rect::from_center_size(a.center() + vec2(0., 54.), vec2(112., 36.)),
                    tr("Retry"),
                    Some(Icon::Repeat),
                    false,
                )
            {
                self.reload(key)
            }
            return;
        };
        if l.lines.is_empty() {
            center(ui, a, tr("Instrumental"), 22., Weight::Bold, muted_color());
            return;
        }
        let now = pos.saturating_add_signed(self.extra.offset as i64);
        let timed = l.sync_type != "UNSYNCED";
        let duration = song.duration_ms.max(l.lines.last().map_or(0, |l| l.start_ms + 1));
        let (still, plain) = (self.extra.reduce, self.extra.no_sweep || self.extra.reduce);
        let card = at == Size::Card;
        let width = a.width().min(1380.);
        let scale = [0.85, 1., 1.16][self.extra.lyric_size.min(2)];
        let size = match at {
            Size::Card => 14.5,
            Size::Panel => 21. * scale,
            // The steps of the web version, by the width of the window.
            Size::Cinema => (match ui.ctx.screen.width() { w if w < 1080. => 26., w if w < 1480. => 30., w if w < 1860. => 36., _ => 42. }) * scale,
        };
        let align = if l.is_rtl { TextAlign::Right } else { TextAlign::Left };
        let wrap = width * 0.94 - 6.;
        let style = TextStyle::new(size).weight(if card { Weight::Semibold } else { Weight::Bold }).body().wrap(wrap).align(align);
        let small = TextStyle::new(if card { 10.5 } else { (size * 0.6).max(12.) }).weight(Weight::Medium).wrap(wrap).align(align);
        let b = rect(a.center().x - width * 0.5, a.top(), width, a.height());
        ui.in_rect(("verse", &song.uri, at), b, |ui| {
            let translated = l.lines.iter().any(|l| !l.translation.is_empty());
            let id = ui.make_id(("lines", wrap.to_bits(), size.to_bits(), l.lines.len(), translated));
            let space = size * if card { 0.7 } else { 0.8 };
            let below = |ui: &mut Ui, line: &lyrics::LyricLine| (!line.translation.is_empty()).then(|| ui.layout_text(&line.translation, &small));
            let heights: Rc<Vec<f32>> = ui.ctx.try_get(id).unwrap_or_else(|| {
                let tall = |line| ui.layout_text(words_of(line), &style).size.y.max(size) + space + below(ui, line).map_or(0., |t| t.size.y + 3.);
                let v = Rc::new(l.lines.iter().map(tall).collect::<Vec<_>>());
                ui.ctx.set(id, v.clone());
                v
            });
            let motion: Rc<RefCell<Motion>> = ui.ctx.try_get(id.with("motion")).unwrap_or_default();
            ui.ctx.set(id.with("motion"), motion.clone());
            let mut m = motion.borrow_mut();
            m.rows.resize_with(l.lines.len(), Slide::default);

            // Three dots take a row of their own while nobody sings.
            let gaps: Vec<Option<(u64, u64, f32)>> = (0..l.lines.len())
                .map(|n| {
                    let (from, until) = gap_before(l, n, duration).filter(|_| timed && !card)?;
                    let open = ui.ctx.animate_bool(id.with(("gap", n)), now >= from && now + 350 < until, Tuning::new(0.45, 1.));
                    Some((from, until, open.clamp(0., 1.))).filter(|g| g.2 > 0.004)
                })
                .collect();
            let dots = size * 1.7;
            let mut tops = Vec::with_capacity(heights.len());
            let mut y = 0.;
            for (h, gap) in heights.iter().zip(&gaps) {
                y += gap.map_or(0., |g| g.2 * dots);
                tops.push(y);
                y += h
            }

            // The line that is sung rests in the upper part, with more of what comes in view.
            let leads = leading(l, now, duration).filter(|_| timed);
            let rest = b.height() * if card { 0.2 } else { 0.3 };
            let lead = if timed { rest } else { 0. };
            let tail = if timed { (b.height() - rest - heights.last().unwrap()).max(0.) } else { 0. };
            let time = ui.ctx.time;
            if ui.ctx.input.scroll.y != 0. && ui.ctx.input.pointer.is_some_and(|p| b.contains(p)) {
                m.hands_off = time + 3.2
            }
            let free = time < m.hands_off;
            let n = leads.unwrap_or(0);
            // While somebody sings, the row of dots before the line is what one looks at.
            let to = tops[n] - gaps[n].map_or(0., |g| g.2 * dots);
            if timed && !free {
                let from = scroll_position(ui, "lines").y;
                if m.leads != Some(n) || m.hands_off > 0. {
                    if m.leads.is_some() && !still {
                        for i in n.saturating_sub(20)..(n + 20).min(m.rows.len()) {
                            let behind = if to >= from { i.saturating_sub(n) } else { n.saturating_sub(i) };
                            m.rows[i].push(time, to - from, if card { 0 } else { behind })
                        }
                    }
                    m.leads = Some(n);
                    m.hands_off = 0.
                }
                set_scroll_offset(ui, "lines", vec2(0., to))
            }
            let current = playback::active_line(l, now);
            let mut busy = false;
            let mut seek = None;

            let fade = if card { b.height() * 0.17 } else { (b.height() * 0.22).min(size * 2.7) };
            let bars = std::mem::replace(&mut ui.ctx.theme.scroll_bars, false);
            ScrollArea::new().id("lines").height(b.height()).fade(fade, fade).show(ui, |ui| {
                ui.spacing = 0.;
                let area = row(ui, lead + y + tail);
                for (i, line) in l.lines.iter().enumerate() {
                    let away = m.rows[i].away(time);
                    busy |= m.rows[i].moving(time);
                    let r = sub(area, 0., lead + tops[i] + away, area.width(), heights[i]);
                    if let Some((from, until, open)) = gaps[i] {
                        busy = true;
                        let mid = vec2(b.left() + 6. + size * 0.2, r.top() - dots * open * 0.5 - space * 0.25);
                        rests(ui, mid, size, open, (now.saturating_sub(from)) as f32 / 1000., (until - from) as f32 / 1000.)
                    }
                    if !r.expand(size).intersects(&ui.clip) {
                        continue;
                    }
                    let (response, h) = hit(ui, i, r, &line.words);
                    if response.clicked() && timed {
                        seek = Some(line.start_ms)
                    }
                    let end = line_end(l, i, duration);
                    // Lit a moment early, and as long as it is sung even if the next one leads already.
                    let on = timed && (leads == Some(i) || current == Some(i) && now < end);
                    let lit = ui.ctx.animate_bool(id.with(("lit", i)), on, Tuning::new(if on { 0.5 } else { 0.7 }, 1.)).clamp(0., 1.);
                    let steps = i.abs_diff(n);
                    let (mut dim, mut blur) = match () {
                        _ if !timed => (1., 0.),
                        _ if card => (if i < n { 0.32 } else { 0.42 }, 0.),
                        _ if free || h > 0.5 => (0.8 * WAITS, 0.),
                        _ if steps == 0 => (WAITS, 0.),
                        _ => (DIM[steps.min(4) - 1] * WAITS, if i < n { [0.035, 0.07][(steps > 1) as usize] } else { [0.02, 0.028, 0.05, 0.07][steps.min(4) - 1] }),
                    };
                    if i == n + 1 {
                        // It clears up in the two seconds before it is sung.
                        blur *= (line.start_ms.saturating_sub(now) as f32 / 2000.).min(1.)
                    }
                    dim = ui.ctx.animate(id.with(("dim", i)), dim, Tuning::new(0.6, 1.));
                    blur = ui.ctx.animate(id.with(("blur", i)), blur, Tuning::new(0.6, 1.)).max(0.) * (1. - lit);

                    let layout = ui.layout_text(words_of(line), &style);
                    let second = below(ui, line);
                    let tall = layout.size.y + second.as_ref().map_or(0., |t| t.size.y + 3.);
                    let edge = if l.is_rtl { b.right() - 8. } else { b.left() + 6. };
                    let left = |w: f32| if l.is_rtl { edge - w } else { edge };
                    let place = vec2(left(layout.size.x), r.top() + (heights[i] - tall) * 0.5);
                    let origin = vec2(edge, place.y + tall * 0.5);
                    let small_scale = if card { 0.985 } else { 0.98 };
                    let grown = if still || !timed { 1. } else { small_scale + (1. - small_scale) * lit };
                    let bright = |a: f32| text_color().fade(a);
                    let full = dim + (1. - dim) * lit;
                    // Word by word, if the source tells. The card only shows which line it is.
                    if !card && !plain && lit > 0.003 && !line.syllables.is_empty() {
                        let x = |byte: usize| layout.caret(byte.min(line.words.len())).0;
                        let look = letters(line, end, now, size, lit, x);
                        ui.painter().text_sung(place, &layout, [bright(dim), bright(full)], grown, origin, blur * size, look);
                        busy |= now < end + 2000
                    } else {
                        ui.painter().text_sung(place, &layout, [bright(full); 2], grown, origin, blur * size, |_| Sung::REST)
                    }
                    if let Some(t) = second {
                        let at = vec2(left(t.size.x), place.y + layout.size.y + 3.);
                        ui.painter().text_sung(at, &t, [bright(full * 0.72); 2], grown, origin, blur * size, |_| Sung::REST)
                    }
                }
            });
            ui.ctx.theme.scroll_bars = bars;
            if let Some(ms) = seek {
                m.hands_off = 0.;
                self.seek_active(ms.saturating_add_signed(-(self.extra.offset as i64)))
            }
            if free {
                // A press on a line has just ended the wait, and a negative time would panic.
                ui.ctx.request_repaint_after(Duration::from_secs_f64((m.hands_off - time).max(0.)))
            }
            if m.rows.iter().any(|r| r.moving(time)) || busy && self.audio.is_playing() {
                ui.ctx.request_repaint_after(Duration::from_millis(if self.extra.eco { 33 } else { 16 }))
            }
        });
    }
}
fn words_of(line: &lyrics::LyricLine) -> &str {
    if line.words.trim().is_empty() { "♪" } else { &line.words }
}
/// Three dots that breathe while the music plays without words, and light up one by one.
fn rests(ui: &mut Ui, mid: Vec2, size: f32, open: f32, t: f32, long: f32) {
    let breath = 0.985 - 0.135 * (std::f32::consts::PI * t / 4.).cos();
    let scale = breath * open;
    for n in 0..3 {
        let part = (long - 0.35).max(0.1) / 3.;
        let light = 0.25 + 0.75 * ((t - part * n as f32) / part).clamp(0., 1.);
        let at = mid + vec2(size * 0.56 * n as f32 * scale, 0.);
        ui.painter().fill(Rect::from_center_size(at, Vec2::splat(size * 0.4 * scale)), Corner::Capsule, text_color().fade(light * open))
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn render_lyric_progress() {
    struct Demo;
    impl App for Demo {
        fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
            let a = ctx.screen;
            ctx.background().fill(a, 0., Color::hex(0x191927));
            region(ctx, "words", a, |ui| {
                let syllables = vec![lyrics::Syllable { start: 0, start_ms: 0, end_ms: Some(900) }];
                let line = lyrics::LyricLine { words: "Wavly".into(), syllables, ..Default::default() };
                let layout = ui.layout_text(&line.words, &TextStyle::new(44.).weight(Weight::Bold));
                for (i, ms) in [0, 320, 620, 900].into_iter().enumerate() {
                    let p = vec2(236., 92. + 65. * i as f32);
                    let look = letters(&line, 1000, ms, 44., 1., |b| layout.caret(b).0);
                    ui.painter().text_sung(p - layout.size * 0.5, &layout, [text_color().fade(0.3), Color::WHITE], 1., p, 0., look);
                }
            });
        }
    }
    let mut host = rust_glass::headless::Headless::new(472, 340, 1.).unwrap();
    host.settle(&mut Demo, 0.5);
    let frame = host.pixels();
    if let Some(path) = std::env::var_os("WAVLY_TEST_PREVIEW") {
        image::save_buffer(path, &frame, 472, 340, image::ColorType::Rgba8).unwrap();
    }
    let light = |y: usize| {
        frame[472 * 4 * y..472 * 4 * (y + 60)]
            .chunks_exact(4)
            .map(|p| p[0] as u64)
            .sum::<u64>()
    };
    assert!(light(62) < light(127) && light(127) < light(192) && light(192) < light(257));
}

/// A line that is far away is reached by scrolling, which holds the lines still for a while. The
/// press on it ends that in the middle of the frame.
#[tokio::test]
#[ignore = "opens the data of Wavly and asks the network"]
async fn a_press_after_scrolling_jumps_to_the_line() {
    let own = tempfile::tempdir().unwrap();
    let library = wavly_core::library::Library::open(&own.path().join("library.json"), None);
    let mut d = Desk::new(ApiClient::with_library(Arc::new(library)));
    let song = Track { uri: "wavly:track:jump".into(), duration_ms: 300_000, ..Default::default() };
    let line = |n: u64| lyrics::LyricLine { start_ms: n * 5000, words: format!("Line {n}"), ..Default::default() };
    let words = lyrics::Lyrics { sync_type: "LINE_SYNCED".into(), lines: (0..60).map(line).collect(), ..Default::default() };
    d.pages.insert(Route::Lyrics(song.uri.clone()), Arc::new(Page::Lyrics(words)));
    for (size, at) in [(Size::Card, "card"), (Size::Panel, "panel"), (Size::Cinema, "cinema")] {
        use rust_glass::input::Event as E;
        let mut ctx = Context::new();
        fonts(&mut ctx);
        let mid = vec2(120., 250.);
        let mut time = 1.;
        let mut frame = |events: &[E]| {
            time += 1. / 60.;
            ctx.begin_frame(vec2(1280., 500.), 1., time, events);
            region(&mut ctx, "words", rect(0., 0., 600., 500.), |ui| d.verse(ui, rect(0., 0., 600., 500.), &song, 1000, size));
            ctx.end_frame();
            ctx.repaint_deadline().is_some_and(|at| at <= time)
        };
        for events in [vec![], vec![E::PointerMoved(mid)], vec![E::Scroll(vec2(0., -900.))]] { frame(&events); }
        for _ in 0..40 { frame(&[]); }
        frame(&[E::PointerDown]);
        assert!(frame(&[E::PointerUp]), "{at}: the next frame follows the song again");
    }
}
