use super::*;
use std::hash::Hash;
// Fallbacks of the theme. Read the colors through the functions below.
const WHITE: Color = Color::hex(0xf5f5f9);
const MUTED: Color = Color::hex(0xa9a9b8);
const FAINT: Color = Color::hex(0x85859a);
pub const ACCENT: Color = Color::hex(0xfa2d55);
const INK: Color = Color::hex(0x0b0b0f);
pub const UV: Rect = rect(0., 0., 1., 1.);
pub fn accent_color() -> Color {
    css::active().accent.unwrap_or(ACCENT)
}
pub fn text_color() -> Color {
    css::active().text.unwrap_or(WHITE)
}
pub fn muted_color() -> Color {
    css::active().muted.unwrap_or(MUTED)
}
pub fn faint_color() -> Color {
    css::active().faint.unwrap_or(FAINT)
}
pub fn ink_color() -> Color {
    css::active().ink.unwrap_or(INK)
}
/// Sizes and glass of the layout, in points. The lab build changes them while the app runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Blur radius of glass.
    pub blur: f32,
    /// How milky glass is, from 0 to 1.
    pub tint: f32,
    /// Brightest the artwork behind text may get, from 0 to 255. 54 keeps grey text at 4.5:1,
    /// also on a tile.
    pub light: f32,
    /// Height of a track row.
    pub row: f32,
    /// Width of a cover in a shelf.
    pub card: f32,
}
impl Default for Look {
    fn default() -> Self {
        Self { blur: 28., tint: 0.22, light: 54., row: 52., card: 132. }
    }
}
impl Look {
    pub fn apply(&self, ctx: &mut Context) {
        ctx.theme.thick.blur = self.blur;
        ctx.theme.regular.blur = self.blur * 0.75;
        ctx.theme.glass_tint = self.tint;
    }
}
/// The two typefaces of Wavly: DM Sans to read, Plus Jakarta Sans for titles.
pub fn fonts(ctx: &mut Context) {
    for font in [
        &include_bytes!("../../../assets/fonts/DMSans-Regular.ttf")[..],
        include_bytes!("../../../assets/fonts/DMSans-Medium.ttf"),
        include_bytes!("../../../assets/fonts/DMSans-SemiBold.ttf"),
        include_bytes!("../../../assets/fonts/DMSans-Bold.ttf"),
        include_bytes!("../../../assets/fonts/PlusJakartaSans-Bold.ttf"),
        include_bytes!("../../../assets/fonts/PlusJakartaSans-ExtraBold.ttf"),
    ] {
        ctx.text.add_font(font.to_vec())
    }
    ctx.text.sans = "DM Sans".into();
    ctx.text.titles = Some("Plus Jakarta Sans".into())
}
pub fn glow(ctx: &mut Context) -> ImageId {
    let mut pixels = Vec::with_capacity(256 * 256 * 4);
    for i in 0..65536 {
        let x = (i % 256) as f32 / 127.5 - 1.;
        let y = (i / 256) as f32 / 127.5 - 1.;
        let a = (1. - x * x - y * y).max(0.).powi(3);
        pixels.extend_from_slice(&[255, 255, 255, (255. * a) as u8])
    }
    ctx.add_image(256, 256, pixels)
}
pub fn background(ctx: &mut Context, g: ImageId, color: u32) {
    background_bleed(ctx, g, color, 0.);
}
pub fn background_bleed(ctx: &mut Context, g: ImageId, color: u32, bleed: f32) {
    let s = ctx.screen;
    let (w, h) = (s.width(), s.height());
    let (hue, sat, _) = Color::hex(color).to_hsv();
    let c = Color::from_hsv(hue, sat.max(0.52), 0.84);
    let theme = css::active();
    let top = theme.bg_top.unwrap_or(Color::hex(0x211c38));
    let bottom = theme.bg_bottom.unwrap_or(Color::hex(0x090911));
    let glow_col = theme.bg_glow.unwrap_or_else(|| c.fade(0.46));
    let mut p = ctx.background();
    p.gradient(s.expand(bleed), 0., top, bottom, vec2(0.25, 1.));
    if glow_col.a > 0.001 {
        p.image(
            Rect::from_center_size(vec2(w * 0.68, h * 0.04), vec2(w * 1.7, h * 1.6)),
            0.,
            g,
            UV,
            glow_col,
        );
    }
}
pub fn welcome_panel(id: impl Hash, screen: Rect, t: f32, offset: f32) -> Panel {
    let area = Rect::from_center_size(
        screen.center() + vec2(0., offset + 15. * (1. - t)),
        vec2(534., 422.),
    );
    Panel::new(id, area).corner(36.).padding(29.).presence(t)
}

pub fn welcome_header(ui: &mut Ui, title: &str, subtitle: &str, t: f32, busy: bool) {
    let a = ui.available();
    let w = a.width();
    let area = sub(a, 0., 0., w, 58.);
    let time = (ui.ctx.time % 3600.) as f32;
    let moving = !ui.ctx.theme.reduce_motion;
    if moving && ui.ctx.input.focused {
        ui.ctx.request_repaint_after(Duration::from_millis(if ui.ctx.quality == Quality::Low {
            66
        } else {
            33
        }));
    }
    let mut p = ui.painter();
    for i in -19i32..=19 {
        let n = i.abs() as f32;
        let (x, width, height, alpha) = if n <= 2. {
            (i as f32 * 11., 7.8, [58., 39., 20.][n as usize], 1.)
        } else {
            // Stagger the peaks on each side without moving the five-bar mark.
            let level = if moving {
                let phase = time * 6. + i as f32 * 0.18;
                let wave = (phase - n * 0.72).sin();
                let beat = (phase * 1.91 + n * 1.53).sin();
                (0.53 + 0.29 * wave + 0.18 * beat).powi(2)
            } else {
                (n * 0.74).sin().powi(2) * 0.68
            };
            (
                i.signum() as f32 * (24. + 10. * n),
                4.,
                (5. + level * if busy { 35. } else { 29. }) * (0.25 + 0.75 * t),
                (20. - n) * (0.026 + 0.015 * level),
            )
        };
        let bar = Rect::from_center_size(
            area.center() + vec2(x, 0.),
            vec2(width, height),
        );
        p.gradient(
            bar,
            Corner::Capsule,
            Color::hex(0xff8fa8).fade(alpha),
            Color::hex(0x7c3aed).fade(alpha),
            vec2(0.2, 1.),
        );
    }
    drop(p);
    center(ui, sub(a, 0., 66., w, 38.), title, 30., Weight::Bold, text_color());
    center(ui, sub(a, 0., 105., w, 24.), subtitle, 13., Weight::Medium, muted_color());
}

pub fn row(ui: &mut Ui, h: f32) -> Rect {
    ui.allocate(vec2(ui.available_width(), h))
}
pub fn sub(a: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect {
    rect(a.left() + x, a.top() + y, w, h)
}
pub fn text(ui: &mut Ui, a: Rect, s: &str, size: f32, weight: Weight, c: Color) {
    draw_text(ui, a, s, size, weight, c, false)
}
pub fn center(ui: &mut Ui, a: Rect, s: &str, size: f32, weight: Weight, c: Color) {
    draw_text(ui, a, s, size, weight, c, true)
}
fn draw_text(ui: &mut Ui, a: Rect, s: &str, size: f32, weight: Weight, c: Color, mid: bool) {
    if s.is_empty() || a.width() < 4. || !a.intersects(&ui.clip) {
        return;
    }
    let style = TextStyle::new(size).weight(weight);
    let s = s.lines().next().unwrap_or("");
    let mut l = ui.layout_text(s, &style);
    if l.size.x > a.width() + 0.05 {
        let id = Id::new(("fit", s, size.to_bits(), weight, a.width().to_bits()));
        let short = ui
            .ctx
            .try_get::<std::rc::Rc<String>>(id)
            .unwrap_or_else(|| {
                let (mut low, mut high) = (0, s.chars().count());
                while low < high {
                    let n = (low + high).div_ceil(2);
                    let t = format!("{}…", s.chars().take(n).collect::<String>());
                    if ui.layout_text(&t, &style).size.x <= a.width().floor() {
                        low = n
                    } else {
                        high = n - 1
                    }
                }
                let t = std::rc::Rc::new(format!("{}…", s.chars().take(low).collect::<String>()));
                ui.ctx.set(id, t.clone());
                t
            });
        l = ui.layout_text(&short, &style)
    }
    let x = if mid {
        a.center().x - l.size.x * 0.5
    } else {
        a.left()
    };
    ui.painter().text(
        vec2(x.round(), (a.center().y - l.size.y * 0.5).round()),
        &l,
        c,
    )
}
/// Draws clickable text that highlights and underlines on hover.
pub fn link_text_ex(
    ui: &mut Ui,
    key: impl Hash,
    a: Rect,
    label: &str,
    size: f32,
    weight: Weight,
    base: Color,
) -> (bool, bool) {
    if label.is_empty() || a.width() < 2. {
        return (false, false);
    }
    let w = ui.ctx.measure(label, size, weight).x.min(a.width());
    if w < 2. {
        return (false, false);
    }
    let b = rect(a.left(), a.top(), w, a.height());
    let (r, h) = hit(ui, key, b, label);
    let accent = accent_color();
    let c = base.lerp(accent, h);
    draw_text(ui, b, label, size, weight, c, false);
    if h > 0.01 {
        let y = a.center().y + size * 0.52 + 1.;
        ui.painter().line(
            vec2(b.left(), y),
            vec2(b.right(), y),
            1.25,
            accent.fade(h.min(1.)),
        );
    }
    (r.clicked(), r.secondary_clicked)
}

pub struct ArtistHit {
    pub artist: ArtistRef,
    pub secondary: bool,
}

/// Renders a comma-separated artist line with individual hoverable links.
/// Returns the activated artist and whether it was a secondary (right) click.
pub fn artist_links(
    ui: &mut Ui,
    id: Id,
    a: Rect,
    artists: &[ArtistRef],
    fallback: &str,
    size: f32,
    weight: Weight,
    base: Color,
    targets: &mut Vec<(Rect, ArtistRef)>,
) -> Option<ArtistHit> {
    if artists.is_empty() {
        text(ui, a, i18n::label(fallback), size, weight, base);
        return None;
    }
    let mut clicked = None;
    let mut x = a.left();
    let style = TextStyle::new(size).weight(weight);
    let sep_w = ui.ctx.measure(", ", size, weight).x;
    for (i, ar) in artists.iter().enumerate() {
        if i > 0 {
            if a.right() - x < sep_w + 2. {
                break;
            }
            let l = ui.layout_text(", ", &style);
            let y = (a.center().y - l.size.y * 0.5).round();
            ui.painter().text(vec2(x.round(), y), &l, base);
            x += sep_w;
        }
        let max_w = a.right() - x;
        if max_w < 2. {
            break;
        }
        let w = ui.ctx.measure(&ar.name, size, weight).x;
        let b = rect(x, a.top(), w.min(max_w), a.height());
        let clickable = ar.uri.starts_with("wavly:") && !local_files::is_local_uri(&ar.uri);
        if clickable {
            targets.push((b, ar.clone()));
            let (left, right) =
                link_text_ex(ui, id.with(("artist", i)), b, &ar.name, size, weight, base);
            if left || right {
                clicked = Some(ArtistHit {
                    artist: ar.clone(),
                    secondary: right,
                });
            }
        } else {
            draw_text(ui, b, &ar.name, size, weight, base, false);
        }
        x += w;
        if w > max_w + 0.5 {
            break;
        }
    }
    clicked
}

/// Draws the explicit-content badge at the start of `a` and returns the
/// horizontal offset for the following text.
pub fn explicit_badge(ui: &mut Ui, a: Rect) -> f32 {
    let badge = rect(a.left(), a.center().y - 9., 19., 18.);
    ui.painter().fill(badge, 5.5, Color::white(0.26));
    center(ui, badge, "E", 12.5, Weight::Bold, text_color());
    24.
}

pub fn heading(ui: &mut Ui, s: &str) {
    let a = row(ui, 35.);
    text(ui, a, s, 22., Weight::Bold, text_color())
}
pub fn para(ui: &mut Ui, s: &str) {
    if !s.is_empty() {
        ui.styled_text(s, TextStyle::new(13.).wrap(ui.available_width()), muted_color());
    }
}
pub fn hit(ui: &mut Ui, key: impl Hash, a: Rect, label: &str) -> (Response, f32) {
    let id = ui.make_id(key);
    let r = ui.interact(id, a, Sense::Click);
    if r.hovered {
        ui.ctx.cursor = rust_glass::context::Cursor::Pointer
    }
    ui.ctx.focusable(id);
    if let Some(n) = ui.access(id, rust_glass::accessibility::Role::Button, a) {
        n.label(label);
    }
    let t = ui
        .ctx
        .animate_bool(id.with("hover"), r.hovered, Tuning::SNAP);
    ui.focus_ring(id, a, 12.);
    (r, t)
}
pub fn press(ui: &mut Ui, r: &Response) -> f32 {
    ui.ctx
        .animate_bool(r.id.with("down"), r.held, Tuning::PRESS)
}
pub fn surface(ui: &mut Ui, a: Rect, r: f32, t: f32) {
    let theme = css::active();
    let op = theme.surface_opacity.unwrap_or(1.0);
    let top = theme
        .surface_bg
        .unwrap_or_else(|| Color::white(0.105 + t * 0.082))
        .fade(op);
    let bottom = theme
        .surface_bg_bottom
        .or(theme.surface_bg)
        .unwrap_or_else(|| Color::white(0.05 + t * 0.07))
        .fade(op);
    let border = theme
        .surface_border
        .unwrap_or_else(|| Color::white(0.105 + t * 0.10))
        .fade(op);
    let mut p = ui.painter();
    p.gradient(a, r, top, bottom, vec2(0.4, 1.));
    p.stroke(a, r, 1., border)
}
pub fn icon(ui: &mut Ui, key: impl Hash, a: Rect, i: Icon, label: &str, on: bool) -> bool {
    let (r, h) = hit(ui, key, a, label);
    let d = press(ui, &r);
    let t = ui.ctx.animate_bool(r.id.with("on"), on, Tuning::SMOOTH);
    let b = a.shrink(d * 2.);
    let acc = accent_color();
    let txt = text_color();
    let mut muted = muted_color();
    let theme = css::active();
    if let Some(c) = theme.icon_color {
        muted = c;
    }
    let c = acc;
    let mode = matches!(i, Icon::Shuffle | Icon::Repeat | Icon::RepeatOne);
    let mut p = ui.painter();
    if mode {
        p.gradient(
            b,
            Corner::Capsule,
            txt.fade(h * 0.13 + t * 0.13),
            acc.fade(h * 0.08 + t * 0.075),
            vec2(0.16, 1.),
        );
        p.stroke(b, Corner::Capsule, 1., acc.fade(t * 0.26));
    } else if let Some(hbg) = theme.icon_hover_bg {
        p.fill(b, Corner::Capsule, hbg.fade((h * 0.6 + t * 0.55).min(1.0)));
    } else {
        p.fill(b, Corner::Capsule, Color::white(h * 0.115 + t * 0.065));
    }
    let side = a.width().min(a.height());
    let size = match i {
        Icon::TrackDetails
        | Icon::Lyrics
        | Icon::MusicQueue
        | Icon::Connect
        | Icon::ArrowsOut
        | Icon::ArrowsIn => {
            if a.width() >= 37. {
                22.
            } else {
                20.
            }
        }
        Icon::Volume | Icon::VolumeLow | Icon::VolumeX => 22.,
        _ if mode => side.min(40.) * 0.63,
        _ => side * 0.56,
    };
    p.icon(a.center(), size, i, muted.lerp(txt, h).lerp(c, t));
    if r.hovered && !label.is_empty() {
        tooltip(ui.ctx, r.id, r.rect, label)
    }
    r.clicked()
}
pub fn play(ui: &mut Ui, key: impl Hash, a: Rect, on: bool, loading: bool) -> bool {
    let (r, h) = hit(ui, key, a, if on { tr("Pause") } else { tr("Play") });
    let d = press(ui, &r);
    let t = ui.ctx.animate_bool(r.id.with("play"), on, Tuning::PRESS);
    let b = a.expand(1.45 * h - 2.8 * d);
    let theme = css::active();
    let op = theme.button_opacity.unwrap_or(1.0);
    let top = theme
        .play_bg
        .or(theme.button_active_bg)
        .unwrap_or_else(text_color)
        .fade(op);
    let bottom = theme
        .play_bg_bottom
        .or(theme.play_bg)
        .or(theme.button_active_bg_bottom)
        .or(theme.button_active_bg)
        .unwrap_or_else(text_color)
        .fade(op);
    let fg = theme
        .play_color
        .or(theme.button_active_color)
        .unwrap_or_else(ink_color)
        .fade(op);
    let mut p = ui.painter();
    p.shadow(b, Corner::Capsule, 12., Color::black(0.28 * op));
    p.gradient(b, Corner::Capsule, top, bottom, vec2(0.25, 1.));
    if !loading {
        for (i, k) in [(Icon::Pause, t), (Icon::Play, 1. - t)] {
            if k > 0.01 {
                p.icon(
                    a.center(),
                    b.width() * 0.55 * (0.6 + k * 0.4),
                    i,
                    fg.fade(k.min(1.)),
                )
            }
        }
    } else {
        ui.in_rect(r.id.with("wait"), a.shrink(a.width() * 0.24), |ui| {
            ui.add(Spinner::new().size(a.width() * 0.52).color(fg));
        });
    }
    r.clicked()
}
pub fn pill(ui: &mut Ui, key: impl Hash, a: Rect, s: &str, i: Option<Icon>, on: bool) -> bool {
    let (r, h) = hit(ui, key, a, s);
    let d = press(ui, &r);
    let t = ui.ctx.animate_bool(r.id.with("sel"), on, Tuning::SNAP);
    let b = a.shrink(1.7 * d - 0.7 * h);
    let theme = css::active();
    let op = theme.button_opacity.unwrap_or(1.0);
    let fg_normal = theme.button_color.unwrap_or_else(text_color);
    let fg_active = theme.button_active_color.unwrap_or_else(ink_color);
    let c = fg_normal.lerp(fg_active, t).fade(op);
    let base_top = theme
        .button_bg
        .unwrap_or_else(|| Color::white(0.13 + h * 0.1));
    let base_bottom = theme
        .button_bg_bottom
        .or(theme.button_bg)
        .unwrap_or_else(|| Color::white(0.065 + h * 0.08));
    let (norm_top, norm_bottom) = if let Some(hov) = theme.button_hover_bg {
        (base_top.lerp(hov, h), base_bottom.lerp(hov, h))
    } else if theme.button_bg.is_some() {
        (
            base_top.lerp(Color::white(base_top.a), h * 0.18),
            base_bottom.lerp(Color::white(base_bottom.a), h * 0.18),
        )
    } else {
        (base_top, base_bottom)
    };
    let act_top = theme.button_active_bg.unwrap_or_else(text_color);
    let act_bottom = theme
        .button_active_bg_bottom
        .or(theme.button_active_bg)
        .unwrap_or(Color::hex(0xc22a78));
    let border = theme
        .button_border
        .unwrap_or_else(|| Color::white(0.13 + h * 0.09))
        .fade(op);
    let mut p = ui.painter();
    p.gradient(
        b,
        Corner::Capsule,
        norm_top.lerp(act_top, t).fade(op),
        norm_bottom.lerp(act_bottom, t).fade(op),
        vec2(0.1, 1.),
    );
    p.stroke(b, Corner::Capsule, 1., border);
    let mut label = b.shrink2(vec2(8., 0.));
    if let Some(i) = i {
        let width = ui
            .ctx
            .measure(s, 13., Weight::Semibold)
            .x
            .min(b.width() - 43.);
        ui.painter().icon(
            vec2(b.center().x - width * 0.5 - 5., b.center().y),
            18.,
            i,
            c,
        );
        label.min.x += 23.;
    }
    center(ui, label, s, 13., Weight::Semibold, c);
    r.clicked()
}
pub fn action(ui: &mut Ui, label: &str, i: Icon, primary: bool) -> bool {
    let w = ui.ctx.measure(label, 13., Weight::Semibold).x + 51.;
    let a = ui.allocate(vec2(w, 36.));
    pill(ui, label, a, label, Some(i), primary)
}
/// Right-aligned text, for columns of numbers.
pub fn right(ui: &mut Ui, a: Rect, s: &str, size: f32, weight: Weight, c: Color) {
    let w = ui.ctx.measure(s, size, weight).x.min(a.width());
    text(ui, rect(a.right() - w - 0.5, a.top(), w + 1., a.height()), s, size, weight, c)
}

/// The five bars of the logo mark the current track; they move while it plays.
pub fn bars(ui: &mut Ui, mid: Vec2, size: f32, playing: bool) {
    // Low quality is the energy saver.
    let moving = playing && !ui.ctx.theme.reduce_motion && ui.ctx.quality != Quality::Low;
    if moving {
        ui.ctx.request_repaint_after(Duration::from_millis(66));
    }
    let time = (ui.ctx.time % 3600.) as f32;
    let mut p = ui.painter();
    for (i, rest) in [0.35, 0.73, 1., 0.62, 0.34].into_iter().enumerate() {
        let k = if moving { rest * (0.62 + 0.38 * (time * 5.2 + i as f32 * 1.7).sin()) } else { rest * 0.8 };
        let b = Rect::from_center_size(mid + vec2((i as f32 - 2.) * size * 0.2, 0.), vec2(size * 0.12, size * k));
        p.fill(b, Corner::Capsule, accent_color());
    }
}

/// A centered message with its action right below it.
pub fn state(ui: &mut Ui, i: Icon, title: &str, detail: &str, action: Option<(&str, Icon)>) -> bool {
    let l = ui.layout_text(detail, &TextStyle::new(13.).wrap(ui.available_width()).align(TextAlign::Center));
    // What the detail needs beyond its one line, in a narrow page.
    let more = (l.size.y - 24.).max(0.);
    let a = row(ui, more + if action.is_some() { 226. } else { 164. });
    ui.painter().icon(vec2(a.center().x, a.top() + 56.), 34., i, muted_color());
    center(ui, sub(a, 0., 86., a.width(), 28.), title, 18., Weight::Semibold, text_color());
    ui.painter().text(vec2(a.left(), (a.top() + 126. - (l.size.y - more) * 0.5).round()), &l, muted_color());
    action.is_some_and(|(label, i)| {
        let w = ui.ctx.measure(label, 13., Weight::Semibold).x + 58.;
        pill(ui, label, Rect::from_center_size(vec2(a.center().x, a.top() + 176. + more), vec2(w, 38.)), label, Some(i), true)
    })
}

/// Placeholder in the shape of a page that is on its way.
/// Rectangles of a grid with `n` cells. Those out of view are left out.
pub fn cells(ui: &mut Ui, n: usize, cols: usize, gap: Vec2, h: f32) -> Vec<(usize, Rect)> {
    let lines = n.div_ceil(cols);
    let a = row(ui, (lines as f32 * (h + gap.y) - gap.y).max(0.));
    let w = (a.width() + gap.x) / cols as f32 - gap.x;
    let line = |y: f32| ((y - a.top()) / (h + gap.y)).max(0.);
    let (first, last) = (line(ui.clip.top()).floor() as usize, line(ui.clip.bottom()).ceil() as usize);
    (first * cols..(last * cols).min(n))
        .map(|i| (i, sub(a, (i % cols) as f32 * (w + gap.x), (i / cols) as f32 * (h + gap.y), w, h)))
        .filter(|(_, b)| b.intersects(&ui.clip))
        .collect()
}

/// Where items of these widths go in lines no wider than `w`: x, and the number of the line.
pub fn flow(widths: &[f32], gap: f32, w: f32) -> Vec<(f32, usize)> {
    let (mut x, mut line) = (0., 0);
    let mut out = Vec::with_capacity(widths.len());
    for a in widths {
        if x > 0. && x + a > w + 0.5 {
            (x, line) = (0., line + 1)
        }
        out.push((x, line));
        x += a + gap
    }
    out
}

/// Wrapped text, cut to `lines`.
pub fn clamp(ui: &mut Ui, s: &str, size: f32, weight: Weight, w: f32, lines: usize) -> std::rc::Rc<rust_glass::text::TextLayout> {
    let style = TextStyle::new(size).weight(weight).wrap(w);
    let whole = ui.layout_text(s, &style);
    let max = ui.layout_text("A", &style).size.y * (lines as f32 + 0.5);
    if whole.size.y <= max {
        return whole;
    }
    let (mut low, mut high) = (0, s.chars().count());
    while low < high {
        let n = (low + high).div_ceil(2);
        if ui.layout_text(&ellipsize(s, n), &style).size.y <= max { low = n } else { high = n - 1 }
    }
    ui.layout_text(&ellipsize(s, low), &style)
}

/// A message that is alone on its page does not stick to the top edge.
pub fn lower(ui: &mut Ui) {
    let h = ui.ctx.screen.height();
    ui.space((h * 0.16 / 4.).round() * 4.)
}

pub fn page_title(ui: &mut Ui, s: &str) {
    let a = row(ui, 44.);
    text(ui, a, s, 30., Weight::ExtraBold, text_color())
}

pub fn section_title(ui: &mut Ui, s: &str) {
    let a = row(ui, 30.);
    text(ui, a, s, 17.5, Weight::Bold, text_color())
}

/// A button of a page head: `strong` ones are filled with the accent. Returns its width too.
pub fn slab(ui: &mut Ui, key: impl Hash, at: Vec2, i: Icon, s: &str, strong: bool) -> (bool, f32) {
    let a = rect(at.x, at.y, ui.ctx.measure(s, 13., Weight::Semibold).x + 50., 36.);
    (slab_in(ui, key, a, i, s, strong), a.width())
}
/// The same as large as `a`. One that is about square has only its icon, and the words as a tooltip.
pub fn slab_in(ui: &mut Ui, key: impl Hash, a: Rect, i: Icon, s: &str, strong: bool) -> bool {
    let words = a.width() > a.height() + 8.;
    let (r, h) = hit(ui, key, a, s);
    let d = press(ui, &r);
    let b = a.shrink(d);
    let theme = css::active();
    let ink = if strong { theme.button_active_color.unwrap_or(Color::WHITE) } else { text_color() };
    let mut p = ui.painter();
    if strong {
        p.fill(b, 10., accent_color().lerp(Color::hex(0xff7a96), 0.18 * h))
    } else {
        p.fill(b, 10., Color::white(0.05 + 0.055 * h));
        p.stroke(b, 10., 1., Color::white(0.08))
    }
    p.icon(vec2(if words { b.left() + 21. } else { b.center().x }, b.center().y), 16., i, ink);
    drop(p);
    if words {
        text(ui, sub(b, 35., 0., b.width() - 40., b.height()), s, 13., Weight::Semibold, ink)
    } else if r.hovered {
        tooltip(ui.ctx, r.id, a, s)
    }
    r.clicked()
}

/// A small choice in a line of choices. The chosen one is filled.
pub fn chip(ui: &mut Ui, key: impl Hash, a: Rect, s: &str, size: f32, on: bool) -> bool {
    let (r, h) = hit(ui, key, a, s);
    let d = press(ui, &r);
    let t = ui.ctx.animate_bool(r.id.with("sel"), on, Tuning::SNAP);
    ui.painter().fill(a.shrink(d), Corner::Capsule, Color::white(0.09 + 0.07 * h).lerp(text_color(), t));
    center(ui, a, s, size, Weight::Semibold, text_color().lerp(ink_color(), t));
    r.clicked()
}

/// A tooltip to the right of `a`. Above it would cover the neighbor in the rail.
pub fn beside(ui: &mut Ui, id: Id, a: Rect, label: &str) {
    let half = (ui.ctx.measure(label, 12., Weight::Medium).x + 22.) * 0.5;
    let mid = vec2(a.right() + 12. + half, a.center().y + 22.);
    tooltip(ui.ctx, id, Rect::from_center_size(mid, Vec2::ZERO), label)
}

/// The icon where a cover is missing. On the gradient of Liked Songs it is light in every look,
/// which a pure white would not be: light looks turn greys over.
fn on_fallback(i: Icon) -> Color {
    if i == Icon::Heart { Color::hex(0xffdfe5) } else { muted_color() }
}

/// A window in the middle, above everything else. A press beside it closes it, unless it is `busy`.
/// Returns whether to close it as well.
pub fn over<R>(ctx: &mut Context, key: &str, size: Vec2, title: &str, busy: bool, f: impl FnOnce(&mut Ui) -> R) -> (R, bool) {
    let s = ctx.screen;
    let block = ctx.layer(Id::new(("scrim", key)), Order::Modal);
    ctx.interact(Id::new(("block", key)), s, s, block, Sense::Click);
    ctx.painter(block, s).fill(s, 0., shade(0.55));
    ctx.clear_focus_list();
    let area = Rect::from_center_size(s.center(), vec2(size.x.min(s.width() - 32.), size.y.min(s.height() - 32.)));
    let outside = ctx.input.pressed && ctx.input.pointer.is_some_and(|p| !area.contains(p));
    let mut close = outside && !busy;
    let out = Panel::new(key, area).order(Order::Popup).padding(20.).corner(18.).show(ctx, |ui| {
        ui.spacing = 0.;
        let a = row(ui, 30.);
        text(ui, sub(a, 0., 0., a.width() - 40., 26.), title, 17., Weight::Bold, text_color());
        close |= frame::ghost(ui, "close", sub(a, a.width() - 28., -1., 28., 28.), Icon::Close, 15., if busy { tr("Cancel") } else { tr("Close") }, false);
        ui.space(12.);
        f(ui)
    });
    (out, close)
}

/// Corner radius of a square cover. Many covers have text in their corners,
/// so it has to stay small.
pub fn cover_radius(width: f32) -> f32 {
    (width * 0.05).clamp(6., 12.)
}
pub fn spinner(ui: &mut Ui, mid: Vec2, alpha: f32) {
    let tick = (ui.ctx.time * 12.) as usize;
    let mut p = ui.painter();
    for i in 0..12 {
        let a = i as f32 * std::f32::consts::TAU / 12.;
        let d = vec2(a.sin(), -a.cos());
        p.line(
            mid + d * 9.,
            mid + d * 16.,
            3.5,
            Color::white(alpha * (1. - ((tick + 12 - i) % 12) as f32 * 0.073)),
        )
    }
    ui.ctx.request_repaint_after(Duration::from_millis(75));
}
pub fn sized_spinner(ui: &mut Ui, mid: Vec2, alpha: f32, radius: f32) {
    let tick = (ui.ctx.time * 12.) as usize;
    let mut p = ui.painter();
    for i in 0..12 {
        let a = i as f32 * std::f32::consts::TAU / 12.;
        let d = vec2(a.sin(), -a.cos());
        p.line(
            mid + d * (radius * 0.5625),
            mid + d * radius,
            3.5 * radius / 16.,
            Color::white(alpha * (1. - ((tick + 12 - i) % 12) as f32 * 0.073)),
        )
    }
    ui.ctx.request_repaint_after(Duration::from_millis(75));
}
/// Luma that all but the brightest twentieth of an RGBA picture stays below.
fn brightest(rgba: &[u8]) -> f32 {
    let mut luma: Vec<f32> = rgba.chunks_exact(4).map(|p| 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32).collect();
    luma.sort_by(f32::total_cmp);
    luma.get(luma.len() * 19 / 20).copied().unwrap_or(0.)
}
struct ImageEntry {
    id: ImageId,
    bytes: usize,
    avg: u32,
    born: f64,
    seen: u64,
    aspect: f32,
    blur: ImageId,
    light: f32,
    /// For the wave behind the full screen player.
    colors: wave::Palette,
    /// Loaded for another artwork quality, and not asked for since.
    old: bool,
}
// Base RGBA surfaces, before GPU mipmaps, which add a third. Holds about 80 covers of 640 px: at a
// scale of 2 that is a page of cards next to the library as a grid, and some to scroll back to.
const ART_BUDGET: usize = 48 * 1024 * 1024;
const MAX_PENDING_ART: usize = 24;

#[derive(Default)]
pub struct Art {
    images: HashMap<String, ImageEntry>,
    bytes: usize,
    pending: HashSet<String>,
    /// When, and whether the server said that there is no such picture.
    failed: HashMap<String, (f64, bool)>,
    wall: Option<ImageId>,
    previous: Option<ImageId>,
    since: f64,
}
/// Every address a picture may be loaded under.
fn urls(art: &ImageSet) -> impl Iterator<Item = &str> {
    art.sources.iter().map(|s| s.url.as_str())
}
impl Art {
    /// The file for a cover whose longer side is `side` points.
    fn source(&self, art: &ImageSet, side: f32, ppp: f32, quality: ArtworkQuality) -> Option<String> {
        let px = side * ppp;
        match quality {
            // At least 1, so that a source of unknown size does not pass for the smallest.
            ArtworkQuality::Low => art.pick((px / 2.5).ceil().max(1.) as u32),
            ArtworkQuality::Highest if side > 90. => art.pick(u32::MAX),
            // A picture drawn at nearly its own size turns soft, so it has to be a bit larger.
            _ => art.pick((px * 1.3).max(80.) as u32),
        }
    }

    fn reserve(&mut self, url: &str, now: f64) -> bool {
        !url.is_empty()
            && self.pending.len() < MAX_PENDING_ART
            && !self.images.contains_key(url)
            && !self.pending.contains(url)
            && self.failed.get(url).is_none_or(|(t, _)| now - t > 60.)
            && self.pending.insert(url.to_owned())
    }

    fn request(&mut self, ctx: &Context, jobs: &Jobs, url: String) {
        if self.reserve(&url, ctx.time) {
            jobs.image(url);
        }
    }

    /// Image, time it appeared and aspect of a cover whose longer side is `side` points. Until the
    /// right file is there, the largest loaded one stands in. A cover that was already visible in
    /// another size appeared at minus infinity, so it does not fade in again.
    fn picture(&mut self, ctx: &Context, jobs: &Jobs, art: &ImageSet, side: f32, quality: ArtworkQuality) -> Option<(ImageId, f64, f32)> {
        let url = self.source(art, side, ctx.pixels_per_point, quality)?;
        let other = urls(art).filter(|u| *u != url).filter_map(|u| Some((self.images.get(u)?.bytes, u))).max_by_key(|x| x.0).map(|x| x.1);
        let shown = other.is_some();
        let e = if let Some(e) = self.images.get_mut(&url) {
            e.old = false;
            e
        } else {
            // A file that is not listed is large and may be missing: the listed one covers the wait.
            if !shown && art.sources.iter().all(|s| s.url != url) {
                self.request(ctx, jobs, art.pick(u32::MAX)?)
            }
            self.request(ctx, jobs, url);
            self.images.get_mut(&*other?)?
        };
        e.seen = ctx.frame;
        if shown {
            e.born = f64::NEG_INFINITY
        }
        Some((e.id, e.born, e.aspect))
    }

    pub fn idle(&self) -> bool {
        self.pending.is_empty()
    }
    /// Everything goes, and comes back when it is drawn again.
    pub fn clear(&mut self, ctx: &mut Context) {
        for (_, e) in self.images.drain() {
            ctx.remove_image(e.id);
            ctx.remove_image(e.blur)
        }
        *self = Self::default();
    }
    pub fn trim(&mut self, ctx: &mut Context) {
        loop {
            let full = self.bytes > ART_BUDGET || self.images.len() > 160;
            let Some(key) = self
                .images
                .iter()
                .filter(|(_, e)| {
                    (full || e.old)
                        && ctx.frame.saturating_sub(e.seen) > 1
                        && Some(e.blur) != self.wall
                        && Some(e.blur) != self.previous
                })
                .min_by_key(|(_, e)| e.seen)
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            let e = self.images.remove(&key).unwrap();
            self.bytes -= e.bytes;
            ctx.remove_image(e.id);
            ctx.remove_image(e.blur);
        }
    }
    pub fn insert(
        &mut self,
        ctx: &mut Context,
        u: String,
        data: Result<(u32, u32, Vec<u8>, u32, Vec<u8>), bool>,
    ) {
        self.pending.remove(&u);
        let (w, h, bytes, avg, backdrop) = match data {
            Ok(data) => data,
            Err(gone) => {
                self.failed.retain(|_, (t, gone)| *gone || ctx.time - *t <= 60.);
                self.failed.insert(u, (ctx.time, gone));
                return ctx.request_repaint();
            }
        };
        if self.images.contains_key(&u) {
            return;
        }
        self.failed.remove(&u);
        let size = bytes.len() + backdrop.len();
        let light = brightest(&backdrop);
        self.bytes += size;
        self.images.insert(
            u,
            ImageEntry {
                bytes: size,
                colors: wave::palette(&wave::cells(w, h, &bytes)),
                blur: ctx.add_image(80, 80, backdrop),
                id: ctx.add_image(w, h, bytes),
                avg,
                born: ctx.time,
                seen: ctx.frame,
                aspect: w as f32 / h as f32,
                light,
                old: false,
            },
        );
        self.trim(ctx);
        ctx.request_repaint()
    }
    /// The liquid wave behind the full screen player, in the colors of its cover.
    pub fn wave(&mut self, ui: &mut Ui, a: Rect, art: &ImageSet, flow: &mut wave::Flow, playing: bool) {
        let colors = urls(art).find_map(|u| self.images.get(u)).map(|e| e.colors);
        let still = ui.ctx.theme.reduce_motion;
        let (colors, seconds) = flow.step(ui.ctx.time, colors, playing, still);
        // As soft as at full size, for a sixth of the work.
        let side = |points: f32| (points * 0.42).round().max(1.) as u32;
        match ui.ctx.wave((side(a.width()), side(a.height())), colors, seconds) {
            Some(id) => ui.painter().image(a, 0., id, rect(0., 0., 1., 1.), Color::WHITE),
            // Without a GPU the colors stand still.
            None => ui.painter().gradient(a, 0., colors[1], colors[0], vec2(0.6, 1.)),
        }
        if !still || flow.fading(ui.ctx.time) {
            ui.ctx.request_repaint_after(Duration::from_millis(33))
        }
    }
    /// `light` is the brightest the picture may get behind text, from 0 to 255.
    pub fn wallpaper(&mut self, ctx: &mut Context, art: Option<&ImageSet>, g: ImageId, color: u32, light: f32) {
        let id = art.and_then(|art| {
            urls(art).find_map(|u| {
                self.images.get_mut(u).map(|e| {
                    e.seen = ctx.frame;
                    e.blur
                })
            })
        });
        let next = if art.is_none() {
            None
        } else {
            id.or(self.wall)
        };
        if next != self.wall {
            self.previous = self.wall;
            self.wall = next;
            self.since = ctx.time
        }
        let t = if ctx.theme.reduce_motion {
            1.
        } else {
            ((ctx.time - self.since) * 2.1).clamp(0., 1.) as f32
        };
        if t < 1. {
            ctx.request_repaint()
        } else {
            self.previous = None
        }
        let theme = css::active();
        let solid_custom_bg = theme.has_custom_bg()
            && theme.bg_top.map_or(true, |c| c.a >= 0.99)
            && theme.bg_bottom.map_or(true, |c| c.a >= 0.99);
        let wall_alpha = match theme.wallpaper_opacity {
            Some(op) => op.clamp(0., 1.),
            None if solid_custom_bg => 0.,
            None => 1.,
        };
        if theme.has_custom_bg()
            || self.wall.is_none()
            || (self.previous.is_none() && t < 1.)
            || wall_alpha < 0.999
        {
            background(ctx, g, color)
        }
        let s = ctx.screen;
        let mut p = ctx.background();
        let uv = rect(0.03, 0.06, 0.94, 0.88);
        if wall_alpha > 0.001 {
            if let Some(old) = self.previous {
                p.image(
                    s,
                    0.,
                    old,
                    uv,
                    Color::white((if self.wall.is_none() { 1. - t } else { 1. }) * wall_alpha),
                )
            }
            if let Some(new) = self.wall {
                p.image(
                    s,
                    0.,
                    new,
                    uv,
                    Color::white(t * t * (3. - 2. * t) * wall_alpha),
                )
            }
            if self.wall.is_some() || self.previous.is_some() {
                let ov = theme.bg_overlay_opacity.unwrap_or(1.);
                drop(p);
                // Bright covers get a second veil, as strong as grey text needs, that moves with the crossfade.
                let bright = self.images.values().filter(|e| Some(e.blur) == self.wall).map(|e| e.light).fold(0., f32::max);
                let bright = ctx.animate(Id::new("wall-light"), bright, Tuning::SMOOTH);
                // Both in one: every layer as large as the window costs the GPU while a page scrolls.
                let veil = |dark: f32| {
                    let more = (1. - light / (bright * (1. - dark)).max(1.)).clamp(0., 1.) * wall_alpha * ov;
                    Color::hex(0x080714).fade(1. - (1. - dark * wall_alpha * ov) * (1. - more))
                };
                ctx.background().gradient(s, 0., veil(0.48), veil(0.75), vec2(-0.14, 1.))
            }
        }
    }
    /// Mini player may reuse an image already present in the ordinary cover
    /// cache. A cache miss is deliberately a fallback, not an extra request.
    pub(crate) fn cached_mini_cover(&mut self, ui: &mut Ui, a: Rect, art: &ImageSet) -> bool {
        let Some(source) = art.sources.iter().filter(|s| self.images.contains_key(&s.url))
            .max_by_key(|s| s.width.or(s.height).unwrap_or(0)) else {
            return false;
        };
        let Some(entry) = self.images.get_mut(&source.url) else {
            return false;
        };
        entry.seen = ui.ctx.frame;
        let uv = crop(entry.aspect, a);
        ui.painter().image(a, 0., entry.id, uv, Color::WHITE);
        true
    }
    pub fn color(&self, art: &ImageSet) -> Option<u32> {
        urls(art).find_map(|u| self.images.get(u).map(|i| i.avg))
    }
}
/// The middle of a picture `aspect` wide that fills `a`.
pub fn crop(aspect: f32, a: Rect) -> Rect {
    let (aspect, target) = (aspect.max(0.01), (a.width() / a.height().max(1.)).max(0.01));
    if aspect > target {
        let w = target / aspect;
        rect((1. - w) * 0.5, 0., w, 1.)
    } else {
        let h = aspect / target;
        rect(0., (1. - h) * 0.5, 1., h)
    }
}
/// Darkens a cover, in light themes too: black alone would be turned over there.
pub fn shade(amount: f32) -> Color {
    Color::rgba(0., 0., 0.12, amount)
}
impl Desk {
    /// Four covers in one square.
    fn collage(&mut self, ui: &mut Ui, a: Rect, tiles: &[ImageSet], radius: f32) {
        let (old, half) = (ui.mask, a.size() * 0.5);
        ui.mask = ui.painter().add_mask(a, radius, false, Default::default());
        for (n, art) in tiles.iter().enumerate() {
            let b = Rect::from_min_size(a.min + vec2(half.x * (n % 2) as f32, half.y * (n / 2) as f32), half);
            match self.art.picture(ui.ctx, &self.jobs, art, half.x, self.extra.artwork) {
                Some((id, _, aspect)) => ui.painter().image(b, 0., id, crop(aspect, b), Color::WHITE),
                None => ui.painter().fill(b, 0., Color::hex(0x26262e)),
            }
        }
        ui.mask = old;
        ui.painter().stroke(a, radius, 1., Color::white(0.12))
    }
    /// A picture over the whole width of a page.
    pub fn banner(&mut self, ui: &mut Ui, a: Rect, art: &ImageSet) {
        if let Some((id, _, aspect)) = self.art.picture(ui.ctx, &self.jobs, art, a.width(), self.extra.artwork) {
            ui.painter().image(a, 0., id, crop(aspect, a), Color::WHITE)
        }
    }
    /// Covers on screen stay until they have arrived in the new quality.
    pub fn set_artwork(&mut self, ctx: &mut Context, quality: ArtworkQuality) {
        self.extra.artwork = quality;
        self.art.images.values_mut().for_each(|e| e.old = true);
        self.art.trim(ctx);
        self.save();
        ctx.request_repaint()
    }

    pub fn cover(&mut self, ui: &mut Ui, a: Rect, art: &ImageSet, round: bool, fallback: Icon) {
        self.cover_ex(ui, a, art, round, fallback, false, 1., 0.)
    }

    fn cover_ex(
        &mut self,
        ui: &mut Ui,
        a: Rect,
        art: &ImageSet,
        round: bool,
        fallback: Icon,
        full_uv: bool,
        alpha_mul: f32,
        shade: f32,
    ) {
        if !ui.clip.intersects(&a) || a.width() < 0.5 || a.height() < 0.5 {
            return;
        }
        let corner = if round {
            Corner::Capsule
        } else {
            Corner::Radius(cover_radius(a.width()))
        };
        let big = a.width() > 90.;
        if art.tiles.len() == 4 {
            if big {
                ui.painter().shadow(a, corner, 19., Color::black(0.38))
            }
            return self.collage(ui, a, &art.tiles, cover_radius(a.width()));
        }
        let loaded = self.art.picture(ui.ctx, &self.jobs, art, a.width().max(a.height()), self.extra.artwork);
        let instant = loaded.is_some_and(|(_, born, _)| born == f64::NEG_INFINITY);
        let alpha = (if ui.ctx.theme.reduce_motion || instant {
            1.
        } else {
            loaded.map_or(0., |(_, born, _)| {
                ((ui.ctx.time - born) * 5.5).clamp(0., 1.) as f32
            })
        }) * alpha_mul;
        if loaded.is_some() && alpha < 1. && alpha_mul >= 1. && !instant {
            ui.ctx.request_repaint()
        }
        let mut p = ui.painter();
        if big && shade < 0.05 {
            p.shadow(a, corner, 19., Color::black(0.38))
        }
        if loaded.is_none() || (!instant && alpha < 1.) {
            let (hi, lo) = if fallback == Icon::Heart {
                (0x4d253e, 0x9e3e5e)
            } else {
                (0x33333d, 0x1b1b21)
            };
            p.gradient(a, corner, Color::hex(hi), Color::hex(lo), vec2(0.65, 1.));
            p.icon(
                a.center(),
                (a.width().min(a.height()) * 0.44).max(4.),
                fallback,
                on_fallback(fallback).fade((1. - alpha).max(0.)),
            )
        }
        if let Some((id, _, aspect)) = loaded {
            let uv = if full_uv { rect(0., 0., 1., 1.) } else { crop(aspect, a) };
            p.image(
                a,
                corner,
                id,
                uv,
                Color::WHITE.fade(alpha.min(1.)),
            )
        }
        if shade > 0.001 {
            p.fill(a, corner, Color::black(shade));
        }
        p.stroke(a, corner, 1., Color::white(0.12))
    }

    /// Floating artwork used by shared-element page transitions. Prefers the
    /// largest already loaded source so the card never flashes its fallback.
    /// `round` goes from 0, a square cover, to 1, a circle.
    pub fn morph_cover(
        &mut self,
        ui: &mut Ui,
        a: Rect,
        art: &ImageSet,
        round: f32,
        fallback: Icon,
        alpha: f32,
    ) {
        if !ui.clip.intersects(&a) || a.width() < 0.5 {
            return;
        }
        let square = cover_radius(a.width());
        let corner = Corner::Circular(square + (a.width() * 0.5 - square) * round);
        if art.tiles.len() == 4 {
            return self.collage(ui, a, &art.tiles, square);
        }
        let loaded = self.art.picture(ui.ctx, &self.jobs, art, a.width().max(a.height()), self.extra.artwork);
        let mut p = ui.painter();
        if a.width() > 90. {
            p.shadow(a, corner, 19., Color::black(0.38 * alpha));
        }
        if let Some((id, _, aspect)) = loaded {
            let uv = crop(aspect, a);
            p.image(a, corner, id, uv, Color::WHITE.fade(alpha.min(1.)));
        } else {
            let (hi, lo) = if fallback == Icon::Heart {
                (0x4d253e, 0x9e3e5e)
            } else {
                (0x33333d, 0x1b1b21)
            };
            p.gradient(a, corner, Color::hex(hi), Color::hex(lo), vec2(0.65, 1.));
            p.icon(
                a.center(),
                (a.width().min(a.height()) * 0.44).max(4.),
                fallback,
                on_fallback(fallback).fade(alpha),
            );
        }
        p.stroke(a, corner, 1., Color::white(0.12 * alpha));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chips_that_do_not_fit_go_to_the_next_line() {
        assert_eq!(flow(&[60., 60., 60.], 4., 188.), [(0., 0), (64., 0), (128., 0)]);
        assert_eq!(flow(&[60., 60., 60.], 4., 187.), [(0., 0), (64., 0), (0., 1)]);
        // One that never fits still gets a line and does not leave an empty one above it.
        assert_eq!(flow(&[300., 60.], 4., 188.), [(0., 0), (0., 1)]);
        assert_eq!(flow(&[], 4., 188.), []);
    }
    #[test]
    fn a_picture_is_asked_for_once_and_not_too_many_at_a_time() {
        let mut art = Art::default();
        for i in 0..MAX_PENDING_ART {
            assert!(art.reserve(&i.to_string(), 0.));
        }
        assert!(!art.reserve("cover", 0.));
        art.pending.clear();
        assert!(art.reserve("cover", 0.) && !art.reserve("cover", 0.));
        let mut ctx = Context::new();
        art.insert(&mut ctx, "cover".into(), Ok((1, 1, vec![0; 4], 0, vec![0; 80 * 80 * 4])));
        assert!(!art.reserve("cover", 1.));
    }

    const ALBUM: &str = "https://i.scdn.co/image/ab67616d0000";
    const HASH: &str = "2c5b24ecfa39523a75c993c4";
    fn listed(sizes: &[(&str, Option<u32>)]) -> ImageSet {
        ImageSet { sources: sizes.iter().map(|(size, width)| ImageSource { url: format!("{ALBUM}{size}{HASH}"), width: *width, height: *width }).collect(), ..Default::default() }
    }
    fn album() -> ImageSet {
        listed(&[("1e02", Some(300)), ("4851", Some(64)), ("b273", Some(640))])
    }
    fn pixels() -> (u32, u32, Vec<u8>, u32, Vec<u8>) {
        (1, 1, vec![0; 4], 7, vec![0; 80 * 80 * 4])
    }

    #[test]
    fn artwork_source_follows_quality_and_scale() {
        use ArtworkQuality::*;
        let art = Art::default();
        let pick = |set: &ImageSet, side, ppp, q| art.source(set, side, ppp, q).unwrap()[ALBUM.len()..][..4].to_owned();
        for (side, ppp, low, default, highest) in [
            (38., 1., "4851", "1e02", "1e02"),
            (38., 2., "4851", "1e02", "1e02"),
            (64., 2.5, "4851", "1e02", "1e02"),
            (132., 1., "4851", "1e02", "b273"),
            (168., 1., "1e02", "1e02", "b273"),
            (168., 1.5, "1e02", "b273", "b273"),
            (168., 2., "1e02", "b273", "b273"),
            (230., 1., "1e02", "1e02", "b273"),
            (272., 1., "1e02", "b273", "b273"),
            (460., 1.5, "1e02", "b273", "b273"),
            (460., 2., "b273", "b273", "b273"),
        ] {
            for (q, want) in [(Low, low), (Default, default), (Highest, highest)] {
                assert_eq!(pick(&album(), side, ppp, q), want, "{side} pt at {ppp}, {q:?}");
            }
        }
        // Without a width a source is only taken when there is no other.
        let some = listed(&[("4851", None), ("1e02", Some(300)), ("b273", Some(0))]);
        let none = listed(&[("4851", None), ("b273", None)]);
        for q in ArtworkQuality::ALL {
            assert_eq!(pick(&some, 38., 1., q), "1e02");
            assert_eq!(pick(&some, 200., 1., q), "1e02");
            assert_eq!(pick(&none, 38., 1., q), "b273");
        }
        assert!(art.source(&ImageSet::default(), 38., 1., Highest).is_none());
    }

    #[test]
    fn artwork_of_another_quality_goes_once_it_is_out_of_sight() {
        let (mut ctx, mut art) = (Context::new(), Art::default());
        ctx.frame = 5;
        for key in ["visible", "scrolled away"] {
            art.insert(&mut ctx, key.into(), Ok(pixels()));
        }
        art.images.values_mut().for_each(|e| e.old = true);
        art.images.get_mut("scrolled away").unwrap().seen = 2;
        art.trim(&mut ctx);
        assert_eq!(art.images.keys().collect::<Vec<_>>(), ["visible"]);
        ctx.frame += 2;
        art.trim(&mut ctx);
        assert!(art.images.is_empty() && art.bytes == 0);
    }

    #[test]
    fn artwork_trim_keeps_visible_and_wallpaper() {
        let mut ctx = Context::new();
        let mut art = Art::default();
        for key in ["wall", "old", "visible"] {
            let image = (1, 1, vec![0; 4], 0, vec![0; 80 * 80 * 4]);
            art.insert(&mut ctx, key.into(), Ok(image));
        }
        art.wall = Some(art.images["wall"].blur);
        ctx.frame += 3;
        art.images.get_mut("visible").unwrap().seen = ctx.frame - 1;
        art.images.get_mut("old").unwrap().bytes += ART_BUDGET;
        art.bytes += ART_BUDGET;
        art.trim(&mut ctx);
        assert_eq!(art.images.len(), 2);
        assert!(!art.images.contains_key("old"));
        assert_eq!(art.bytes, (4 + 80 * 80 * 4) * 2);
        art.clear(&mut ctx);
        assert_eq!(art.bytes, 0);
        assert!(art.images.is_empty() && art.wall.is_none());
    }

    #[test]
    fn brightness_ignores_a_few_bright_pixels() {
        let mut rgba = vec![40u8; 100 * 4];
        rgba[..4 * 4].fill(255);
        assert!((brightest(&rgba) - 40.).abs() < 0.5);
        rgba[..10 * 4].fill(255);
        assert!(brightest(&rgba) > 250.);
        assert_eq!(brightest(&[]), 0.);
    }

}

/// Widths measured in the web version, in CSS pixels.
#[test]
fn text_is_as_wide_as_on_the_web() {
    let mut ctx = Context::new();
    fonts(&mut ctx);
    ctx.begin_frame(vec2(400., 200.), 1.5, 0., &[]);
    for (s, size, weight, web) in [
        ("Recently Played", 14., Weight::Regular, 102.5),
        ("Taylor Swift", 12., Weight::Regular, 64.6),
        ("Late drive", 13., Weight::Medium, 60.9),
        ("Nothing playing yet", 13., Weight::Semibold, 121.4),
        ("Song mixes", 17., Weight::Bold, 94.6),
        ("Good evening", 28., Weight::ExtraBold, 181.7),
    ] {
        let w = ctx.measure(s, size, weight).x;
        assert!((w / web - 1.).abs() < 0.03, "{s}: {w}, on the web {web}")
    }
    ctx.end_frame()
}
