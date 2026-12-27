//! The window as Wavly lays it out: the sidebar, the stage with its top bar, the player capsule
//! that floats over it, and the Now Playing dock. Sizes are those of `tokens.css`.
use super::*;
use menus::Menu;
use rust_glass::{geometry::lerp, paint::Feather, widgets::popup::popup};

pub const GAP: f32 = 8.;
const SIDEBAR: f32 = 248.;
const SIDEBAR_FOLDED: f32 = 72.;
const DOCK: f32 = 308.;
pub const RADIUS: f32 = 14.;
pub const TOP_BAR: f32 = 56.;
const CAPSULE: f32 = 60.;
const CAPSULE_BOTTOM: f32 = 18.;
/// Title strip of the window, where only Windows draws one inside.
const STRIP: f32 = 34.;
/// Below these widths the dock closes and the sidebar folds, unless they were asked for.
const ROOM_FOR_DOCK: f32 = 1120.;
const ROOM_FOR_SIDEBAR: f32 = 900.;
const SLIDE: Tuning = Tuning::new(0.25, 1.);
/// The brand runs from Pulse Rose to Electric Violet.
const ROSE: Color = Color::hex(0xfa2d55);
const VIOLET: Color = Color::hex(0x8b5cf6);

/// A round button without a face until the pointer is on it.
pub fn ghost(ui: &mut Ui, key: impl std::hash::Hash, a: Rect, i: Icon, size: f32, label: &str, on: bool) -> bool {
    let (r, h) = hit(ui, key, a, label);
    let d = press(ui, &r);
    let t = ui.ctx.animate_bool(r.id.with("on"), on, Tuning::SNAP);
    ui.painter().fill(a.shrink(d), Corner::Capsule, Color::white(0.065 * h));
    ui.painter().icon(a.center(), size, i, muted_color().lerp(text_color(), h).lerp(accent_color(), t));
    if r.hovered && !label.is_empty() {
        tooltip(ui.ctx, r.id, a, label)
    }
    r.clicked()
}

/// Like [`ghost`], but white when it is on: over the wave of the full screen player red would clash.
fn plain(ui: &mut Ui, key: impl std::hash::Hash, a: Rect, i: Icon, size: f32, label: &str, shown: f32) -> bool {
    let (r, h) = hit(ui, key, a, label);
    let d = press(ui, &r);
    ui.painter().fill(a.shrink(d), Corner::Capsule, Color::white(0.1 * h));
    ui.painter().icon(a.center(), size * (1. - 0.05 * d), i, Color::white(shown + (0.94 - shown) * h));
    if r.hovered {
        tooltip(ui.ctx, r.id, a, label)
    }
    r.clicked()
}

/// A round button with a faint face, for the actions of a song.
fn dot(ui: &mut Ui, key: &str, a: Rect, i: Icon, label: &str) -> bool {
    ui.painter().fill(a, Corner::Capsule, Color::white(0.055));
    ghost(ui, key, a, i, 16., label, false)
}

/// "LIBRARY" above a part of the sidebar or of the settings.
pub fn caps(ui: &mut Ui, a: Rect, s: &str) {
    text(ui, a, &s.to_uppercase(), 10.5, Weight::Semibold, faint_color())
}

fn logo(ui: &mut Ui, mid: Vec2, size: f32, accent: bool) {
    let (wave, note) = if accent { (ROSE, VIOLET) } else { (text_color(), text_color()) };
    ui.painter().icon(mid, size, Icon::WavlyWave, wave);
    ui.painter().icon(mid, size, Icon::WavlyNote, note);
}

/// The same hue as `c`, bright enough to tint a dark panel.
fn vivid(c: u32) -> Color {
    let (h, s, v) = Color::hex(c).to_hsv();
    Color::from_hsv(h, if s < 0.08 { s } else { s.max(0.35) }, v.clamp(0.5, 0.8))
}

impl Desk {
    /// The color of the cover that plays. Everything around it is washed in it.
    fn wash(&self) -> Color {
        let cover = self.audio.now_playing.as_ref().and_then(|t| self.art.color(&t.art));
        cover.map_or(self.extra.theme.meta().wash_idle(), vivid)
    }
    /// Whether the column on the right shows, and what: a panel that was opened, or the dock.
    fn side(&self, width: f32) -> bool {
        self.v.pane != Pane::None || !self.extra.dock_hidden && width >= ROOM_FOR_DOCK
    }
    pub fn layout(&mut self, ctx: &mut Context) {
        let s = ctx.screen;
        let top = if cfg!(windows) && !self.v.fullscreen { STRIP } else { GAP };
        let slide = |ctx: &mut Context, name: &str, on: bool| ctx.animate_bool(Id::new(name), on, SLIDE).clamp(0., 1.);
        let side_open = self.side(s.width());
        // The page keeps its room: a column on the right folds the sidebar of a small window.
        self.v.rail = self.extra.compact || s.width() < if side_open { ROOM_FOR_DOCK } else { ROOM_FOR_SIDEBAR };
        let fold = slide(ctx, "sidebar-fold", self.v.rail);
        let side = slide(ctx, "side", side_open);
        let expand = slide(ctx, "expand", self.v.expanded);
        if self.v.pane != Pane::None || !side_open {
            self.v.last_pane = self.v.pane
        } else {
            self.v.last_pane = Pane::None
        }
        // The full screen player covers all of it.
        if expand < 0.999 {
            let h = s.bottom() - top - GAP;
            let sidebar = rect(GAP, top, lerp(SIDEBAR, SIDEBAR_FOLDED, fold), h);
            let dock = rect(s.right() - (DOCK + GAP) * side, top, DOCK, h);
            let stage = Rect { min: vec2(sidebar.right() + GAP, top), max: vec2(dock.left().min(s.right()) - GAP, s.bottom() - GAP) };
            self.stage_panel(ctx, stage);
            // Below the page: glass that lies above it would be drawn again with every step it scrolls.
            Panel::new("sidebar", sidebar).order(Order::Background).padding(0.).corner(RADIUS).show(ctx, |ui| {
                ui.clip = ui.clip.intersect(sidebar);
                self.sidebar(ui, fold > 0.5)
            });
            let gutter = if stage.width() >= 700. { 40. } else { 24. };
            let body = Rect { min: vec2(stage.left() + gutter, stage.top() + TOP_BAR), max: vec2(stage.right() - gutter, stage.bottom()) };
            let view = Rect { min: vec2(stage.left() + 1., stage.top() + TOP_BAR), max: stage.max - vec2(1., 1.) };
            let w = (stage.width() - 2. * 24.).min(720.);
            let bar = rect(stage.center().x - w * 0.5, stage.bottom() - CAPSULE_BOTTOM - CAPSULE, w, CAPSULE);
            self.v.floating = [bar, Rect::default()];
            self.content(ctx, stage, body, view, (20., CAPSULE + CAPSULE_BOTTOM + 44.));
            self.v.page_targets = self.v.right_targets.len();
            region(ctx, "top-bar", rect(body.left(), stage.top(), body.width(), TOP_BAR), |ui| self.top_bar(ui));
            Panel::new("player", bar).padding(0.).corner(Corner::Capsule).show(ctx, |ui| self.capsule(ui, bar));
            if side > 0.001 {
                Panel::new("dock", dock).order(Order::Background).padding(0.).corner(RADIUS).show(ctx, |ui| {
                    ui.clip = ui.clip.intersect(dock);
                    self.tint(ui, dock, 1.25);
                    self.side_panel(ui, dock)
                });
            }
            self.search_panel(ctx);
            self.library_menu(ctx);
        }
        if expand > 0.001 {
            self.cinema(ctx, s, expand)
        }
        self.volume_popup(ctx);
        self.more_menu(ctx);
        self.video_menu(ctx)
    }
    /// Washes the top of a panel in the color of the cover.
    fn tint(&mut self, ui: &mut Ui, a: Rect, k: f32) {
        let strength = self.extra.theme.meta().wash * k;
        let (Some(glow), true) = (self.v.glow, strength > 0.) else { return };
        let c = self.wash();
        let mask = ui.painter().add_mask(a, RADIUS, false, Feather::default());
        ui.painter().with_mask(mask, |p| {
            let spot = Rect::from_center_size(vec2(a.left() + a.width() * 0.3, a.top() - 30.), vec2(a.width().max(420.) * 1.7, 860.));
            p.image(spot, 0., glow, UV, c.fade(strength));
            let spot = Rect::from_center_size(vec2(a.right() - a.width() * 0.1, a.top() - 20.), vec2(a.width().max(360.) * 1.2, 680.));
            p.image(spot, 0., glow, UV, c.fade(strength * 0.42))
        })
    }
    fn stage_panel(&mut self, ctx: &mut Context, a: Rect) {
        let m = self.extra.theme.meta();
        // Behind glass the blurred cover shows through, so the stage only darkens it.
        let face = m.paint(m.panel).fade(if self.extra.solid { 1. } else { 0.62 });
        region(ctx, "stage-face", a, |ui| {
            ui.painter().fill(a, RADIUS, face);
            self.tint(ui, a, 1.);
            ui.painter().stroke(a, RADIUS, 1., Color::white(0.07))
        })
    }

    // ----- sidebar -----

    fn nav(&mut self, ui: &mut Ui, b: Rect, i: Icon, label: &str, on: bool, folded: bool, count: usize) -> bool {
        let b = if folded { Rect::from_center_size(b.center(), vec2(40., 40.)) } else { b };
        let (r, h) = hit(ui, ("nav", label), b, label);
        let t = ui.ctx.animate_bool(r.id.with("on"), on, Tuning::SNAP);
        ui.painter().fill(b, 9., Color::white(0.055 * h * (1. - t) + 0.09 * t));
        let at = if folded { b.center() } else { vec2(b.left() + 20., b.center().y) };
        ui.painter().icon(at, 19., i, muted_color().lerp(text_color(), h).lerp(accent_color(), t));
        if folded {
            if r.hovered { beside(ui, r.id, b, label) }
        } else {
            let weight = if on { Weight::Semibold } else { Weight::Medium };
            text(ui, sub(b, 40., 0., b.width() - 84., b.height()), label, 13.5, weight, muted_color().lerp(text_color(), h.max(t)));
            if count > 0 {
                let n = count.to_string();
                let w = ui.ctx.measure(&n, 10.5, Weight::Semibold).x + 15.;
                let c = rect(b.right() - w - 9., b.center().y - 9., w, 18.);
                ui.painter().fill(c, Corner::Capsule, Color::white(0.06));
                center(ui, c, &n, 10.5, Weight::Semibold, muted_color())
            }
        }
        r.clicked()
    }
    fn visit(&mut self, route: Route) {
        let index = sidebar_index(&route).unwrap_or_default();
        self.navigate_side(route, index)
    }
    fn sidebar(&mut self, ui: &mut Ui, folded: bool) {
        let a = ui.available();
        ui.spacing = 0.;
        if folded {
            logo(ui, vec2(a.center().x, a.top() + 26.), 28., false);
            if ghost(ui, "unfold", sub(a, a.width() * 0.5 - 16., 46., 32., 32.), Icon::Sidebar, 17., tr("Expand sidebar"), false) {
                self.fold_library(false)
            }
        } else {
            let b = sub(a, 0., 0., a.width(), 56.);
            logo(ui, vec2(b.left() + 30., b.center().y), 28., false);
            text(ui, sub(b, 51., 0., 120., 56.), "Wavly", 20., Weight::ExtraBold, text_color());
            if ghost(ui, "fold", sub(b, b.width() - 48., 12., 32., 32.), Icon::Sidebar, 17., tr("Minimize sidebar"), false) {
                self.fold_library(true)
            }
        }
        let head = if folded { 86. } else { 56. };
        let foot = if folded { 92. } else { 50. };
        let list = Rect { min: vec2(a.left(), a.top() + head), max: vec2(a.right(), a.bottom() - foot) };
        ui.in_rect("sidebar-list", list, |ui| {
            ScrollArea::new().id("sidebar").height(list.height()).fade(0., 16.).show(ui, |ui| {
                ui.spacing = 0.;
                self.sidebar_list(ui, folded)
            })
        });
        let f = sub(a, 0., a.height() - foot, a.width(), foot);
        ui.painter().fill(sub(f, 0., 0., f.width(), 1.), 0., Color::white(0.055));
        self.sidebar_person(ui, if folded { sub(f, f.width() * 0.5 - 18., 8., 36., 36.) } else { sub(f, 12., 7., f.width() - 66., 36.) }, folded);
        let gear = if folded { sub(f, f.width() * 0.5 - 16., 50., 32., 32.) } else { sub(f, f.width() - 46., 9., 32., 32.) };
        if ghost(ui, "settings", gear, Icon::Gear, 18., tr("Settings"), self.route == Route::Settings) {
            self.go(Route::Settings)
        }
    }
    fn sidebar_list(&mut self, ui: &mut Ui, folded: bool) {
        let liked = self.likes.len();
        let places: [(Icon, &str, Route, usize); 8] = [
            (Icon::HomeLine, "Home", Route::home(), 0),
            (Icon::Tiles, "Explore", Route::New, 0),
            (Icon::Chart, "Replay", Route::Replay(Period::Month), 0),
            (Icon::Radio, "Listen Together", Route::Party(String::new()), self.player.party().with(|s| s.members.len())),
            (Icon::Clock, "Recently Played", Route::Recents(0), 0),
            (Icon::HeartLine, "Liked Songs", Route::item(LIKED), liked),
            (Icon::Drive, "Downloads", Route::Downloads, self.downloads.playlists.len()),
            (Icon::Folder, "Local files", Route::Files, 0),
        ];
        let slot = |ui: &mut Ui, h: f32| { let a = row(ui, h); a.shrink2(vec2(if folded { 0. } else { 14. }, 0.)) };
        let rule = |ui: &mut Ui| { let a = row(ui, 21.); ui.painter().fill(Rect::from_center_size(a.center(), vec2(24., 1.)), 0., Color::white(0.09)) };
        let step = if folded { 44. } else { 38. };
        for (n, (i, label, route, count)) in places.into_iter().enumerate() {
            if n == 4 {
                if folded { rule(ui) } else {
                    ui.space(16.);
                    let a = slot(ui, 24.);
                    caps(ui, sub(a, 10., 0., a.width(), 20.), tr("Your Library"))
                }
            }
            let b = slot(ui, step);
            let on = self.route == route || matches!((&self.route, &route), (Route::Home(_), Route::Home(_)) | (Route::Replay(_), Route::Replay(_)) | (Route::Party(_), Route::Party(_)));
            if self.nav(ui, sub(b, 0., 0., b.width(), step - 2.), i, tr(label), on, folded, count) {
                self.visit(route)
            }
        }
        if folded { rule(ui) } else {
            ui.space(14.);
            let a = slot(ui, 28.);
            text(ui, sub(a, 10., 0., 120., 26.), &tr("Playlists").to_uppercase(), 11., Weight::Semibold, faint_color());
            if ghost(ui, "create", sub(a, a.width() - 30., 0., 26., 26.), Icon::Plus, 15., tr("Create playlist"), false) {
                self.popup(ui.ctx, Menu::Create)
            }
            if ghost(ui, "import", sub(a, a.width() - 58., 0., 26., 26.), Icon::Upload, 14., tr("Import playlist"), false) {
                self.open_import()
            }
        }
        let b = slot(ui, step);
        if self.nav(ui, sub(b, 0., 0., b.width(), step - 2.), Icon::ListMusic, tr("All Playlists"), self.route == Route::library(), folded, 0) {
            self.visit(Route::library())
        }
        let lists: Vec<LibraryItem> = self.library().iter().filter(|i| i.kind == LibraryKind::Playlist).cloned().collect();
        for i in &lists {
            let b = slot(ui, if folded { 48. } else { 50. });
            let b = if folded { Rect::from_center_size(b.center(), vec2(46., 46.)) } else { sub(b, 0., 0., b.width(), 48.) };
            let (r, h) = hit(ui, ("list", &i.uri), b, &i.name);
            let (here, plays) = (self.route.uri() == i.uri, self.audio.is_context_active(&i.uri));
            ui.painter().fill(b, 9., Color::white(if here { 0.09 } else { 0.055 * h }));
            let art = if folded { Rect::from_center_size(b.center(), vec2(36., 36.)) } else { sub(b, 8., 6., 36., 36.) };
            self.cover(ui, art, &i.art, false, Icon::Music);
            if folded {
                if r.hovered { beside(ui, r.id, b, &i.name) }
            } else {
                let w = b.width() - 62. - if plays { 26. } else { 0. };
                text(ui, sub(b, 54., 7., w, 18.), &i.name, 13., Weight::Medium, if plays { accent_color() } else { text_color() });
                let count = i.count.map_or_else(String::new, |n| format!(" · {n}"));
                text(ui, sub(b, 54., 25., w, 15.), &format!("{}{count}", tr("Playlist")), 10.5, Weight::Medium, faint_color());
                if plays {
                    bars(ui, vec2(b.right() - 20., b.center().y), 15., self.audio.is_playing())
                }
            }
            self.v.right_targets.push((b, Menu::library_item(i)));
            if r.clicked() {
                self.go(Route::item(&i.uri))
            } else if r.secondary_clicked {
                self.popup(ui.ctx, Menu::library_item(i))
            }
        }
        ui.space(12.)
    }

    // ----- top bar -----

    fn top_bar(&mut self, ui: &mut Ui) {
        let a = ui.available();
        let y = 12.;
        for (n, i, label, on) in [(0., Icon::ChevronLeft, "Back", !self.v.past.is_empty()), (1., Icon::ChevronRight, "Forward", !self.v.forward.is_empty())] {
            let b = sub(a, n * 34. - 8., y, 32., 32.);
            if !on {
                ui.painter().icon(b.center(), 17., i, Color::white(0.22))
            } else if ghost(ui, label, b, i, 17., tr(label), false) {
                if n == 0. { self.history_back() } else { self.history_forward() }
            }
        }
        let w = (a.width() - 2. * 96.).min(420.);
        let hint = if w < 240. { tr("Search") } else { tr("Search songs, artists, albums…") };
        ui.in_rect("search", sub(a, (a.width() - w) * 0.5, 9., w, 38.), |ui| self.search_box(ui, w, hint));
        let open = self.side(ui.ctx.screen.width());
        let b = sub(a, a.width() - 32., y, 32., 32.);
        if open {
            ui.painter().fill(b, Corner::Capsule, Color::white(0.06))
        }
        if ghost(ui, "dock", b, Icon::Panel, 16., if open { tr("Hide Now Playing panel") } else { tr("Show Now Playing panel") }, false) {
            self.toggle_dock(open)
        }
        if self.can_mini_player() && ghost(ui, "mini", sub(a, a.width() - 68., y, 32., 32.), Icon::ArrowsIn, 16., tr("Mini player"), false) {
            self.v.mini_requested = true
        }
    }
    fn toggle_dock(&mut self, open: bool) {
        self.v.pane = Pane::None;
        self.extra.dock_hidden = open;
        self.save()
    }

    // ----- player -----

    /// Transport, the song and its actions, in one line.
    fn capsule(&mut self, ui: &mut Ui, a: Rect) {
        const TRANSPORT: f32 = 192.;
        // Next to an open column in the smallest window only the buttons fit.
        if a.width() < 430. {
            return self.controls(ui, a.center(), 1.);
        }
        let song = self.audio.now_playing.clone();
        // The first three are in the dock and in the menu of the song too.
        let all = song.is_some() && a.width() >= 620.;
        let tools = if all { 6. } else { 3. } * 31. - 3.;
        let t = sub(a, 16., 0., TRANSPORT, a.height());
        self.controls(ui, vec2(t.center().x - 4., t.center().y), 1.);
        let b = Rect { min: vec2(t.right() + 14., a.top()), max: vec2(a.right() - 20. - tools - 16., a.bottom()) };
        match &song {
            Some(song) => self.display(ui, b, song),
            None => {
                let label = tr("Ready to resonate");
                let w = ui.ctx.measure(label, 12., Weight::Medium).x + 34.;
                let x = b.center().x - w * 0.5;
                logo(ui, vec2(x + 12., b.center().y), 24., true);
                text(ui, rect(x + 34., b.top(), w, b.height()), label, 12., Weight::Medium, muted_color())
            }
        }
        let mut x = a.right() - 20. - tools;
        let mut next = || { let b = rect(x, a.center().y - 14., 28., 28.); x += 31.; b };
        if let Some(song) = song.as_ref().filter(|_| all) {
            self.heart(ui, "like", next(), song, 1.);
            let kept = self.is_kept(&song.uri);
            if ghost(ui, "keep", next(), if kept { Icon::Check } else { Icon::Download }, 17., if kept { tr("Saved on this device") } else { tr("Download") }, kept) && !kept {
                self.keep(ui.ctx, song)
            }
            self.v.more = next();
            if ghost(ui, "more", self.v.more, Icon::Ellipsis, 17., tr("More controls"), false) {
                ui.ctx.toggle_popup(Self::more_id())
            }
        }
        if ghost(ui, "lyrics", next(), Icon::Lyrics, 18., tr("Lyrics"), self.v.pane == Pane::Lyrics) {
            self.flip(Pane::Lyrics)
        }
        if ghost(ui, "next-up", next(), Icon::ListDots, 18., tr("Up Next"), self.v.pane == Pane::Queue) {
            self.flip(Pane::Queue)
        }
        self.speaker(ui, next())
    }
    /// The speaker, whose slider opens above it. The wheel turns the volume without opening it.
    fn speaker(&mut self, ui: &mut Ui, a: Rect) {
        let v = self.audio.volume;
        let i = if v == 0. { Icon::VolumeX } else if v < 0.5 { Icon::VolumeLow } else { Icon::Volume };
        self.v.speaker = a;
        let id = Id::new("volume");
        if ghost(ui, "volume", a, i, 19., tr("Volume"), ui.ctx.popup_open(id)) {
            ui.ctx.toggle_popup(id)
        }
        let wheel = ui.scroll_wheel(ui.make_id("volume-wheel"), a, false, true);
        if wheel.y != 0. {
            self.set_volume_active((v + (wheel.y / 100.).clamp(-1., 1.) * 0.05).clamp(0., 1.))
        }
    }
    fn volume_popup(&mut self, ctx: &mut Context) {
        popup(ctx, Id::new("volume"), self.v.speaker, 196., |ui| {
            let a = row(ui, 38.);
            self.volume(ui, sub(a, 6., 2., a.width() - 16., 34.))
        })
    }
    /// Shuffle, previous, play, next, repeat around `mid`.
    pub fn controls(&mut self, ui: &mut Ui, mid: Vec2, k: f32) {
        let a = self.audio.clone();
        let (repeat, repeats) = match a.repeat {
            RepeatMode::Off => (Icon::Repeat, tr("Repeat is off")),
            RepeatMode::Context => (Icon::Repeat, tr("Repeating all")),
            RepeatMode::Track => (Icon::RepeatOne, tr("Repeating this song")),
        };
        let at = |x: f32, z: f32| Rect::from_center_size(mid + vec2(x * k, 0.), Vec2::splat(z * k));
        if ghost(ui, "shuffle", at(-78., 30.), Icon::Shuffle, 17. * k, tr("Shuffle"), a.shuffle) {
            self.toggle_shuffle_active()
        }
        if ghost(ui, "repeat", at(78., 30.), repeat, 17. * k, repeats, a.repeat != RepeatMode::Off) {
            self.cycle_repeat_active()
        }
        for (x, i, label, step) in [(-41., Icon::Backward, "Previous", -1), (41., Icon::Forward, "Next", 1)] {
            let b = at(x, 32.);
            let (r, h) = hit(ui, label, b, tr(label));
            let d = press(ui, &r);
            ui.painter().icon(b.center(), (23. - 2. * d) * k, i, text_color().fade(0.86 + 0.14 * h));
            if r.clicked() {
                self.skip(step)
            }
        }
        let old = ui.opacity;
        ui.opacity *= if a.now_playing.is_some() { 1. } else { 0.55 };
        if play(ui, "play", at(0., 36.), a.is_playing(), a.audio_loading || self.v.pending_play.is_some()) {
            self.toggle()
        }
        ui.opacity = old;
    }
    /// The cover, title and artists, with the time as a thin line below them.
    fn display(&mut self, ui: &mut Ui, a: Rect, song: &Track) {
        let art = sub(a, 0., 10., 36., 36.);
        self.now_cover(ui, art);
        let (r, h) = hit(ui, "expand", art, tr("Open full screen player"));
        ui.painter().fill(art, 6., shade(0.5 * h));
        ui.painter().icon(art.center(), 15., Icon::ArrowsOut, Color::hex(0xffdfe5).fade(h));
        if r.clicked() {
            self.expand_player()
        }
        let w = a.width() - 46.;
        self.title_line(ui, "title", sub(a, 46., 10., w, 19.), song, 13.);
        self.artist_line(ui, ui.make_id("by"), sub(a, 46., 28., w, 17.), song, 12.);
        self.v.right_targets.push((a, Menu::track(song.clone(), None)));
        self.thin_progress(ui, sub(a, 0., a.height() - 15., a.width(), 14.), false)
    }
    /// The title, which opens the album.
    fn title_line(&mut self, ui: &mut Ui, key: &str, a: Rect, song: &Track, size: f32) {
        let name = if song.title.is_empty() { tr("Untitled") } else { &song.title };
        let (open, menu) = link_text_ex(ui, key, a, name, size, Weight::Semibold, text_color());
        if menu {
            self.song_menu(ui.ctx)
        } else if let Some(album) = song.album.as_ref().filter(|al| open && !al.uri.is_empty()) {
            self.v.expanded = false;
            self.open(ui.ctx, &album.uri)
        }
    }
    /// The time of the song: a line that grows under the pointer and seeks where it is let go.
    /// `times` writes them below, otherwise they show while the pointer is there.
    fn thin_progress(&mut self, ui: &mut Ui, a: Rect, times: bool) {
        let duration = self.audio.duration_ms;
        let hit_box = sub(a, 0., 0., a.width(), 14.);
        let r = ui.interact(ui.make_id("time"), hit_box, Sense::Drag);
        ui.ctx.access_label(r.id, tr("Seek"));
        let at = |p: Vec2| ((p.x - a.left()) / a.width().max(1.)).clamp(0., 1.);
        if let (true, Some(p)) = (r.held && duration > 0, r.pointer) {
            self.v.seek = Some(at(p))
        } else if let Some(to) = self.v.seek.filter(|_| r.released) {
            self.v.seek = None;
            self.seek_active((duration as f32 * to) as u64)
        }
        let h = ui.ctx.animate_bool(r.id.with("hover"), r.hovered || r.held, Tuning::SNAP);
        let pos = self.v.seek.unwrap_or(if duration == 0 { 0. } else { self.audio.position_ms as f32 / duration as f32 }).clamp(0., 1.);
        let thick = if times { 4. + 4. * h } else { 2. + 2. * h };
        let line = Rect::from_center_size(vec2(a.center().x, a.top() + 7.), vec2(a.width(), thick));
        let mut p = ui.painter();
        p.fill(line, Corner::Capsule, Color::white(0.13));
        // Where AutoMix goes over into the next song.
        if let Some((from, to)) = self.audio.mix.filter(|_| duration > 0) {
            let x = |ms: u64| line.width() * (ms as f32 / duration as f32).min(1.);
            p.fill(sub(line, x(from), 0., x(to) - x(from), thick), Corner::Capsule, Color::white(0.2))
        }
        if pos > 0. {
            let done = sub(line, 0., 0., line.width() * pos, thick);
            p.gradient(done, Corner::Capsule, accent_color(), accent_color().lerp(if accent_color() == ROSE { VIOLET } else { accent_color() }, pos), vec2(1., 0.))
        }
        drop(p);
        let (now, left) = (format_ms((duration as f32 * pos) as u64), format!("-{}", format_ms(duration.saturating_sub((duration as f32 * pos) as u64))));
        if times {
            text(ui, sub(a, 0., 17., 60., 14.), &now, 11., Weight::Medium, faint_color());
            right(ui, sub(a, a.width() - 60., 17., 60., 14.), &left, 11., Weight::Medium, faint_color())
        } else if h > 0.01 && ui.ctx.input.pointer.is_some() {
            let label = format!("{now}  {left}");
            tooltip(ui.ctx, r.id, hit_box, &label)
        }
    }

    // ----- the column on the right -----

    fn side_panel(&mut self, ui: &mut Ui, a: Rect) {
        match self.v.last_pane {
            Pane::None => self.dock(ui, a),
            pane => {
                let title = match pane { Pane::Queue => tr("Up Next"), Pane::Lyrics => tr("Lyrics"), _ => tr("Audio output") };
                text(ui, sub(a, 18., 0., 180., 54.), title, 17., Weight::Bold, text_color());
                if ghost(ui, "close", sub(a, a.width() - 44., 13., 28., 28.), Icon::Close, 15., tr("Close panel"), false) {
                    self.v.pane = Pane::None
                }
                if let (Pane::Lyrics, Some(song)) = (pane, self.audio.now_playing.clone()) {
                    let x = 32. + ui.ctx.measure(title, 17., Weight::Bold).x;
                    self.lyric_tools(ui, sub(a, x, 0., a.width() - x - 52., 54.), &song)
                }
                let body = Rect { min: a.min + vec2(14., 54.), max: a.max - vec2(14., 12.) };
                ui.in_rect("panel", body, |ui| {
                    ui.spacing = 8.;
                    match pane {
                        Pane::Queue => self.queue(ui),
                        Pane::AudioOutput => self.devices(ui),
                        _ => match self.audio.now_playing.clone() {
                            Some(t) => self.verse(ui, ui.available(), &t, self.audio.position_ms, verse::Size::Panel),
                            None => { state(ui, Icon::Lyrics, tr("No lyrics yet"), tr("They appear when a song plays"), None); }
                        },
                    }
                })
            }
        }
    }
    fn dock(&mut self, ui: &mut Ui, a: Rect) {
        let song = self.audio.now_playing.clone();
        let from = self.audio.context_label.clone();
        let title = if song.is_some() && !from.is_empty() { item_title(&self.audio.context_uri, &from).to_owned() } else { tr("Now Playing").to_owned() };
        text(ui, sub(a, 16., 0., a.width() - 124., 54.), &title, 13., Weight::Semibold, text_color());
        if ghost(ui, "close", sub(a, a.width() - 42., 13., 28., 28.), Icon::Close, 15., tr("Close Now Playing panel"), false) {
            self.toggle_dock(true)
        }
        if song.is_some() && ghost(ui, "grow", sub(a, a.width() - 72., 13., 28., 28.), Icon::ArrowsOut, 15., tr("Open full screen player"), false) {
            self.expand_player()
        }
        if let Some(song) = song.as_ref().filter(|s| s.uri.starts_with("wavly:track:")) {
            if ghost(ui, "card", sub(a, a.width() - 102., 13., 28., 28.), Icon::Share, 15., tr("Share this song"), false) {
                self.share_song(song)
            }
        }
        let body = Rect { min: a.min + vec2(16., 54.), max: a.max - vec2(16., 1.) };
        ui.in_rect("dock-body", body, |ui| {
            ScrollArea::new().id("dock").height(body.height()).fade(0., 14.).show(ui, |ui| {
                ui.spacing = 0.;
                match &song {
                    Some(song) => self.dock_song(ui, song),
                    None => self.dock_idle(ui),
                }
                ui.space(24.)
            })
        })
    }
    fn dock_song(&mut self, ui: &mut Ui, song: &Track) {
        ui.space(4.);
        let w = ui.available_width();
        let z = w.min(258.);
        let a = row(ui, z);
        let art = sub(a, (w - z) * 0.5, 0., z, z);
        self.now_cover(ui, art);
        let r = hit(ui, "art", art, tr("Open full screen player")).0;
        if r.clicked() {
            self.expand_player()
        } else if r.secondary_clicked {
            self.song_menu(ui.ctx)
        }
        ui.space(16.);
        let a = row(ui, 40.);
        let names = w - 108.;
        self.title_line(ui, "dock-title", sub(a, 0., 0., names, 22.), song, 16.5);
        self.artist_line(ui, ui.make_id("dock-by"), sub(a, 0., 22., names, 18.), song, 13.);
        let slot = |n: f32| sub(a, w - 32. - n * 36., 3., 32., 32.);
        ui.painter().fill(slot(2.), Corner::Capsule, Color::white(0.055));
        self.heart(ui, "dock-like", slot(2.), song, 1.);
        let kept = self.is_kept(&song.uri);
        if dot(ui, "dock-keep", slot(1.), if kept { Icon::Check } else { Icon::Download }, if kept { tr("Saved on this device") } else { tr("Download") }) && !kept {
            self.keep(ui.ctx, song)
        }
        if dot(ui, "dock-more", slot(0.), Icon::Ellipsis, tr("Song options")) {
            self.song_menu(ui.ctx)
        }
        ui.space(16.);
        self.lyrics_card(ui, song);
        let next: Vec<_> = self.audio.upcoming.iter().take(4).map(|u| u.track.clone()).collect();
        if !next.is_empty() {
            ui.space(18.);
            let a = row(ui, 24.);
            text(ui, sub(a, 4., 0., 160., 24.), tr("Next in queue"), 13., Weight::Semibold, text_color());
            let label = tr("Open queue");
            let lw = ui.ctx.measure(label, 12., Weight::Medium).x + 2.;
            if link_text_ex(ui, "open-queue", sub(a, w - lw - 4., 0., lw, 24.), label, 12., Weight::Medium, muted_color()).0 {
                self.flip(Pane::Queue)
            }
            ui.space(4.);
            for (n, t) in next.iter().enumerate() {
                if self.small_row(ui, ("next", n), t) {
                    self.player.play_upcoming(n)
                }
            }
        }
        ui.space(16.);
        let a = row(ui, 1.);
        ui.painter().fill(a, 0., Color::white(0.08));
        ui.space(14.);
        let a = row(ui, 22.);
        let format = playback::localized_format(&self.audio.format_label);
        if !format.is_empty() {
            let fw = ui.ctx.measure(&format, 10.5, Weight::Semibold).x + 18.;
            let b = sub(a, 0., 0., fw.min(w), 22.);
            ui.painter().fill(b, 6., Color::white(0.055));
            ui.painter().stroke(b, 6., 1., Color::white(0.07));
            center(ui, b, &format, 10.5, Weight::Semibold, muted_color())
        }
        if let Some(album) = song.album.as_ref().filter(|a| !a.name.is_empty()) {
            ui.space(8.);
            let a = row(ui, 18.);
            if link_text_ex(ui, "from-album", a, &tf("From {label}", &[("label", &album.name)]), 12., Weight::Medium, muted_color()).0 && !album.uri.is_empty() {
                self.open(ui.ctx, &album.uri)
            }
        }
    }
    /// A song in one of the short lists of the dock. Returns whether it was picked.
    fn small_row(&mut self, ui: &mut Ui, key: impl std::hash::Hash, t: &Track) -> bool {
        let b = row(ui, 52.);
        let (r, h) = hit(ui, key, b, &t.title);
        ui.painter().fill(b, 9., Color::white(0.055 * h));
        self.cover(ui, sub(b, 6., 7., 38., 38.), &t.art, false, Icon::Music);
        text(ui, sub(b, 54., 8., b.width() - 60., 18.), &t.title, 13., Weight::Medium, text_color());
        text(ui, sub(b, 54., 26., b.width() - 60., 16.), &t.artist_names, 11., Weight::Medium, muted_color());
        self.v.right_targets.push((b, Menu::track(t.clone(), None)));
        if r.secondary_clicked {
            self.popup(ui.ctx, Menu::track(t.clone(), None))
        }
        r.clicked()
    }
    fn dock_idle(&mut self, ui: &mut Ui) {
        let a = row(ui, 166.);
        ui.painter().fill(a, 16., Color::white(0.05));
        ui.painter().stroke(a, 16., 1., Color::white(0.08));
        let disc = Rect::from_center_size(vec2(a.center().x, a.top() + 44.), vec2(48., 48.));
        ui.painter().fill(disc, Corner::Capsule, Color::white(0.09));
        ui.painter().icon(disc.center(), 24., Icon::Disc, muted_color());
        center(ui, sub(a, 12., 78., a.width() - 24., 20.), tr("Nothing playing yet"), 13., Weight::Semibold, text_color());
        let l = clamp(ui, tr("Pick any song to see its cover, synced lyrics and what comes next."), 12., Weight::Regular, a.width() - 40., 3);
        ui.painter().text(vec2(a.center().x - l.size.x * 0.5, a.top() + 102.), &l, muted_color());
        let recent = self.jobs.api.library.history();
        if !recent.is_empty() {
            ui.space(16.);
            let start = ui.next_pos();
            let tall = 46. + 52. * recent.len().min(4) as f32;
            let card = rect(start.x, start.y, ui.available_width(), tall);
            ui.painter().fill(card, 16., Color::white(0.05));
            ui.painter().stroke(card, 16., 1., Color::white(0.08));
            let a = row(ui, 38.);
            text(ui, sub(a, 14., 6., 140., 24.), tr("Jump back in"), 13., Weight::Semibold, text_color());
            let label = tr("History");
            let lw = ui.ctx.measure(label, 12., Weight::Semibold).x + 2.;
            if link_text_ex(ui, "history", sub(a, a.width() - lw - 14., 6., lw, 24.), label, 12., Weight::Semibold, muted_color()).0 {
                self.go(Route::Recents(0))
            }
            for (n, t) in recent.iter().take(4).enumerate() {
                let picked = ui.padded(vec2(8., 0.), |ui| self.small_row(ui, ("jump", n), t));
                if picked {
                    self.start(tr("Recently Played"), "", &recent, n)
                }
            }
        }
    }
    /// A few lines of the lyrics around the one that is sung. A press seeks to a line.
    fn lyrics_card(&mut self, ui: &mut Ui, song: &Track) {
        const LINES: f32 = 204.;
        let a = row(ui, LINES + 52.);
        let c = self.wash();
        let k = self.extra.theme.meta().wash;
        let mut p = ui.painter();
        p.gradient(a, 15., c.fade(k * 0.55 + 0.08), c.fade(k * 0.24 + 0.04), vec2(0.35, 1.));
        p.fill(a, 15., Color::white(0.03));
        p.stroke(a, 15., 1., Color::white(0.08));
        drop(p);
        text(ui, sub(a, 14., 10., 100., 28.), tr("Lyrics"), 13., Weight::Semibold, text_color());
        let label = tr("Expand");
        let bw = ui.ctx.measure(label, 11., Weight::Semibold).x + 34.;
        let b = sub(a, a.width() - bw - 12., 12., bw, 24.);
        let (r, h) = hit(ui, "expand-lyrics", b, label);
        ui.painter().fill(b, Corner::Capsule, Color::white(0.07 + 0.06 * h));
        text(ui, sub(b, 11., 0., bw, 24.), label, 11., Weight::Semibold, text_color());
        ui.painter().icon(vec2(b.right() - 13., b.center().y), 11., Icon::ChevronRight, text_color());
        if r.clicked() {
            self.flip(Pane::Lyrics)
        }
        let view = sub(a, 8., 46., a.width() - 16., LINES);
        self.verse(ui, view, song, self.audio.position_ms, verse::Size::Card)
    }

    // ----- full screen -----

    /// The player over the whole window: cover and controls, and the lyrics or the queue next to it.
    fn cinema(&mut self, ctx: &mut Context, s: Rect, t: f32) {
        let id = Id::new("cinema");
        let layer = ctx.layer(id, Order::Window);
        ctx.interact(id.with("block"), s, s, layer, Sense::Click);
        let mut ui = Ui::new(ctx, layer, id, s);
        let ui = &mut ui;
        ui.opacity = t;
        let Some(song) = self.audio.now_playing.clone() else {
            self.v.expanded = false;
            self.v.fullscreen = false;
            return;
        };
        // White words over the wave, in light themes too.
        ui.ctx.stay_dark(true);
        ui.painter().fill(s, 0., Color::hex(0x0c0a14));
        let playing = self.audio.is_playing() || self.audio.audio_loading;
        self.art.wave(ui, s, &song.art, &mut self.v.flow, playing);
        let high = s.height() * ui.ctx.pixels_per_point;
        let video = self.video(ui.ctx, &song, high);
        let mode = self.stage_mode();
        let column = mode != stage::Mode::Cover && s.width() >= 760.;
        let theater = video.filter(|_| !column);
        if let Some((image, size, since)) = theater {
            ui.opacity = t * (since * 3.).min(1.) as f32;
            ui.painter().fill(s, 0., Color::hex(0x000001));
            screen::film_in(ui, s, 0., image, size, false);
            let calm = self.undisturbed(ui.ctx);
            ui.opacity = t * (1. - ui.ctx.animate_bool(id.with("calm"), calm, Tuning::SMOOTH));
            let veil = Color::hex(0x000001);
            ui.painter().gradient(sub(s, 0., 0., s.width(), 110.), 0., veil.fade(0.55), veil.fade(0.), vec2(0., 1.));
            ui.painter().gradient(sub(s, 0., s.height() - 260., s.width(), 260.), 0., veil.fade(0.), veil.fade(0.78), vec2(0., 1.))
        }
        let top = if cfg!(windows) && !self.v.fullscreen { STRIP } else { GAP };
        if plain(ui, "leave", sub(s, 20., top + 8., 32., 32.), Icon::Close, 19., tr("Close player"), 0.65) {
            self.expand_player()
        }
        let (i, label) = if self.v.fullscreen { (Icon::ArrowsIn, tr("Leave full screen")) } else { (Icon::ArrowsOut, tr("Full screen")) };
        if plain(ui, "full", sub(s, s.width() - 52., top + 8., 32., 32.), i, 18., label, 0.65) {
            self.full_screen()
        }
        if song.uri.starts_with("wavly:track:") && plain(ui, "card", sub(s, s.width() - 92., top + 8., 32., 32.), Icon::Share, 18., tr("Share this song"), 0.65) {
            self.share_song(&song)
        }
        if video.is_some() {
            if let Some((now, all)) = self.video_heights().filter(|h| h.1.len() > 1) {
                let b = sub(s, s.width() - 156., top + 10., 54., 28.);
                let name = screen::height_name(now);
                let (r, h) = hit(ui, "video-height", b, tr("Video quality"));
                ui.painter().fill(b, 8., Color::white(0.12 + 0.1 * h));
                center(ui, b, &name, 11., Weight::Bold, Color::white(0.8));
                self.v.screen.heights = (b, all);
                if r.clicked() {
                    ui.ctx.toggle_popup(screen::menu_id())
                }
            }
        }
        let z = (s.width() * 0.32).min(s.height() - 330.).clamp(160., 720.);
        let gap = (s.width() * 0.07).clamp(48., 144.);
        let words = (s.width() * 0.38).min(s.width() - z - gap - 96.);
        let left = if column { (s.width() - z - gap - words) * 0.5 } else { (s.width() - z) * 0.5 };
        // The cover, 28 of air, the names, the line with its times, and the buttons.
        let below = (s.height() * 0.032).clamp(20., 32.);
        let tall = z + below + 44. + 14. + 32. + (s.height() * 0.016).clamp(8., 16.) + 56.;
        let high = if theater.is_some() { s.bottom() - 26. - tall } else { s.top() + (s.height() - tall) * 0.5 + 6. };
        let a = rect(s.left() + left, high, z, tall);
        let art = sub(a, 0., 0., z, z);
        // The cover steps back a little while the music is paused.
        let rest = ui.ctx.animate_bool(id.with("rest"), !playing, Tuning::SMOOTH);
        let shown = art.shrink(z * 0.04 * rest);
        if theater.is_none() {
            self.now_cover(ui, shown);
            if let Some((image, size, _)) = video {
                screen::film_in(ui, shown, cover_radius(shown.width()), image, size, true)
            }
        }
        let r = hit(ui, "art", art, if self.audio.is_playing() { tr("Pause") } else { tr("Play") }).0;
        if r.clicked() {
            self.toggle()
        } else if r.secondary_clicked {
            self.song_menu(ui.ctx)
        }
        let b = sub(a, 0., z + below, z, 44.);
        let names = z - 126.;
        self.title_line(ui, "big-title", sub(b, 0., 0., names, 24.), &song, 17.);
        self.artist_line(ui, ui.make_id("big-by"), sub(b, 0., 23., names, 20.), &song, 15.);
        let slot = |n: f32| sub(b, z - 32. - n * 42., 6., 32., 32.);
        ui.painter().fill(slot(2.), Corner::Capsule, Color::white(0.1));
        self.heart(ui, "big-like", slot(2.), &song, 1.);
        let kept = self.is_kept(&song.uri);
        if dot(ui, "big-keep", slot(1.), if kept { Icon::Check } else { Icon::Download }, if kept { tr("Saved on this device") } else { tr("Download") }) && !kept {
            self.keep(ui.ctx, &song)
        }
        self.v.more = slot(0.);
        if dot(ui, "big-more", slot(0.), Icon::Ellipsis, tr("More controls")) {
            ui.ctx.toggle_popup(Self::more_id())
        }
        self.thin_progress(ui, sub(a, 0., z + below + 58., z, 32.), true);
        self.big_controls(ui, vec2(a.center().x, a.bottom() - 28.), z.min(315.));
        if column {
            let w = rect(a.right() + gap, top + 56., words, s.bottom() - top - 56. - 64.);
            match mode {
                stage::Mode::Queue => ui.in_rect("big-queue", w, |ui| { ui.spacing = 8.; self.queue(ui) }),
                _ => self.verse(ui, w, &song, self.audio.position_ms, verse::Size::Cinema),
            }
        }
        let y = s.bottom() - 52.;
        for (x, i, label, this) in [(20., Icon::Lyrics, "Lyrics", stage::Mode::Lyrics), (s.width() - 92., Icon::ListDots, "Up Next", stage::Mode::Queue)] {
            let on = mode == this;
            if plain(ui, label, rect(s.left() + x, y, 32., 32.), i, 18., tr(label), if on { 0.94 } else { 0.65 }) {
                self.v.stage.mode = if on { stage::Mode::Cover } else { this };
                self.v.screen.picked = true
            }
        }
        self.speaker(ui, rect(s.right() - 52., y, 32., 32.));
        if column && mode == stage::Mode::Lyrics {
            self.lyric_tools(ui, rect(s.left() + 60., y - 2., 236., 36.), &song)
        }
        ui.opacity = 1.;
        ui.ctx.stay_dark(false)
    }
    /// The buttons below the big cover: large signs without faces, spread over `w`.
    fn big_controls(&mut self, ui: &mut Ui, mid: Vec2, w: f32) {
        let a = self.audio.clone();
        let step = (w - 36.) / 4.;
        let at = |n: f32, z: f32| Rect::from_center_size(mid + vec2(n * step, 0.), Vec2::splat(z));
        let (repeat, repeats) = match a.repeat {
            RepeatMode::Off => (Icon::Repeat, tr("Repeat is off")),
            RepeatMode::Context => (Icon::Repeat, tr("Repeating all")),
            RepeatMode::Track => (Icon::RepeatOne, tr("Repeating this song")),
        };
        let toggle = |on: bool| if on { 0.94 } else { 0.44 };
        if plain(ui, "shuffle", at(-2., 36.), Icon::Shuffle, 21., tr("Shuffle"), toggle(a.shuffle)) {
            self.toggle_shuffle_active()
        }
        if plain(ui, "repeat", at(2., 36.), repeat, 21., repeats, toggle(a.repeat != RepeatMode::Off)) {
            self.cycle_repeat_active()
        }
        for (n, i, label, by) in [(-1., Icon::Backward, "Previous", -1), (1., Icon::Forward, "Next", 1)] {
            if plain(ui, label, at(n, 48.), i, 34., tr(label), 0.94) {
                self.skip(by)
            }
        }
        if a.audio_loading || self.v.pending_play.is_some() {
            spinner(ui, mid, 0.9)
        } else {
            let (i, label) = if a.is_playing() { (Icon::Pause, tr("Pause")) } else { (Icon::Play, tr("Play")) };
            if plain(ui, "play", at(0., 56.), i, 38., label, 0.94) {
                self.toggle()
            }
        }
    }
}
