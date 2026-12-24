//! Keys, dialogs, the page with its transitions, and the search field. `frame.rs` lays the window out.
use super::*;
use rust_glass::paint::Feather;

const ZOOM_NEEDS_ROOM: &str = "Make the window larger to zoom in further.";

impl Desk {
    /// Closes the topmost thing, one per press.
    fn escape(&mut self, ctx: &mut Context) {
        if self.updater.visible() {
            let now = ctx.time;
            self.updater.dismiss(now);
            ctx.set_focus(None)
        } else if self.v.import.is_some() || self.v.share.is_some() || self.v.account.sheet.is_some() || self.v.lyric_sheet {
            self.v.lyric_sheet = false;
            self.v.import = None;
            self.v.share = None;
            self.v.account.sheet = None;
            ctx.set_focus(None)
        } else if ctx.close_popups() {
        } else if self.v.search_history_open {
            self.v.search_history_open = false;
            ctx.set_focus(None)
        } else if self.v.searching || !self.v.query.is_empty() && !self.v.expanded {
            self.leave_search(ctx)
        } else if self.v.editing {
            ctx.set_focus(None)
        } else if self.ab_available() && self.audio.ab_repeat != wavly_player::AbRepeat::Off {
            self.ab_action(wavly_player::AbRepeatAction::Clear);
        } else if self.v.fullscreen {
            self.v.fullscreen = false
        } else if self.v.pane != Pane::None {
            self.v.pane = Pane::None
        } else if self.v.expanded {
            self.v.expanded = false
        }
        self.v.editing = false
    }
    /// Clears the search, and leaves its results for the page it began on.
    fn leave_search(&mut self, ctx: &mut Context) {
        self.v.query.clear();
        self.v.search_at = None;
        self.v.searching = false;
        ctx.set_focus(None);
        if matches!(self.route, Route::Search(_)) && !self.v.past.is_empty() {
            self.history_back()
        }
    }
    fn keys(&mut self, ctx: &mut Context) {
        if !ctx.input.keys.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
        let command = |ctx: &mut Context, k: Key| {
            let keys = &mut ctx.input.keys;
            let count = keys.len();
            keys.retain(|(key, m)| !(*key == k && m.command));
            keys.len() != count
        };
        // A window that became too small shows less than the chosen zoom, so a step can change nothing.
        let (at, before): (f64, f32) = ctx.get(Id::new("zoomed"));
        if ctx.time > at && before > 0. {
            ctx.set(Id::new("zoomed"), (0f64, 0f32));
            if before == ctx.pixels_per_point {
                ctx.toast(Some(Icon::Info), tr(ZOOM_NEEDS_ROOM))
            }
        }
        if ctx.input.take_key(Key::Escape) {
            self.escape(ctx);
            return;
        }
        if self.updater.visible() || self.v.import.is_some() || self.v.share.is_some() || self.v.account.sheet.is_some() || self.v.lyric_sheet {
            return;
        }
        // Plus takes Shift on most keyboards, so its key counts without it too.
        for (key, by) in [('+', 1), ('=', 1), ('-', -1), ('_', -1), ('0', 0)] {
            if command(ctx, Key::Char(key)) {
                self.rescale(ctx, by)
            }
        }
        if ctx.input.take_key(Key::F11) {
            ctx.close_popups();
            self.full_screen()
        }
        // Where words are the step, a text field keeps these.
        let editing = self.v.editing;
        let alt = |ctx: &mut Context, k: Key| {
            let keys = &mut ctx.input.keys;
            let count = keys.len();
            keys.retain(|(key, m)| editing || !(*key == k && m.alt && !m.command && !m.shift));
            keys.len() != count
        };
        if !editing && (ctx.input.take_back() || alt(ctx, Key::Left)) {
            ctx.close_popups();
            self.history_back();
            return;
        }
        if !editing && (ctx.input.take_forward() || alt(ctx, Key::Right)) {
            ctx.close_popups();
            self.history_forward();
            return;
        }
        if command(ctx, Key::Char('f')) || command(ctx, Key::Char('k')) {
            self.v.focus_search = true;
            self.v.expanded = false;
            self.v.fullscreen = false
        }
        if self.v.editing {
            return;
        }
        if self.can_mini_player() {
            let before = ctx.input.keys.len();
            ctx.input.keys.retain(|(key, m)| !(*key == Key::Char('m') && m.command && m.shift));
            if ctx.input.keys.len() != before {
                self.v.mini_requested = true;
                return;
            }
        }
        let shift = |ctx: &mut Context, k: Key| {
            let keys = &mut ctx.input.keys;
            let count = keys.len();
            keys.retain(|(key, m)| !(*key == k && m.shift && !m.command));
            keys.len() != count
        };
        let seconds = 5 * (shift(ctx, Key::Right) as i64 - shift(ctx, Key::Left) as i64);
        self.seek_by(ctx, seconds * 1000);
        if ctx.input.take_key(Key::Space) {
            self.toggle()
        }
        if command(ctx, Key::Char('s')) {
            self.toggle_shuffle_active()
        }
        if command(ctx, Key::Char('r')) {
            self.cycle_repeat_active()
        }
        let plain = |ctx: &mut Context, k: Key| {
            let keys = &mut ctx.input.keys;
            let count = keys.len();
            keys.retain(|(key, m)| !(*key == k && !m.command && !m.alt));
            keys.len() != count
        };
        if plain(ctx, Key::Char('l')) {
            if self.v.expanded {
                self.show_words()
            } else {
                self.flip(Pane::Lyrics)
            }
        }
        if plain(ctx, Key::Char('q')) {
            self.flip(Pane::Queue)
        }
        if command(ctx, Key::Left) {
            self.skip(-1)
        }
        if command(ctx, Key::Right) {
            self.skip(1)
        }
        if command(ctx, Key::Up) {
            self.set_volume_active((self.audio.volume + 0.05).min(1.))
        }
        if command(ctx, Key::Down) {
            self.set_volume_active((self.audio.volume - 0.05).max(0.))
        }
        if plain(ctx, Key::Char('m')) {
            self.mute()
        }
    }
    /// Makes the interface a step larger or smaller, or with 0 as large as usual.
    pub fn rescale(&mut self, ctx: &mut Context, by: i8) {
        let now = self.extra.zoom.clamp(-ZOOM_STEPS, ZOOM_STEPS);
        let next = if by == 0 { 0 } else { (now + by).clamp(-ZOOM_STEPS, ZOOM_STEPS) };
        let room = ctx.screen.size() * (zoom(now) / zoom(next));
        // A tiled window can be smaller than the smallest one. The usual size and less still fit it.
        if by > 0 && next > 0 && (room.x < MIN_SIZE.0 || room.y < MIN_SIZE.1) {
            ctx.toast(Some(Icon::Info), tr(ZOOM_NEEDS_ROOM));
        } else if next != now {
            ctx.set(Id::new("zoomed"), (ctx.time, if next > 0 { ctx.pixels_per_point } else { 0. }));
            self.extra.zoom = next;
            self.save();
            ctx.request_repaint()
        }
    }
    /// Starts a frame: shortcuts and the release notes. Returns whether the notes are up.
    fn begin(&mut self, ctx: &mut Context) -> bool {
        self.v.right_targets.clear();
        let show_news = self.news.as_ref().is_some_and(|news| {
            news.visible()
                || (matches!(self.route, Route::Home(_))
                    && self.pages.contains_key(&self.route)
                    && !self.v.expanded
                    && !self.v.editing
                    && self.v.menu.is_none()
                    && !self.updater.visible()
                    && !ctx.any_active())
        });
        if show_news {
            ctx.set_focus(None);
        } else if self.v.menu.is_none() {
            self.keys(ctx);
        }
        self.v.editing = false;
        show_news
    }
    /// Blurred artwork behind everything.
    fn backdrop(&mut self, ctx: &mut Context, g: ImageId) {
        let p = self.pages.get(&self.route).cloned();
        let color = self
            .audio
            .now_playing
            .as_ref()
            .and_then(|t| t.color.or_else(|| self.art.color(&t.art)));
        let hint = p.as_deref().and_then(Page::color);
        let wall = self
            .audio
            .now_playing
            .as_ref()
            .map(|t| &t.art)
            .filter(|a| !a.sources.is_empty())
            .or_else(|| match p.as_deref() {
                Some(Page::Home(h)) => h
                    .sections
                    .iter()
                    .flat_map(|s| &s.cards)
                    .find(|c| !c.art.sources.is_empty())
                    .map(|c| &c.art),
                Some(Page::Artist(a)) => Some(&a.art),
                Some(Page::Album(a)) => Some(&a.art),
                Some(Page::List(a)) => Some(&a.art),
                _ => None,
            });
        self.art.wallpaper(
            ctx,
            wall.filter(|_| !self.extra.plain),
            g,
            hint.or(color).unwrap_or(0x9a60ac),
            self.look.light,
        );
    }
    pub fn shell(&mut self, ctx: &mut Context, g: ImageId) {
        let show_news = self.begin(ctx);
        self.look.apply(ctx);
        self.extra.theme.meta().apply(ctx, self.extra.solid);
        css::apply_to_context(ctx, ACCENT);
        self.backdrop(ctx, g);
        self.layout(ctx);
        self.overlays(ctx, show_news);
    }
    /// Menus and dialogs, above whatever the layout has drawn.
    fn overlays(&mut self, ctx: &mut Context, show_news: bool) {
        self.menu(ctx);
        self.account_sheet(ctx);
        self.lyric_sheet(ctx);
        self.share_sheet(ctx);
        self.import_sheet(ctx);
        if show_news {
            if self.news.as_mut().is_some_and(|news| news.show(ctx)) {
                self.news = None;
                ctx.request_repaint();
            }
        } else {
            self.updater.show(ctx, self.extra.reduce);
            // Once, and not over anything else. The settings have it too.
            #[cfg(windows)]
            if !self.extra.asked_older && self.v.menu.is_none() && !cfg!(test) {
                self.extra.asked_older = true;
                self.save();
                if let Some(older) = crate::setup::older::find() {
                    self.popup(ctx, menus::Menu::Older(older.version))
                }
            }
            if self.v.menu.is_none() && !cfg!(test) {
                self.updater.look()
            }
        }
    }
    /// The page of the current route with its transitions, in `stage`. It is `body` wide, shows
    /// only inside `view`, and `insets` keep room above and below it.
    pub fn content(&mut self, ctx: &mut Context, stage: Rect, body: Rect, view: Rect, insets: (f32, f32)) {
        let fade = (0., 0.);
        let p = self.pages.get(&self.route).cloned();
        if let Some(m) = self.v.cover_morph.clone() {
            let ready = p.is_some();
            let x = if m.at >= 0. {
                ((ctx.time - m.at).max(0.) / MORPH_DURATION).clamp(0., 1.) as f32
            } else {
                0.
            };
            let fade = if ready {
                if self.v.page_in_at > 0. {
                    ((ctx.time - self.v.page_in_at) / MORPH_DURATION).clamp(0., 1.) as f32
                } else {
                    x
                }
            } else {
                0.
            };
            if m.at >= 0. && x >= 1. && ready && fade >= 1. {
                self.v.cover_morph = None;
            }
        }
        let transition = self.v.transition;
        let reveal = matches!(transition, Transition::Reveal);
        if reveal && self.v.entered < 0. {
            self.v.entered = ctx.time;
        }
        let t = if ctx.theme.reduce_motion || !reveal {
            0.
        } else {
            (1. - ((ctx.time - self.v.entered) as f32 / PAGE_FADE as f32).clamp(0., 1.)).powi(3)
        };
        let slide = match transition {
            Transition::Slide(_) | Transition::Morph
                if !ctx.theme.reduce_motion =>
            {
                if self.v.transition_at < 0. {
                    self.v.transition_at = ctx.time;
                }
                let morph = matches!(transition, Transition::Morph);
                let sign = match transition {
                    Transition::Slide(s) => s,
                    _ => 0.,
                };
                let x = ((ctx.time - self.v.transition_at).max(0.) as f32
                    / if morph { MORPH_DURATION as f32 } else { 0.24 })
                .clamp(0., 1.);
                let ease_out = |v: f32| {
                    let v = v.clamp(0., 1.);
                    1. - (1. - v).powi(3)
                };
                let smooth = |v: f32| {
                    let v = v.clamp(0., 1.);
                    v * v * (3. - 2. * v)
                };
                let (out, inn) = if morph {
                    (smooth(x / 0.72), ease_out(x))
                } else {
                    (ease_out(x / 0.26), ease_out((x - 0.20) / 0.80))
                };
                if x < 1. {
                    ctx.request_repaint();
                }
                Some((
                    if morph { 0. } else { sign },
                    out,
                    inn,
                ))
            }
            _ => None,
        };
        let (mut new_dy, old_dy, slide_a, old_a) = match slide {
            Some((sign, out, inn)) => (sign * 12. * (1. - inn), -sign * 8. * out, inn, 1. - out),
            None => (0., 0., 1., 0.),
        };
        let mut new_dx = 0.;
        // A page that opens from a card comes in from the side, under the flying cover.
        if matches!(transition, Transition::Morph) && slide.is_some() {
            new_dx = 19. * (1. - slide_a);
            new_dy = 0.;
        }
        let page_in = if matches!(transition, Transition::Morph) && self.v.page_in_at > 0. {
            let v = ((ctx.time - self.v.page_in_at) / MORPH_DURATION).clamp(0., 1.) as f32;
            if v < 1. {
                ctx.request_repaint();
            }
            1. - (1. - v).powi(3)
        } else {
            1.
        };
        if t > 0. {
            ctx.request_repaint()
        }
        let hero = Self::hero_slot(body, insets.0);
        let mut page_scroll = 0.;
        // Between the library and the page a cover flies over the glass, not under it.
        let over = self.v.cover_morph.as_ref().is_some_and(|m| [m.from, m.to].iter().any(|r| r.width() > 1. && r.left() < stage.left()));
        region(ctx, "content", body, |ui| {
            ui.clip = view;
            ui.mask = ui.painter().add_mask(stage, frame::RADIUS, false, Feather::default());
            if let Some((_, _, inn)) = slide {
                if old_a > 0.001 {
                    if let Some(old_route) = self.v.prev_route.clone() {
                        let old_page = self.v.prev_page.clone();
                        if old_page.is_some() || old_route == Route::Settings {
                            let base_opacity = 1. - t;
                            ui.add_enabled(false, |ui| {
                                ui.opacity = (base_opacity * old_a).clamp(0., 1.);
                                self.v.rendering_old = true;
                                self.page_view(
                                    ui,
                                    &old_route,
                                    old_page.as_deref(),
                                    body.translate(vec2(0., old_dy)),
                                    insets,
                                    fade,
                                );
                                self.v.rendering_old = false;
                            });
                        }
                    }
                }
                if inn >= 1. {
                    self.v.prev_page = None;
                    self.v.prev_route = None;
                }
            }
            ui.opacity = (1. - t) * slide_a * page_in;
            let route = self.route.clone();
            page_scroll = self.page_view(
                ui,
                &route,
                p.as_deref(),
                body.translate(vec2(new_dx, new_dy)),
                insets,
                fade,
            );
            ui.opacity = 1.;
            if !over {
                self.draw_cover_morph(ui, Some(view), hero, p.is_some(), page_scroll)
            }
            // Shelves melt into the panel behind the player.
            let m = self.extra.theme.meta();
            let floor = m.paint(m.panel).fade(if self.extra.solid { 1. } else { 0.7 });
            ui.painter().gradient(rect(view.left(), view.bottom() - 108., view.width(), 108.), 0., floor.fade(0.), floor, vec2(0., 0.75));
        });
        if over {
            let id = Id::new("flying-cover");
            let (layer, all) = (ctx.layer(id, Order::Window), ctx.screen);
            self.draw_cover_morph(&mut Ui::new(ctx, layer, id, all), None, hero, p.is_some(), page_scroll)
        }
        let spinner_alpha = if let Some(done) = self.v.loading_done {
            let v = ((ctx.time - done) / SPINNER_FADE).clamp(0., 1.) as f32;
            if v >= 1. {
                self.v.loading_done = None;
                self.v.loading_out_from = 0.;
                0.
            } else {
                ctx.request_repaint();
                self.v.loading_out_from * (1. - v * v * (3. - 2. * v))
            }
        } else if p.is_none() {
            if let Some(since) = self.v.loading_since {
                let v = ((ctx.time - since) / SPINNER_FADE).clamp(0., 1.) as f32;
                if v < 1. {
                    ctx.request_repaint();
                }
                1. - (1. - v).powi(3)
            } else {
                0.
            }
        } else {
            0.
        };
        if spinner_alpha > 0.002 && !ctx.theme.reduce_motion {
            region(ctx, "loading", body, |ui| {
                spinner(ui, body.center(), spinner_alpha)
            });
        }
    }
    /// The search field. While one types it offers searches and songs; results come with Enter.
    pub fn search_box(&mut self, ui: &mut Ui, w: f32, hint: &str) {
        let free = self.v.menu.is_none() && self.v.import.is_none();
        let typed = self.v.query.trim().to_owned();
        if self.v.searching && self.v.search_history_open && !typed.is_empty() && free {
            let count = self.v.offers.queries.len() + self.v.offers.cards.len();
            if ui.ctx.input.take_key(Key::Down) && count > 0 {
                self.v.chosen = Some(self.v.chosen.map_or(0, |n| (n + 1).min(count - 1)))
            }
            if ui.ctx.input.take_key(Key::Up) {
                self.v.chosen = self.v.chosen.and_then(|n| n.checked_sub(1))
            }
        }
        let submit = ui.ctx.input.key(Key::Enter) && free;
        let r = ui.add(TextEdit::new(&mut self.v.query).search().hint(hint).width(w));
        ui.ctx.access_label(r.id, tr("Search"));
        self.v.search_rect = r.rect;
        if std::mem::take(&mut self.v.focus_search) {
            ui.ctx.set_focus(Some(r.id));
            ui.ctx.request_repaint()
        }
        let had = std::mem::replace(&mut self.v.searching, r.focused);
        self.v.editing |= r.focused;
        let q = self.v.query.trim().to_owned();
        if r.focused && (!had || r.changed) {
            self.v.search_history_open = true;
            self.v.chosen = None;
            self.v.search_at = Some(ui.ctx.time + if r.changed { 0.15 } else { 0. });
            if q.is_empty() {
                (self.v.offers, self.v.offered) = Default::default()
            }
        }
        if let Some(at) = self.v.search_at {
            if ui.ctx.time < at {
                ui.ctx.request_repaint_after(Duration::from_secs_f64(at - ui.ctx.time))
            } else {
                self.v.search_at = None;
                if !q.is_empty() && self.v.offered != q {
                    self.v.offered = q.clone();
                    self.jobs.offers(q.clone())
                }
            }
        }
        // Enter takes the focus away, so what counts is that it was here.
        if submit && had {
            match self.v.chosen {
                Some(n) if self.v.search_history_open => self.take_offer(ui.ctx, n),
                _ => self.search_for(ui.ctx, q),
            }
        }
    }
    fn search_for(&mut self, ctx: &mut Context, q: String) {
        if q.is_empty() {
            return;
        }
        self.v.search_history_open = false;
        self.v.search_at = None;
        ctx.set_focus(None);
        match Route::link(&q) {
            Some(route) => self.go(route),
            None => {
                self.extra.remember(&q);
                self.go(Route::Search(q))
            }
        }
    }
    /// The `n`-th line below the field: a search, or a song, artist or album to go to at once.
    fn take_offer(&mut self, ctx: &mut Context, n: usize) {
        let offers = &self.v.offers;
        if let Some((typed, rest)) = offers.queries.get(n) {
            let q = format!("{typed}{rest}");
            return self.search_for(ctx, q);
        }
        let Some(c) = offers.cards.get(n - offers.queries.len()).cloned() else { return };
        self.v.search_history_open = false;
        self.v.search_at = None;
        ctx.set_focus(None);
        self.remember_history(recent_item_from_card(&c));
        self.choose(ctx, &c, false)
    }
    /// Below the search field: what fits the text in it, or what was opened from it before.
    pub fn search_panel(&mut self, ctx: &mut Context) {
        if self.v.query.trim().is_empty() {
            return self.recent_searches(ctx);
        }
        const SEARCH: f32 = 34.;
        const CARD: f32 = 54.;
        let (queries, cards) = (self.v.offers.queries.clone(), self.v.offers.cards.clone());
        let field = self.v.search_rect;
        let rule = if queries.is_empty() || cards.is_empty() { 0. } else { 13. };
        let tall = queries.len() as f32 * SEARCH + rule + cards.len() as f32 * CARD + 12.;
        let w = field.width().clamp(340., 560.);
        let x = (field.center().x - w * 0.5).clamp(frame::GAP, (ctx.screen.right() - w - frame::GAP).max(frame::GAP));
        let top = field.bottom() + 8.;
        let panel = rect(x, top, w, tall.min(ctx.screen.bottom() - top - frame::GAP));
        self.close_search_panel(ctx, panel);
        let open = self.v.search_history_open && tall > 13.;
        let t = ctx.animate_bool(Id::new("search-offers"), open, Tuning::SNAP);
        if t <= 0.001 {
            return;
        }
        let mut taken = None;
        Panel::new("search-offers", panel).presence(t).order(Order::Window).padding(6.).corner(frame::RADIUS).show(ctx, |ui| {
            ui.opacity *= t;
            ui.enabled = open;
            ui.spacing = 0.;
            let h = ui.available_height();
            ScrollArea::new().id("offers").height(h).show(ui, |ui| {
                // Follows the pointer, but only when that moves: the arrow keys lead as well.
                let moved = ui.ctx.input.delta != Vec2::ZERO;
                let mut line = |d: &mut Self, ui: &mut Ui, n: usize, h: f32, label: &str| {
                    let b = row(ui, h);
                    let r = hit(ui, ("offer", n), b, label).0;
                    if r.hovered && moved { d.v.chosen = Some(n) }
                    if d.v.chosen == Some(n) { ui.painter().fill(b, 9., Color::white(0.09)) }
                    if r.clicked() { taken = Some(n) }
                    b
                };
                for (n, (typed, rest)) in queries.iter().enumerate() {
                    let b = line(self, ui, n, SEARCH, &format!("{typed}{rest}"));
                    ui.painter().icon(vec2(b.left() + 17., b.center().y), 14., Icon::Search, muted_color());
                    let w = ui.ctx.measure(typed, 13., Weight::Medium).x.min(b.width() - 48.);
                    text(ui, sub(b, 36., 0., w + 1., SEARCH), typed, 13., Weight::Medium, text_color());
                    text(ui, sub(b, 36. + w, 0., b.width() - 44. - w, SEARCH), rest, 13., Weight::Regular, muted_color())
                }
                if rule > 0. {
                    let a = row(ui, rule);
                    ui.painter().fill(rect(a.left() + 4., a.center().y, a.width() - 8., 1.), 0., Color::white(0.08))
                }
                for (i, c) in cards.iter().enumerate() {
                    let b = line(self, ui, queries.len() + i, CARD, &c.title);
                    self.cover(ui, sub(b, 6., 6., 42., 42.), &c.art, c.round, Icon::Music);
                    text(ui, sub(b, 60., 9., b.width() - 70., 19.), &c.title, 13., Weight::Medium, text_color());
                    let kind = match c.kind { EntityKind::Track => tr("Song"), EntityKind::Artist => tr("Artist"), _ => "" };
                    let line = i18n::subtitle(&c.subtitle);
                    let line = [kind, if c.kind == EntityKind::Artist { "" } else { &line }].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                    text(ui, sub(b, 60., 28., b.width() - 70., 17.), &line, 11.5, Weight::Regular, muted_color())
                }
            })
        });
        if let Some(n) = taken {
            self.take_offer(ctx, n)
        }
    }
    /// A press beside the field and its panel closes the panel, and so does leaving the field.
    fn close_search_panel(&mut self, ctx: &Context, panel: Rect) {
        let (i, field) = (&ctx.input, self.v.search_rect);
        let outside = i.pressed && i.pointer.is_some_and(|p| !panel.contains(p) && !field.contains(p));
        let left = !self.v.searching && !i.down && !i.pressed && !i.released;
        if outside || left || !i.focused || self.v.fullscreen {
            self.v.search_history_open = false
        }
    }
    /// What was opened from the search before, below its field while that is empty.
    fn recent_searches(&mut self, ctx: &mut Context) {
        const LINE: f32 = 52.;
        let t = ctx.animate_bool(Id::new("recent-searches"), self.v.search_history_open, Tuning::SNAP);
        if t <= 0.001 && !self.v.search_history_open {
            return;
        }
        let field = self.v.search_rect;
        let items = self.history_items().to_vec();
        let w = field.width().clamp(380., 560.);
        let top = field.bottom() + 12.;
        let tall = 32. + items.len().max(1) as f32 * LINE + 44. + 24.;
        let x = (field.left() - 12.).clamp(frame::GAP, (ctx.screen.right() - w - frame::GAP).max(frame::GAP));
        let panel = rect(x, top, w, tall.min(ctx.screen.bottom() - top - frame::GAP));
        self.close_search_panel(ctx, panel);
        let open = self.v.search_history_open;
        let (mut gone, mut clear, mut browse) = (None, false, false);
        let mut opened: Option<(RecentItem, Rect)> = None;
        Panel::new("recent-searches", panel).presence(t).order(Order::Window).padding(12.).corner(frame::RADIUS).show(ctx, |ui| {
            ui.opacity *= t;
            ui.enabled = open;
            ui.spacing = 0.;
            let a = row(ui, 32.);
            text(ui, sub(a, 8., 0., a.width() - 16., 28.), tr("Recent searches"), 13., Weight::Semibold, muted_color());
            if items.is_empty() {
                let a = row(ui, LINE);
                text(ui, sub(a, 8., 0., a.width() - 16., 32.), tr("What you open from the search shows up here"), 13., Weight::Regular, muted_color())
            } else {
                let h = ui.available_height() - 44.;
                ScrollArea::new().id("recent").height(h).fade(4., 14.).show_rows(ui, LINE, items.len(), |ui, range| {
                    for i in range {
                        let item = &items[i];
                        let b = row(ui, LINE);
                        let title = item_title(&item.uri, &item.title);
                        let (r, _) = hit(ui, ("recent", &item.uri), b, title);
                        let inside = ui.ctx.input.pointer.is_some_and(|p| b.contains(p) && ui.clip.contains(p));
                        let h = ui.ctx.animate_bool(r.id.with("inside"), inside, Tuning::SNAP);
                        ui.painter().fill(b, 12., Color::white(0.08 * h));
                        let round = item.kind == EntityKind::Artist;
                        let art = sub(b, 6., 6., 40., 40.);
                        self.cover(ui, art, &item.art, round, Icon::Music);
                        text(ui, sub(b, 58., 6., b.width() - 104., 22.), title, 13., Weight::Semibold, text_color());
                        text(ui, sub(b, 58., 28., b.width() - 104., 18.), &i18n::subtitle(&item.subtitle), 12.5, Weight::Regular, muted_color());
                        let old = ui.opacity;
                        ui.opacity *= h;
                        if icon(ui, ("forget", &item.uri), sub(b, b.width() - 42., 9., 34., 34.), Icon::Close, tr("Remove from recent searches"), false) {
                            gone = Some(item.uri.clone())
                        } else if r.clicked() {
                            opened = Some((item.clone(), art))
                        }
                        ui.opacity = old;
                    }
                })
            }
            let a = sub(ui.available(), 0., 8., ui.available_width(), 32.);
            browse = chip(ui, "browse", sub(a, 6., 0., 142., 32.), tr("Browse categories"), 13., false);
            clear = !items.is_empty() && chip(ui, "clear", sub(a, 156., 0., 64., 32.), tr("Clear"), 13., false)
        });
        if let Some(uri) = gone {
            self.remove_history_item(&uri)
        }
        if clear {
            self.clear_history()
        }
        if browse {
            ctx.set_focus(None);
            self.go(Route::Search(String::new()))
        }
        if let Some((item, from)) = opened {
            ctx.set_focus(None);
            match Route::link(&item.uri) {
                Some(route) => {
                    let round = item.kind == EntityKind::Artist;
                    if !self.morph_open_overlay(route.clone(), item.art, round, Icon::Music, from) {
                        self.go(route)
                    }
                }
                None => self.go(Route::Search(item.title)),
            }
        }
    }
}
