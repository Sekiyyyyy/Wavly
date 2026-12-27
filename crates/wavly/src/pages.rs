//! Pages: what a playlist, an album, a person or a search result looks like.
use super::*;
use changes::Change;
use library::{readable, Rows};
use menus::Menu;
use rust_glass::widgets::scroll::{restore_scroll_offset, scroll_offset, scroll_position, scroll_to};
use std::hash::Hash;

/// Lines of a table get no longer than this on a very wide window.
const PAGE: f32 = 2200.;
/// Settings and other pages of text and switches.
const TEXT: f32 = 880.;
/// Height of a page head, which is also its cover.
const HEAD: f32 = 176.;
const TIGHT_HEAD: f32 = 120.;
/// Space between covers, and the height of the two lines below them.
pub const TILE_GAP: f32 = 20.;
pub const TILE_TEXT: f32 = 44.;
/// Below this width a page gives its covers up to keep names readable.
pub const TIGHT: f32 = 440.;
const SEARCH_FILTERS: &[&str] = &["All", "Songs", "Videos", "Albums", "Artists", "Playlists"];

/// What the head of a playlist, album, artist or song says.
struct Head<'a> {
    title: &'a str,
    /// Known facts only, so a missing year leaves no gap behind.
    facts: Vec<String>,
    text: String,
    art: &'a ImageSet,
    artists: &'a [ArtistRef],
    /// Who made the playlist, when that is somebody else.
    owner: &'a str,
    round: bool,
    /// What it is, in small letters over the title.
    kind: &'static str,
    liked: bool,
    /// What saving this page stores. `None` when it cannot be saved.
    saves: Option<LibraryKind>,
    own: bool,
    /// Playlist page URI when this page can be downloaded for offline listening.
    download: Option<&'a str>,
    rows: Rows<'a>,
}
impl<'a> Head<'a> {
    fn of(p: &'a Page) -> Option<Self> {
        let count = |n: u64, one: &str, many: &str| {
            let count = format_count(n);
            tf(if n == 1 { one } else { many }, &[("count", &count)])
        };
        let long = |ms: u64| if ms < 60_000 { String::new() } else { format_duration_long(ms) };
        let (name, uri, tracks) = p.playback()?;
        let mut h = Head {
            title: name,
            facts: Vec::new(),
            text: String::new(),
            art: match p {
                Page::List(l) => &l.art,
                Page::Album(a) => &a.art,
                Page::Artist(a) => &a.art,
                Page::Track(t) => &t.art,
                _ => return None,
            },
            artists: &[],
            owner: "",
            round: false,
            kind: "Playlist",
            liked: false,
            saves: None,
            own: false,
            download: None,
            rows: Rows { name, uri, tracks, order: None, own: None, limit: usize::MAX, art: true },
        };
        match p {
            Page::List(l) => {
                h.liked = l.uri == LIKED;
                h.own = !h.liked && l.owner == "You";
                h.saves = (!h.liked && !h.own).then_some(LibraryKind::Playlist);
                h.download = Some(&l.uri);
                h.rows.own = h.own.then_some(l);
                h.text = l.description.clone();
                if h.saves.is_some() && readable(&l.owner) && l.owner != "Unknown" {
                    h.owner = &l.owner
                }
                h.facts = vec![count(l.total_tracks, "{count} song", "{count} songs"), long(l.total_ms)];
            }
            Page::Album(a) => {
                h.artists = &a.artists;
                h.kind = "Album";
                h.saves = Some(LibraryKind::Album);
                h.rows.art = false;
                h.facts = vec![a.year.clone(), count(a.tracks.len() as u64, "{count} song", "{count} songs"), long(a.total_ms)];
            }
            Page::Artist(a) => {
                h.round = true;
                h.saves = Some(LibraryKind::Artist);
                h.facts = [("{count} monthly listeners", a.monthly_listeners), ("{count} followers", a.followers)]
                    .into_iter()
                    .filter(|f| f.1 > 0)
                    .map(|(label, n)| tf(label, &[("count", &rounded(n))]))
                    .collect();
            }
            Page::Track(t) => {
                h.artists = &t.artists;
                h.kind = "Song";
                h.facts = vec![t.album.as_ref().map_or_else(String::new, |a| a.name.clone()), format_ms(t.duration_ms)];
            }
            _ => (),
        }
        h.facts.retain(|f| !f.is_empty());
        if h.title.is_empty() {
            h.title = tr("Untitled");
        }
        Some(h)
    }
}
/// YouTube only tells rounded numbers, so "50.6M" must not turn into 50,600,000.
pub fn rounded(n: u64) -> String {
    let short = |unit: f64, letter: &str| format!("{:.1}", n as f64 / unit).trim_end_matches(".0").to_owned() + letter;
    match n {
        1_000_000_000.. => short(1e9, "B"),
        1_000_000.. => short(1e6, "M"),
        10_000.. => short(1e3, "K"),
        _ => format_count(n),
    }
}
fn is_liked(uri: &str) -> bool {
    uri == LIKED
}
/// The pointer is in the visible part of `a`, whichever widget there takes the press.
fn inside(ui: &Ui, a: Rect) -> bool {
    ui.ctx.input.pointer.is_some_and(|p| a.contains(p) && ui.clip.contains(p))
}
/// The grey line of a card. Artists come with their audience, too long for a small circle.
fn card_line(c: &Card) -> String {
    if let Some(name) = c.uri.strip_prefix(accounts::PERSON) { return format!("@{name}").into() }
    if c.kind == EntityKind::Artist { tr("Artist").into() } else { i18n::subtitle(&c.subtitle).into() }
}
fn fallback(c: &Card) -> Icon {
    if is_liked(&c.uri) { Icon::Heart } else if c.uri.starts_with(accounts::PERSON) { Icon::User } else { Icon::Music }
}
impl Desk {
    pub fn page(&mut self, ui: &mut Ui, route: &Route, p: Option<&Page>) {
        let covers = matches!((route, p), (Route::Home(_), _) | (_, Some(Page::Library(_) | Page::Search(..) | Page::Recent(_) | Page::Browse(_) | Page::Home(_) | Page::Replay(_))));
        let draw = |ui: &mut Ui| match (route, p) {
            (Route::Settings, _) => self.settings(ui),
            (Route::Home(_), _) => self.home(ui, route, p),
            (Route::Downloads, _) => self.downloads_page(ui),
            (Route::Party(invite), _) => self.party_page(ui, invite),
            (Route::Profile(name), _) if name.is_empty() && self.jobs.api.account.session().is_none() => self.profile_door(ui),
            (_, Some(Page::Profile(p))) => self.profile_page(ui, p),
            (_, Some(Page::Home(h))) => {
                page_title(ui, if *route == Route::New { tr("Explore") } else { &h.greeting });
                ui.spacing = 0.;
                for s in &h.sections {
                    self.section(ui, s)
                }
            }
            (_, None) => self.pending(ui, route),
            (Route::Replay(period), _) => self.replay(ui, *period, p),
            (_, Some(Page::Recent(songs))) => self.recents(ui, songs),
            (_, Some(p)) => match p {
                Page::Library(_) => self.library_page(ui),
                Page::Search(s) => self.results(ui, s),
                Page::Browse(cards) => self.browse(ui, cards),
                Page::List(_) | Page::Album(_) | Page::Artist(_) | Page::Track(_) => self.collection(ui, p),
                Page::Files(ts) => self.files(ui, ts),
                _ => (),
            },
        };
        if matches!(route, Route::Settings | Route::Party(_)) {
            return ui.with_max_width(TEXT, draw);
        }
        let most = if covers { f32::MAX } else { PAGE };
        // Narrower pages keep the left edge of the others, so titles do not jump.
        let w = ui.available_width().min(most);
        ui.vertical(w, draw)
    }
    fn search_filters(&self, ui: &mut Ui) -> usize {
        let mut selected = self.v.search_filter;
        let full = ui.available_width();
        let gap = 8.;
        let mut lines: Vec<Vec<(usize, f32)>> = Vec::new();
        let mut line = Vec::new();
        let mut used = 0.;
        for (i, label) in SEARCH_FILTERS.iter().enumerate() {
            let w = ui.ctx.measure(tr(label), 12.5, Weight::Semibold).x + 26.;
            if !line.is_empty() && used + w > full {
                lines.push(std::mem::take(&mut line));
                used = 0.;
            }
            used += w + gap;
            line.push((i, w));
        }
        if !line.is_empty() {
            lines.push(line);
        }
        for line in lines {
            let r = row(ui, 34.);
            let mut x = r.left();
            for (i, w) in line {
                let b = rect(x, r.top() + 1., w, 32.);
                if pill(
                    ui,
                    ("search-filter", i),
                    b,
                    tr(SEARCH_FILTERS[i]),
                    None,
                    self.v.search_filter == i,
                ) {
                    selected = i;
                }
                x += w + gap;
            }
        }
        selected
    }
    /// The page of `route` in its scroll area. Search keeps its filters above
    /// the area, and every filter scrolls on its own. Returns how far the
    /// page is scrolled.
    pub fn page_view(
        &mut self,
        ui: &mut Ui,
        route: &Route,
        p: Option<&Page>,
        area: Rect,
        insets: (f32, f32),
        fade: (f32, f32),
    ) -> f32 {
        let search = matches!(route, Route::Search(q) if !q.is_empty());
        let filter = if search { self.v.search_filter } else { 0 };
        let key = (route.clone(), filter);
        let mut selected = filter;
        let mut position = 0.;
        ui.in_rect(&key, area, |ui| {
            let mut top_inset = insets.0;
            let mut view_top = area.top() + insets.0;
            if search {
                ui.spacing = 0.;
                ui.space(insets.0);
                selected = self.search_filters(ui);
                ui.space(6.);
                top_inset = 4.;
                view_top = ui.next_pos().y;
                if let Some(place) = self.v.search_scroll.get_mut(&key).filter(|_| p.is_some()) {
                    if place.resized(area.width()) || scroll_offset(ui, "page").y == 0. {
                        restore_scroll_offset(ui, "page", vec2(0., place.y));
                    }
                }
                self.v.search_list = None;
            }
            ScrollArea::new()
                .id("page")
                .height(ui.available_height())
                .fade(fade.0, fade.1)
                .insets(top_inset, insets.1)
                .show(ui, |ui| {
                    ui.spacing = 10.;
                    self.page(ui, route, p)
                });
            position = scroll_position(ui, "page").y;
            if search && p.is_some() && !self.v.rendering_old {
                let y = scroll_offset(ui, "page").y;
                if y > 0.5 {
                    let list = self
                        .v
                        .search_list
                        .map(|(k, top)| (k, top - view_top + position));
                    let place = self.v.search_scroll.entry(key.clone()).or_default();
                    place.scrolled(y);
                    if place.laid_out(list, area.width()) {
                        restore_scroll_offset(ui, "page", vec2(0., place.y));
                        ui.ctx.request_repaint();
                    }
                } else {
                    self.v.search_scroll.remove(&key);
                }
            }
        });
        // The scroll area keeps its original filter's widget ID for this frame.
        if selected != filter && !self.v.rendering_old {
            self.v.search_filter = selected;
            ui.ctx.request_repaint();
        }
        position
    }
    /// What a route shows before its page is there: the reason it failed, or its outline.
    fn pending(&mut self, ui: &mut Ui, route: &Route) {
        if let Some(why) = self.errors.get(route).copied() {
            lower(ui);
            if state(ui, Icon::Wifi, tr("Couldn’t open this page"), why, Some((tr("Try again"), Icon::Repeat))) {
                self.reload(route.clone())
            }
        } else {
            lower(ui);
        }
    }

    // ----- collections -----

    fn collection(&mut self, ui: &mut Ui, p: &Page) {
        let mut order: Option<Vec<usize>> = None;
        let mut sort_setting: Option<PlaylistSortSetting> = None;
        if let Page::List(l) = p {
            let sort = self.playlist_sort_for(&l.uri, l.uri == LIKED);
            sort_setting = Some(sort);
            order = Some(playlist_sort_order(&l.tracks, sort));
        }
        let Some(h) = Head::of(p) else { return };
        ui.spacing = 0.;
        if let Page::Artist(a) = p {
            return self.artist(ui, a, &h);
        }
        let picked = self.head(ui, &h, order.as_deref());
        if let (Page::List(l), Some(picked)) = (p, picked.filter(|p| Some(*p) != sort_setting)) {
            order = Some(playlist_sort_order(&l.tracks, picked));
        }
        ui.space(18.);
        if !h.text.is_empty() {
            self.blurb(ui, h.rows.uri, &h.text, 2);
            ui.space(12.);
        }
        let own = h.own;
        match p {
            _ if h.rows.tracks.is_empty() => {
                let action = own.then_some((tr("Find songs"), Icon::Search));
                if state(ui, Icon::Music, tr("No songs here yet"), if own { tr("Search for one and add it from its menu") } else { tr("Check back later") }, action) {
                    self.v.focus_search = true;
                    self.go(Route::Search(String::new()))
                }
            }
            Page::Track(t) => self.song(ui, t, h.rows),
            Page::List(_) => {
                let art = h.rows.art && ui.available_width() >= TIGHT;
                self.rows(ui, Rows { art, order: order.as_deref(), ..h.rows });
            }
            _ => {
                let art = h.rows.art && ui.available_width() >= TIGHT;
                self.rows(ui, Rows { art, order: None, ..h.rows });
                if let Page::Album(a) = p {
                    ui.space(16.);
                    para(ui, &a.copyright)
                }
            }
        }
    }
    /// The order of a playlist, at the right end of `a`.
    fn playlist_sort_control(&mut self, ui: &mut Ui, a: Rect, uri: &str, liked: bool) -> PlaylistSortSetting {
        let current = self.playlist_sort_for(uri, liked);
        let choices: &[PlaylistSort] = if liked { &LIKED_SORTS } else { &PLAYLIST_SORTS };
        let labels: Vec<&str> = choices.iter().map(|k| playlist_sort_label(*k, liked)).collect();
        let mut n = choices.iter().position(|k| *k == current.key).unwrap_or(0);
        let mut next = current;
        if ui.in_rect(("playlist-sort", uri), sub(a, a.width() - 170., 1., 170., 34.), |ui| ComboBox::new(&mut n, &labels).width(170.).max_height(230.).show(ui)) {
            next = PlaylistSortSetting::new(choices[n])
        }
        if next.key != PlaylistSort::Custom {
            let (i, label) = if next.desc { (Icon::ArrowDown, tr("Descending")) } else { (Icon::ArrowUp, tr("Ascending")) };
            next.desc ^= frame::ghost(ui, ("playlist-sort-dir", uri), sub(a, a.width() - 208., 2., 32., 32.), i, 16., label, false)
        }
        if next != current {
            self.extra.playlist_sort.insert(uri.to_string(), next);
            self.save();
        }
        next
    }
    /// One song makes a short page, so it is shown among the rest of its album.
    fn song(&mut self, ui: &mut Ui, t: &Track, alone: Rows) {
        let album = t.album.as_ref().filter(|a| a.uri.starts_with("wavly:album:")).map(|a| Route::item(&a.uri));
        if let Some(r) = &album {
            self.ensure(r)
        }
        match album.and_then(|r| self.pages.get(&r).cloned()).as_deref() {
            Some(Page::Album(a)) if a.tracks.len() > 1 => {
                section_title(ui, &tf("From {title}", &[("title", &a.title)]));
                self.rows(ui, Rows { name: &a.title, uri: &a.uri, tracks: &a.tracks, order: None, own: None, limit: usize::MAX, art: false })
            }
            _ => self.rows(ui, alone),
        }
    }
    /// Where the cover of a page head is while the page is not scrolled.
    pub fn hero_slot(body: Rect, inset: f32) -> Rect {
        let w = body.width().min(PAGE);
        let z = if w < TIGHT { TIGHT_HEAD } else { HEAD };
        rect(body.left(), body.top() + inset, z, z)
    }
    /// The cover of a page head, unless it is still on its way from the card that opened the page.
    fn hero_cover(&mut self, ui: &mut Ui, a: Rect, art: &ImageSet, round: bool, fallback: Icon) {
        if !self.v.rendering_old {
            self.v.hero_current = Some((self.route.clone(), a));
            if let Some(b) = self.v.morph_back.as_mut().filter(|b| b.dest == self.route && b.hero.is_none()) {
                b.hero = Some(a)
            }
        }
        if !self.morph_hides_hero(ui.ctx.time) {
            self.cover(ui, a, art, round, fallback)
        }
    }
    /// Cover, name, facts and actions within the height of the cover. Returns the order of a
    /// playlist, which is chosen here too.
    fn head(&mut self, ui: &mut Ui, h: &Head, order: Option<&[usize]>) -> Option<PlaylistSortSetting> {
        let tight = ui.available_width() < TIGHT;
        let (z, gap, size) = if tight { (TIGHT_HEAD, 16., 22.) } else { (HEAD, 26., 30.) };
        let a = row(ui, z);
        let art = sub(a, 0., 0., z, z);
        ui.painter().shadow(art, 12., 22., Color::black(0.3));
        let heart = ImageSet::default();
        self.hero_cover(ui, art, if h.liked { &heart } else { h.art }, h.round, if h.liked { Icon::Heart } else { Icon::Music });
        if h.kind == "Album" && !self.v.rendering_old && !self.morph_hides_hero(ui.ctx.time) {
            self.moving_cover(ui, art, h.rows.uri.to_owned(), ["", &join_artists(h.artists), h.title])
        }
        let b = Rect { min: vec2(a.left() + z + gap, a.top()), max: a.max };
        let w = b.width();
        // From the bottom up, so that the buttons end where the cover does.
        let mut y = z - 36.;
        let picked = self.actions(ui, sub(b, 0., y, w, 36.), h, order);
        y -= 32.;
        let mut x = 0.;
        if !h.artists.is_empty() {
            let t = Track { artists: h.artists.to_vec(), artist_names: join_artists(h.artists), ..Default::default() };
            x = ui.ctx.measure(&t.artist_names, 13., Weight::Regular).x.min(w * 0.6);
            self.artist_line(ui, ui.make_id("by"), sub(b, 0., y, x + 2., 20.), &t, 13.);
        } else if !h.owner.is_empty() {
            x = ui.ctx.measure(h.owner, 13., Weight::Regular).x.min(w * 0.6);
            text(ui, sub(b, 0., y, x + 2., 20.), h.owner, 13., Weight::Regular, muted_color())
        }
        let facts = h.facts.join(" · ");
        let facts = if x > 0. && !facts.is_empty() { format!(" · {facts}") } else { facts };
        text(ui, sub(b, x, y, w - x, 20.), &facts, 13., Weight::Regular, muted_color());
        y -= size + 14.;
        self.head_title(ui, sub(b, 0., y, w, size + 10.), h.title, size);
        if !tight {
            frame::caps(ui, sub(b, 1., y - 20., w, 18.), tr(h.kind))
        }
        picked
    }
    /// The picture of an artist across the page, the name on it, and what there is to play.
    fn artist(&mut self, ui: &mut Ui, a: &ArtistPage, h: &Head) {
        let view = ui.clip;
        let top = ui.next_pos().y - 20.;
        let tall = (view.width() * 0.46).clamp(220., 380.);
        let banner = rect(view.left(), top, view.width(), tall);
        row(ui, tall - 20.);
        let art = if a.header_art.sources.is_empty() { &a.art } else { &a.header_art };
        if banner.intersects(&view) {
            self.banner(ui, banner, art);
            let m = self.extra.theme.meta();
            let floor = m.paint(m.panel);
            ui.painter().gradient(banner, 0., floor.fade(0.), floor.fade(if self.extra.solid { 1. } else { 0.9 }), vec2(0., 1.));
            let size = (view.width() * 0.066).clamp(32., 60.);
            center(ui, sub(banner, 24., tall - 118. - size, banner.width() - 48., size + 8.), &a.name, size, Weight::ExtraBold, text_color());
            center(ui, sub(banner, 24., tall - 106., banner.width() - 48., 18.), &h.facts.join(" · "), 12.5, Weight::Semibold, text_color().fade(0.72));
            let on = self.audio.is_context_active(&a.uri);
            let mid = vec2(banner.center().x, banner.bottom() - 48.);
            if !h.rows.tracks.is_empty() && self.round_play(ui, Rect::from_center_size(mid, vec2(52., 52.)), on && self.audio.is_playing()) {
                if on { self.toggle() } else { self.start(&a.name, &a.uri, &a.top_tracks, 0) }
            }
            let saved = self.saved(&a.uri);
            let label = if saved { tr("Following") } else { tr("Follow") };
            let w = ui.ctx.measure(label, 13., Weight::Semibold).x + 50.;
            let right = ui.max_rect.left() + ui.available_width();
            // In the smallest window it would lie under the play button. The menu has it too.
            if banner.width() >= 420. && slab(ui, "follow", vec2(right - w - 40., banner.bottom() - 66.), if saved { Icon::Check } else { Icon::Plus }, label, false).0 {
                let item = LibraryItem { name: a.name.clone(), uri: a.uri.clone(), kind: LibraryKind::Artist, art: a.art.clone(), ..Default::default() };
                self.change(ui.ctx, Change::Save(item, !saved))
            }
            if frame::ghost(ui, "more", rect(right - 32., banner.bottom() - 64., 32., 32.), Icon::Ellipsis, 18., tr("More options"), false) {
                self.popup(ui.ctx, Menu::artist(ArtistRef { uri: a.uri.clone(), name: a.name.clone() }))
            }
        }
        self.track_shelf(ui, "Top Songs", &a.top_tracks, &a.uri, None);
        self.shelf_strip(ui, "Albums", &a.albums);
        self.shelf_strip(ui, "Singles & EPs", &a.singles);
        for s in &a.more {
            self.section(ui, s);
        }
        if !a.bio.is_empty() {
            ui.space(28.);
            section_title(ui, tr("About"));
            ui.space(6.);
            self.blurb(ui, "bio", &a.bio, 5)
        }
    }
    fn round_play(&mut self, ui: &mut Ui, a: Rect, on: bool) -> bool {
        let (r, h) = hit(ui, "play", a, if on { tr("Pause") } else { tr("Play") });
        let b = a.expand(1.5 * h - 2.5 * press(ui, &r));
        ui.painter().shadow(b, Corner::Capsule, 14., accent_color().fade(0.3));
        ui.painter().fill(b, Corner::Capsule, accent_color());
        let ink = css::active().button_active_color.unwrap_or(Color::WHITE);
        ui.painter().icon(b.center(), 24., if on { Icon::Pause } else { Icon::Play }, ink);
        r.clicked()
    }
    fn head_title(&mut self, ui: &mut Ui, a: Rect, title: &str, size: f32) {
        text(ui, a, title, size, Weight::ExtraBold, text_color());
        if ui.ctx.measure(title, size, Weight::ExtraBold).x > a.width() {
            let r = ui.interact(ui.make_id("name"), a, Sense::Hover);
            if r.hovered {
                tooltip(ui.ctx, r.id, a, title)
            }
        }
    }
    /// Play, shuffle, save, download and more, from the left in `a`, and the order at its right.
    fn actions(&mut self, ui: &mut Ui, a: Rect, h: &Head, order: Option<&[usize]>) -> Option<PlaylistSortSetting> {
        let (name, uri, raw) = (h.rows.name, h.rows.uri, h.rows.tracks);
        let ordered: Vec<Track>;
        let ts: &[Track] = if let Some(o) = order {
            ordered = o.iter().filter_map(|&i| raw.get(i).cloned()).collect();
            &ordered
        } else {
            raw
        };
        let on = self.audio.is_context_active(uri);
        // In a narrow page the words make room for each other, and all of them for the menu.
        let sort = (order.is_some() && a.width() >= 620.).then(|| self.playlist_sort_control(ui, a, uri, h.liked));
        let room = a.right() - 42. - if sort.is_some() { 216. } else { 0. };
        let mut x = a.left();
        let mut button = |ui: &mut Ui, key: &str, i: Icon, label: &str, strong: bool| {
            let mut w = ui.ctx.measure(label, 13., Weight::Semibold).x + 50.;
            if x + w > room {
                // What the menu does not have stays as an icon.
                w = 38.;
                if !strong && (key != "save" || x + w > room) {
                    return false;
                }
            }
            let pressed = slab_in(ui, key, rect(x, a.top(), w, 36.), i, label, strong);
            x += w + 8.;
            pressed
        };
        if !ts.is_empty() {
            let (i, label) = if on && self.audio.is_playing() { (Icon::Pause, tr("Pause")) } else { (Icon::Play, tr("Play")) };
            if button(ui, "context", i, label, true) {
                if on { self.toggle() } else { self.start(name, uri, ts, 0) }
            }
            if ts.len() > 1 && button(ui, "random", Icon::Shuffle, tr("Shuffle"), false) {
                self.player.set_shuffle(true);
                self.start(name, uri, ts, ui.ctx.frame as usize % ts.len())
            }
        }
        if let Some(kind) = h.saves {
            let saved = self.saved(uri);
            if button(ui, "save", if saved { Icon::Check } else { Icon::Plus }, if saved { tr("Saved") } else { tr("Save") }, false) {
                let by = if kind == LibraryKind::Album { join_artists(h.artists) } else { h.owner.to_owned() };
                let item = LibraryItem { name: name.into(), uri: uri.into(), kind, subtitle: by, art: h.art.clone(), ..Default::default() };
                self.change(ui.ctx, Change::Save(item, !saved))
            }
        }
        if let Some(uri) = h.download.filter(|_| !ts.is_empty()) {
            let active = self.download.as_ref().filter(|d| d.uri == uri).map(|d| (d.canceling, d.done, d.total));
            let kept = self.is_downloaded(uri);
            let (i, label) = match active {
                Some((true, ..)) => (Icon::Close, tr("Canceling…").to_string()),
                Some((_, done, total)) if total > 0 => (Icon::Close, format!("{done} / {total}")),
                Some(_) => (Icon::Close, tr("Downloading…").to_string()),
                None if kept => (Icon::Check, tr("Downloaded").to_string()),
                None => (Icon::Download, tr("Download").to_string()),
            };
            if button(ui, "download", i, &label, false) {
                if active.is_some() {
                    self.cancel_download(ui.ctx, uri)
                } else if kept {
                    self.remove_download(ui.ctx, uri)
                } else {
                    self.start_download(ui.ctx, uri)
                }
            }
        }
        if h.own && button(ui, "edit", Icon::Pencil, tr("Edit"), false) {
            self.popup(ui.ctx, Menu::Edit { uri: uri.into(), name: name.into(), desc: h.text.clone() })
        }
        if frame::ghost(ui, "more", rect(x, a.top() + 1., 34., 34.), Icon::Ellipsis, 18., tr("More options"), false) {
            self.popup(ui.ctx, Menu::Details(uri.into(), name.into(), h.own))
        }
        sort
    }
    /// Running text cut to a few lines, with a way to read the rest.
    fn blurb(&mut self, ui: &mut Ui, key: &str, s: &str, lines: usize) {
        let w = ui.available_width().min(680.);
        let open = self.v.opened.contains(key);
        let short = clamp(ui, s, 13.5, Weight::Regular, w, lines);
        let whole = ui.layout_text(s, &TextStyle::new(13.5).wrap(w));
        let l = if open { whole.clone() } else { short.clone() };
        let a = row(ui, l.size.y);
        ui.painter().text(a.min, &l, muted_color());
        if whole.size.y > short.size.y + 1. {
            let a = row(ui, 24.);
            if link_text_ex(ui, ("read", key), a, if open { tr("Show less") } else { tr("Show more") }, 13., Weight::Semibold, text_color()).0 && !self.v.opened.remove(key) {
                self.v.opened.insert(key.into());
            }
        }
    }
    // ----- home, recents, downloads -----

    fn home(&mut self, ui: &mut Ui, route: &Route, p: Option<&Page>) {
        ui.spacing = 0.;
        self.greeting(ui);
        let Some(Page::Home(h)) = p else { return self.pending(ui, route) };
        for s in &h.sections {
            self.section(ui, s);
        }
    }
    /// The time of day, moods to search for, and the lists that were played last.
    fn greeting(&mut self, ui: &mut Ui) {
        const MOODS: [(&str, &str); 6] = [
            ("Chill", "midnight chill lofi beats"),
            ("Focus", "deep focus ambient instrumental"),
            ("Indie", "indie alternative bedroom pop"),
            ("Acoustic", "acoustic indie unplugged"),
            ("R&B", "late night r&b soul"),
            ("Trending", "top global music hits"),
        ];
        let hello = match local_ms() / 3_600_000 % 24 {
            0..=4 => tr("Late night"),
            5..=11 => tr("Good morning"),
            12..=17 => tr("Good afternoon"),
            _ => tr("Good evening"),
        };
        let a = row(ui, 40.);
        text(ui, a, hello, 28., Weight::ExtraBold, text_color());
        let mut x = a.right();
        let room = a.left() + ui.ctx.measure(hello, 28., Weight::ExtraBold).x + 24.;
        for (label, query) in MOODS.into_iter().rev() {
            let label = tr(label);
            let w = ui.ctx.measure(label, 12., Weight::Medium).x + 25.;
            if x - w < room { break }
            x -= w;
            let b = rect(x, a.top() + 6., w, 28.);
            x -= 6.;
            let (r, h) = hit(ui, ("mood", query), b, label);
            ui.painter().fill(b, Corner::Capsule, Color::white(0.055 + 0.05 * h));
            ui.painter().stroke(b, Corner::Capsule, 1., Color::white(0.07));
            center(ui, b, label, 12., Weight::Medium, muted_color().lerp(text_color(), h));
            if r.clicked() {
                self.go(Route::Search(query.into()))
            }
        }
        let mut lists: Vec<LibraryItem> = self.library().iter().filter(|i| i.kind != LibraryKind::Artist && (i.kind != LibraryKind::LikedSongs || i.count != Some(0))).cloned().collect();
        lists.sort_by(|a, b| b.played_at.cmp(&a.played_at).then((a.kind == LibraryKind::LikedSongs).cmp(&(b.kind == LibraryKind::LikedSongs))));
        lists.truncate(6);
        if lists.is_empty() {
            return;
        }
        ui.space(16.);
        let cols = if ui.available_width() >= 560. { 3 } else { 2 };
        for (n, b) in cells(ui, lists.len(), cols, vec2(10., 10.), 58.) {
            let i = &lists[n];
            let c = Card { uri: i.uri.clone(), kind: EntityKind::Playlist, title: item_title(&i.uri, &i.name).into(), subtitle: String::new(), art: i.art.clone(), color: None, round: false, track: None };
            let line = match i.count {
                Some(n) => format!("{} · {}", tr("Playlist"), tf(if n == 1 { "{count} song" } else { "{count} songs" }, &[("count", &n.to_string())])),
                None => library::item_line(i),
            };
            let art = sub(b, 0., 0., 58., 58.);
            self.card(ui, ("quick", &i.uri), b, &c, Menu::library_item(i), (art, false), |d, ui, r, h| {
                let on = d.audio.is_context_active(&c.uri);
                ui.painter().fill(b, 9., Color::white(0.055 + 0.055 * h.max(on as u8 as f32 * 0.6)));
                ui.painter().stroke(b, 9., 1., Color::white(0.07));
                d.cover(ui, art, &c.art, false, if i.kind == LibraryKind::LikedSongs { Icon::Heart } else { Icon::Music });
                let w = b.width() - 82. - 36. * h.max(on as u8 as f32);
                text(ui, sub(b, 70., 11., w, 19.), &c.title, 13., Weight::Semibold, text_color());
                text(ui, sub(b, 70., 30., w, 16.), &line, 10.5, Weight::Medium, muted_color());
                let e = sub(b, b.width() - 42., 13., 32., 32.);
                if on && h < 0.5 {
                    bars(ui, e.center(), 15., d.audio.is_playing());
                    return false;
                }
                d.card_play(ui, r.id, e, &c, h)
            })
        }
    }
    /// A titled part of a page: songs in short columns, everything else as covers.
    fn section(&mut self, ui: &mut Ui, s: &HomeSection) {
        let songs: Vec<Track> = s.cards.iter().filter_map(|c| c.track.clone()).collect();
        if songs.len() == s.cards.len() {
            self.track_shelf(ui, &s.title, &songs, "", (s.title == "Recently Played").then_some(Route::Recents(0)))
        } else {
            self.shelf_strip(ui, &s.title, &s.cards);
        }
    }
    /// Songs in columns of four that scroll sideways. A press plays from there on.
    pub fn track_shelf(&mut self, ui: &mut Ui, title: &str, songs: &[Track], uri: &str, all: Option<Route>) {
        const ROW: f32 = 55.;
        const GAP: f32 = 20.;
        if songs.is_empty() {
            return;
        }
        ui.space(28.);
        let title = tr(title);
        let cols = (ui.available_width() / 236.).floor().clamp(1., 6.);
        let w = (ui.available_width() + GAP) / cols - GAP;
        let rows = songs.len().min(4);
        self.sideways(ui, title, all, songs.len().div_ceil(4), w, GAP, ROW * rows as f32, |d, ui, n, a| {
            for (k, t) in songs.iter().enumerate().skip(n * 4).take(4) {
                let b = sub(a, 0., ROW * (k - n * 4) as f32, w, ROW - 3.);
                let (r, _) = hit(ui, ("song", k), b, &t.title);
                let inside = r.hovered || d.over(ui, b);
                let h = ui.ctx.animate_bool(r.id.with("inside"), inside, Tuning::SNAP).clamp(0., 1.);
                let on = d.current(&t.uri);
                let art = sub(b, 0., 6., 40., 40.);
                d.cover(ui, art, &t.art, false, Icon::Music);
                ui.painter().fill(art, 6., shade(0.5 * h.max(on as u8 as f32)));
                if on && h < 0.5 {
                    bars(ui, art.center(), 14., d.audio.is_playing())
                } else {
                    let i = if on && d.audio.is_playing() { Icon::Pause } else { Icon::Play };
                    ui.painter().icon(art.center(), 17., i, Color::hex(0xffdfe5).fade(h))
                }
                let tw = w - 56. - 66. * h;
                text(ui, sub(b, 54., 8., tw, 19.), &t.title, 13., Weight::Medium, if on { accent_color() } else { text_color() });
                d.artist_line(ui, r.id.with("by"), sub(b, 54., 26., tw, 17.), t, 12.);
                d.v.right_targets.push((b, Menu::track(t.clone(), None)));
                let old = ui.opacity;
                ui.opacity *= h;
                d.heart(ui, r.id.with("like"), sub(b, w - 62., 11., 30., 30.), t, 1.);
                let more = frame::ghost(ui, r.id.with("more"), sub(b, w - 32., 11., 30., 30.), Icon::Ellipsis, 16., tr("Song options"), false);
                ui.opacity = old;
                if more || r.secondary_clicked {
                    d.popup(ui.ctx, Menu::track(t.clone(), None))
                } else if r.clicked() {
                    if on { d.toggle() } else { d.start(title, uri, songs, k) }
                }
            }
        })
    }
    /// A title over `count` columns, `w` wide and `h` high, that scroll sideways to the edge of the
    /// page. A press on the title opens `all`. The arrows next to the title show while there is more.
    fn sideways(&mut self, ui: &mut Ui, title: &str, all: Option<Route>, count: usize, w: f32, gap: f32, h: f32, mut draw: impl FnMut(&mut Self, &mut Ui, usize, Rect)) {
        let (left, clip) = (ui.next_pos().x, ui.clip);
        let head = row(ui, 40.);
        let a = row(ui, h);
        if !head.union(a).intersects(&clip) {
            return;
        }
        let name = sub(head, 0., 0., head.width() - 90., 30.);
        text(ui, name, title, 17.5, Weight::Bold, text_color());
        if let Some(route) = all {
            let w = ui.ctx.measure(title, 17.5, Weight::Bold).x + 24.;
            let (r, h) = hit(ui, ("all", title), sub(name, 0., 0., w, 30.), title);
            ui.painter().icon(vec2(name.left() + w - 10. + 2. * h, name.center().y), 15., Icon::ChevronRight, muted_color().lerp(text_color(), h));
            if r.clicked() {
                self.go(route)
            }
        }
        let content = count as f32 * (w + gap) - gap;
        // Past the column on both sides, up to where the page ends.
        let bleed = (left - clip.left(), clip.right() - a.right());
        let view = rect(a.left() - bleed.0, a.top(), a.width() + bleed.0 + bleed.1, h);
        let max = (content - a.width()).max(0.);
        ui.in_rect(("strip", title), view, |ui| {
            let x = scroll_offset(ui, "strip").x;
            if max > 1. {
                for (n, i, label, on) in [(0., Icon::ChevronLeft, "Scroll left", x > 1.), (1., Icon::ChevronRight, "Scroll right", x < max - 1.)] {
                    let b = sub(head, head.width() - 64. + n * 34., 0., 30., 30.);
                    if !on {
                        ui.painter().icon(b.center(), 16., i, Color::white(0.2))
                    } else if frame::ghost(ui, label, b, i, 16., tr(label), false) {
                        let page = ((a.width() + gap) / (w + gap)).floor().max(1.) * (w + gap);
                        scroll_to(ui, "strip", vec2((x + page * (n * 2. - 1.)).clamp(0., max), 0.))
                    }
                }
            }
            ScrollArea::horizontal().id("strip").height(h).show(ui, |ui| {
                ui.spacing = 0.;
                let area = ui.allocate(vec2(content + bleed.0 + bleed.1, h));
                for n in 0..count {
                    let b = sub(area, bleed.0 + n as f32 * (w + gap), 0., w, h);
                    if b.intersects(&ui.clip) {
                        draw(self, ui, n, b)
                    }
                }
            });
        })
    }
    fn downloads_page(&mut self, ui: &mut Ui) {
        ui.spacing = 0.;
        page_title(ui, tr("Downloads"));
        let lists: Vec<LibraryItem> = self.downloads.library().items.into_iter().filter(|i| i.uri != offline::KEPT).collect();
        let songs = self.downloads.get(offline::KEPT).map(|l| l.tracks.clone()).unwrap_or_default();
        if lists.is_empty() && songs.is_empty() {
            state(ui, Icon::Drive, tr("Nothing downloaded yet"), tr("Songs and playlists you download play without a connection"), None);
            return;
        }
        if !lists.is_empty() {
            let cards: Vec<Card> = lists.iter().map(library::item_card).collect();
            self.shelf_strip(ui, "Playlists", &cards);
        }
        if !songs.is_empty() {
            ui.space(28.);
            section_title(ui, tr("Songs"));
            ui.space(6.);
            self.rows(ui, Rows { name: tr("Downloads"), uri: offline::KEPT, tracks: &songs, order: None, own: None, limit: usize::MAX, art: true })
        }
    }
    fn recents(&mut self, ui: &mut Ui, songs: &[Track]) {
        ui.spacing = 0.;
        page_title(ui, tr("Recently Played"));
        if songs.is_empty() {
            state(ui, Icon::Clock, tr("Nothing played yet"), tr("What you play shows up here"), None);
            return;
        }
        ui.space(14.);
        self.rows(ui, Rows { name: tr("Recently Played"), uri: "", tracks: songs, order: None, own: None, limit: usize::MAX, art: true })
    }

    /// What was listened to most.
    fn replay(&mut self, ui: &mut Ui, period: Period, p: Option<&Page>) {
        ui.spacing = 0.;
        const PERIODS: [(Period, &str); 4] = [(Period::Week, "This Week"), (Period::Month, "This Month"), (Period::Year, "This Year"), (Period::All, "All Time")];
        let long = |ms: u64| match (ms + 30_000) / 60_000 {
            m if m < 60 => format!("{m}m"),
            m if m % 60 == 0 => format!("{}h", m / 60),
            m => format!("{}h {}m", m / 60, m % 60),
        };
        let plays = |n: u32| tf(if n == 1 { "{count} play" } else { "{count} plays" }, &[("count", &n.to_string())]);
        let a = row(ui, 62.);
        text(ui, sub(a, 0., 0., a.width(), 40.), tr("Replay"), 30., Weight::ExtraBold, text_color());
        text(ui, sub(a, 0., 41., a.width(), 20.), tr("What you listened to on this computer."), 13., Weight::Regular, muted_color());
        let labels = PERIODS.map(|p| tr(p.1));
        let widths = labels.map(|l| ui.ctx.measure(l, 12.5, Weight::Semibold).x + 26.);
        let w = widths.iter().sum::<f32>() + 6.;
        let tabs = if ui.ctx.measure(tr("Replay"), 30., Weight::ExtraBold).x + 24. + w <= a.width() {
            sub(a, a.width() - w, 4., w, 34.)
        } else {
            let b = row(ui, 46.);
            sub(b, 0., 8., w.min(b.width()), 34.)
        };
        let k = (tabs.width() - 6.) / (w - 6.);
        ui.painter().fill(tabs, Corner::Capsule, Color::white(0.055));
        let mut x = 3.;
        for ((to, _), (label, w)) in PERIODS.into_iter().zip(labels.into_iter().zip(widths)) {
            let b = sub(tabs, x, 3., w * k, 28.);
            x += w * k;
            let (r, h) = hit(ui, ("period", label), b, label);
            let on = to == period;
            ui.painter().fill(b, Corner::Capsule, Color::white(if on { 0.16 } else { 0.05 * h }));
            center(ui, b, label, 12.5, Weight::Semibold, if on { text_color() } else { muted_color().lerp(text_color(), h) });
            if r.clicked() && !on {
                // Another view of the same page, so Back leaves it in one step.
                self.route = Route::Replay(to);
                self.reload(Route::Replay(to))
            }
        }
        let Some(Page::Replay(s)) = p else { return };
        ui.space(20.);
        if s.ms == 0 {
            state(ui, Icon::Chart, tr("No listening data yet"), tr("Play some music and your statistics appear here"), None);
            return;
        }
        let peak = s.hours.iter().enumerate().max_by_key(|h| (*h.1, std::cmp::Reverse(h.0))).filter(|h| *h.1 > 0);
        let cols = if ui.available_width() >= 560. { 3 } else { 1 };
        for (n, b) in cells(ui, 3, cols, vec2(12., 12.), 122.) {
            ui.painter().fill(b, 14., Color::white(0.05));
            ui.painter().stroke(b, 14., 1., Color::white(0.07));
            if n == 1 {
                let Some((artist, art, ms, count)) = &s.top_artist else { continue };
                self.cover(ui, sub(b, 16., 29., 64., 64.), art, true, Icon::User);
                let w = b.width() - 108.;
                frame::caps(ui, sub(b, 94., 30., w, 16.), tr("Top Artist"));
                if link_text_ex(ui, "top-artist", sub(b, 94., 48., w, 26.), &artist.name, 18., Weight::ExtraBold, text_color()).0 && !artist.uri.is_empty() {
                    self.open(ui.ctx, &artist.uri)
                }
                text(ui, sub(b, 94., 75., w, 18.), &format!("{} · {}", long(*ms), plays(*count)), 12., Weight::Regular, muted_color());
                continue;
            }
            let (label, big, small) = if n == 0 {
                (tr("Playtime"), long(s.ms), plays(s.plays))
            } else {
                let hour = peak.map_or("—".into(), |p| format!("{:02}:00", p.0));
                (tr("Peak Hour"), hour, if peak.is_some() { tr("When you listen most").into() } else { tr("Not kept by the week").into() })
            };
            frame::caps(ui, sub(b, 16., 16., b.width() - 32., 16.), label);
            text(ui, sub(b, 16., 42., b.width() - 32., 38.), &big, 28., Weight::ExtraBold, text_color());
            text(ui, sub(b, 16., 88., b.width() - 32., 18.), &small, 12., Weight::Regular, muted_color())
        }
        if let Some((_, most)) = peak {
            ui.space(14.);
            let a = row(ui, 194.);
            ui.painter().fill(a, 14., Color::white(0.05));
            ui.painter().stroke(a, 14., 1., Color::white(0.07));
            text(ui, sub(a, 18., 14., a.width() - 36., 22.), tr("Listening Activity (24h)"), 14., Weight::Semibold, text_color());
            let step = (a.width() - 36. + 6.) / 24.;
            for (h, ms) in s.hours.iter().enumerate() {
                let part = *ms as f32 / *most as f32;
                let tall = if *ms > 0 { (108. * part).max(9.) } else { 4. };
                let b = sub(a, 18. + step * h as f32, 158. - tall, step - 6., tall);
                ui.painter().fill(b, 3., if part >= 0.78 { accent_color() } else { Color::white(if *ms > 0 { 0.2 } else { 0.07 }) });
                let r = ui.interact(ui.make_id(("hour", h)), sub(a, 18. + step * h as f32, 50., step, 108.), Sense::Hover);
                if r.hovered {
                    tooltip(ui.ctx, r.id, b, &format!("{h:02}:00  {}", long(*ms)))
                }
                if h % 6 == 0 || h == 23 {
                    center(ui, sub(b, step * 0.5 - 23., tall + 6., 40., 16.), &format!("{h:02}:00"), 10.5, Weight::Medium, faint_color())
                }
            }
        }
        ui.space(26.);
        section_title(ui, tr("Top Songs"));
        ui.space(8.);
        let songs: Vec<Track> = s.songs.iter().map(|s| s.0.clone()).collect();
        let most = s.songs.first().map_or(1, |s| s.1).max(1);
        for (n, (t, ms, count)) in s.songs.iter().enumerate() {
            let b = row(ui, 58.);
            self.v.right_targets.push((b, Menu::track(t.clone(), None)));
            let (r, h) = hit(ui, ("top-song", n), b, &t.title);
            let on = self.current(&t.uri);
            ui.painter().fill(b, 10., Color::white(0.055 * h.max(on as u8 as f32)));
            let number = sub(b, 6., 0., 28., 58.);
            if on && h < 0.5 {
                bars(ui, number.center(), 14., self.audio.is_playing())
            } else {
                center(ui, number, &(n + 1).to_string(), 13., Weight::Medium, muted_color().fade(1. - h));
                let i = if on && self.audio.is_playing() { Icon::Pause } else { Icon::Play };
                ui.painter().icon(number.center(), 15., i, text_color().fade(h))
            }
            self.cover(ui, sub(b, 44., 8., 42., 42.), &t.art, false, Icon::Music);
            let bar = if b.width() > 560. { 130. } else { 0. };
            let w = b.width() - 98. - 84. - if bar > 0. { bar + 20. } else { 0. };
            text(ui, sub(b, 98., 10., w, 20.), &t.title, 13., Weight::Semibold, if on { accent_color() } else { text_color() });
            self.artist_line(ui, r.id.with("by"), sub(b, 98., 30., w, 17.), t, 12.);
            if bar > 0. {
                let track = sub(b, b.width() - 84. - bar, 26.5, bar, 5.);
                ui.painter().fill(track, Corner::Capsule, Color::white(0.08));
                ui.painter().fill(sub(track, 0., 0., (bar * *ms as f32 / most as f32).max(5.), 5.), Corner::Capsule, accent_color())
            }
            right(ui, sub(b, b.width() - 78., 0., 68., 58.), &if *count > 0 { plays(*count) } else { long(*ms) }, 12.5, Weight::Regular, muted_color());
            if r.secondary_clicked {
                self.popup(ui.ctx, Menu::track(t.clone(), None))
            } else if r.clicked() {
                if on { self.toggle() } else { self.start(tr("Replay"), "", &songs, n) }
            }
        }
    }

    // ----- search -----

    fn browse(&mut self, ui: &mut Ui, cards: &[BrowseCard]) {
        ui.spacing = 0.;
        page_title(ui, tr("Browse"));
        ui.space(12.);
        let cols = (ui.available_width() / 236.).floor().max(2.) as usize;
        for (i, b) in cells(ui, cards.len(), cols, vec2(12., 12.), 96.) {
            let c = &cards[i];
            let title = i18n::label(&c.title);
            let (r, h) = hit(ui, (&c.uri, &c.title), b, title);
            let col = Color::hex(c.color);
            ui.painter().gradient(b, 18., col.lerp(text_color(), 0.10 * h), col.lerp(ink_color(), 0.6), vec2(0.6, 1.));
            self.cover(ui, sub(b, b.width() - 80., 16., 64., 64.), &c.art, false, Icon::Music);
            text(ui, sub(b, 16., 12., b.width() - 108., 28.), title, 17., Weight::Bold, text_color());
            if r.clicked() {
                self.go(Route::item(&c.uri))
            }
        }
    }
    fn empty_filter(&mut self, ui: &mut Ui, filter: usize) {
        let label = tr(SEARCH_FILTERS[filter]);
        let title = tf("No results in {label}", &[("label", label)]);
        state(
            ui,
            Icon::Search,
            &title,
            tr("Try another filter or query."),
            None,
        );
    }
    fn tile_grid(&mut self, ui: &mut Ui, key: &'static str, cards: &[Card], label: Option<&str>) {
        if let Some(label) = label {
            section_title(ui, tr(label));
            ui.space(8.);
        }
        self.v.search_list = Some((ListKind::Cards, ui.next_pos().y));
        let (cols, z) = self.tiles_across(ui);
        for (i, b) in cells(ui, cards.len(), cols, vec2(TILE_GAP, 22.), z + TILE_TEXT) {
            self.tile(
                ui,
                (key, "tile", i),
                b,
                &cards[i],
                self.card_target(&cards[i]),
            )
        }
    }
    fn results(&mut self, ui: &mut Ui, s: &SearchData) {
        ui.spacing = 0.;
        let filter = self.v.search_filter.min(SEARCH_FILTERS.len() - 1);
        let route = self.route.clone();
        match filter {
            0 => {
                let shelves = [("Artists", &s.artists), ("Albums", &s.albums), ("Playlists", &s.playlists)];
                if s.top.is_none() && s.tracks.is_empty() && shelves.iter().all(|k| k.1.is_empty()) {
                    return self.no_results(ui);
                }
                self.top_results(ui, s);
                for (label, cards) in &shelves[..2] {
                    self.shelf_strip(ui, label, cards)
                }
                self.track_shelf(ui, "Songs", &s.tracks, "", None);
                self.shelf_strip(ui, shelves[2].0, shelves[2].1);
                self.track_shelf(ui, "Videos", &s.videos, "", None);
            }
            1 | 2 => {
                let (label, tracks, group) = if filter == 1 { ("Songs", &s.tracks, SearchGroup::Tracks) } else { ("Videos", &s.videos, SearchGroup::Videos) };
                if tracks.is_empty() {
                    return self.empty_filter(ui, filter);
                }
                section_title(ui, tr(label));
                ui.space(8.);
                self.v.search_list = Some((ListKind::Tracks, ui.next_pos().y));
                let art = ui.available_width() >= TIGHT;
                self.rows(ui, Rows { name: tr("Search"), uri: "", tracks, order: None, own: None, limit: usize::MAX, art });
                self.search_more(ui, &route, s, group);
            }
            _ => {
                let (label, key, cards, group) = match filter {
                    3 => ("Albums", "albums", &s.albums, SearchGroup::Albums),
                    4 => ("Artists", "artists", &s.artists, SearchGroup::Artists),
                    _ => ("Playlists", "playlists", &s.playlists, SearchGroup::Playlists),
                };
                if cards.is_empty() {
                    return self.empty_filter(ui, filter);
                }
                self.tile_grid(ui, key, cards, Some(label));
                self.search_more(ui, &route, s, group);
            }
        }
    }
    /// The end of an endless list: loads the next page before the reader gets
    /// here, and shows progress or a way to try again.
    fn search_more(&mut self, ui: &mut Ui, route: &Route, s: &SearchData, group: SearchGroup) {
        if !s.next.contains_key(&group) {
            return;
        }
        let a = row(ui, 64.);
        let key = (route.clone(), group);
        if let Some(e) = self.v.search_errors.get(&key).copied() {
            text(
                ui,
                sub(a, 0., 12., a.width() - 140., 40.),
                e,
                14.,
                Weight::Medium,
                muted_color(),
            );
            let b = sub(a, a.width() - 122., 13., 122., 38.);
            if pill(
                ui,
                ("search-retry", group),
                b,
                tr("Try again"),
                Some(Icon::Repeat),
                false,
            ) {
                self.v.search_errors.remove(&key);
                self.load_more(route, s, group)
            }
            return;
        }
        if a.top() - ui.clip.bottom() < ui.clip.height() * 2. {
            self.load_more(route, s, group)
        }
        if a.intersects(&ui.clip) {
            spinner(ui, a.center(), 0.8)
        }
    }
    fn load_more(&mut self, route: &Route, s: &SearchData, group: SearchGroup) {
        let (Route::Search(q), Some(token)) = (route, s.next.get(&group)) else {
            return;
        };
        let key = (route.clone(), group);
        if self.v.rendering_old
            || self.v.search_errors.contains_key(&key)
            || !self.v.search_loading.insert(key)
        {
            return;
        }
        self.jobs
            .search_more(route.clone(), q.clone(), group, token.clone())
    }
    /// The best match and the first of each kind, on cards.
    fn top_results(&mut self, ui: &mut Ui, s: &SearchData) {
        let best = s.top.as_ref().map(|t| match t {
            TopResult::Card(c) => c.clone(),
            TopResult::Track(t) => as_card(t),
        });
        let songs = s.tracks.iter().filter(|t| best.as_ref().is_none_or(|b| b.uri != t.uri)).map(as_card);
        // The card of YouTube, then the first of each kind.
        let firsts = songs.take(1).chain([&s.albums, &s.artists, &s.playlists].into_iter().filter_map(|kind| kind.iter().find(|c| best.as_ref().is_none_or(|b| b.uri != c.uri)).cloned()));
        let mut cards: Vec<Card> = best.iter().cloned().chain(firsts).collect();
        cards.truncate(if cards.len() < 6 { 3 } else { 6 });
        section_title(ui, tr("Top Results"));
        ui.space(10.);
        let cols = if ui.available_width() >= 600. { 3 } else { 1 };
        for (n, b) in cells(ui, cards.len(), cols, vec2(20., 8.), 118.) {
            let c = &cards[n];
            let art = sub(b, 12., 14., 90., 90.);
            self.card(ui, ("top", n), b, c, self.card_target(c), (art, c.round), |d, ui, r, h| {
                ui.painter().fill(b, 8., Color::white(0.055 + 0.05 * h));
                d.cover(ui, art, &c.art, c.round, fallback(c));
                let w = b.width() - 128.;
                let title = item_title(&c.uri, &c.title);
                let lines = if ui.ctx.measure(title, 15., Weight::Medium).x > w { 2 } else { 1 };
                let words = clamp(ui, title, 15., Weight::Medium, w, lines);
                let y = 59. - lines as f32 * 10. - 9.;
                ui.painter().text(vec2(b.left() + 116., b.top() + y), &words, text_color());
                let line = card_line(c);
                let line = if c.track.is_some() { format!("{} · {line}", tr("Song")) } else { line.to_string() };
                text(ui, sub(b, 116., y + lines as f32 * 20. + 2., w - 34. * h, 18.), &line, 12., Weight::Regular, muted_color());
                d.card_play(ui, r.id, sub(b, b.width() - 42., 78., 32., 32.), c, h.max(d.plays(c)))
            })
        }
    }
    fn no_results(&mut self, ui: &mut Ui) {
        lower(ui);
        let title = tf(
            "Nothing found for “{query}”",
            &[("query", &ellipsize(self.v.query.trim(), 40))],
        );
        if state(ui, Icon::Search, &title, tr("Check the spelling, or paste a YouTube Music link"), Some((tr("Clear search"), Icon::Close))) {
            self.v.query.clear();
            self.v.focus_search = true;
            self.route = Route::Search(String::new());
            let r = self.route.clone();
            self.ensure(&r)
        }
    }
    // ----- cards -----

    /// What every card does: opens, plays, shows its menu. `draw` paints it and returns whether
    /// its play button was pressed. `art` is where the cover starts when the page opens.
    fn card(&mut self, ui: &mut Ui, key: impl Hash, b: Rect, c: &Card, menu: Menu, art: (Rect, bool), draw: impl FnOnce(&mut Self, &mut Ui, &Response, f32) -> bool) {
        self.v.right_targets.push((b, menu.clone()));
        let (r, _) = hit(ui, key, b, item_title(&c.uri, &c.title));
        let inside = r.held || r.hovered || self.over(ui, b);
        let h = ui.ctx.animate_bool(r.id.with("inside"), inside, Tuning::SNAP).clamp(0., 1.);
        if draw(self, ui, &r, h) {
            self.choose(ui.ctx, c, true)
        } else if r.clicked() {
            if !self.morph_card(c, art, fallback(c)) {
                self.choose(ui.ctx, c, false)
            }
        } else if r.secondary_clicked {
            self.popup(ui.ctx, menu)
        }
    }
    /// How many covers fit next to each other, and how wide they are then.
    pub fn tiles_across(&self, ui: &Ui) -> (usize, f32) {
        let w = ui.available_width() + TILE_GAP;
        let cols = (w / (self.look.card + TILE_GAP)).round().max(2.);
        (cols as usize, w / cols - TILE_GAP)
    }
    /// Cover, title and subtitle. `b` is as wide as the cover and `TILE_TEXT` taller.
    pub fn tile(&mut self, ui: &mut Ui, key: impl Hash, b: Rect, c: &Card, menu: Menu) {
        let w = b.width();
        let art = sub(b, 0., 0., w, w);
        self.card(ui, key, b, c, menu, (art, c.round), |d, ui, r, h| {
            let down = press(ui, r);
            d.cover(ui, art.shrink(down * 2.), &c.art, c.round, fallback(c));
            if !c.round {
                ui.painter().fill(art.shrink(down * 2.), cover_radius(w), shade(0.22 * h))
            }
            let on = d.audio.is_context_active(&c.uri);
            let put = if c.round { center } else { text };
            put(ui, sub(b, 0., w + 7., w, 19.), item_title(&c.uri, &c.title), 13., Weight::Semibold, if on { accent_color() } else { text_color() });
            put(ui, sub(b, 0., w + 25., w, 17.), &card_line(c), 12., Weight::Regular, muted_color());
            let z = (w * 0.26).clamp(32., 44.);
            d.card_play(ui, r.id, sub(b, w - z - 8., w - z - 8., z, z), c, h.max(d.plays(c)))
        })
    }
    /// A titled row of covers that scrolls sideways.
    pub fn shelf_strip(&mut self, ui: &mut Ui, title: &str, cards: &[Card]) {
        if cards.is_empty() {
            return;
        }
        ui.space(28.);
        let (_, w) = self.tiles_across(ui);
        self.sideways(ui, tr(title), None, cards.len(), w, TILE_GAP, w + TILE_TEXT, |d, ui, n, b| d.tile(ui, n, b, &cards[n], d.card_target(&cards[n])))
    }
    /// The pointer is over `a` and nothing floats in between, whichever widget inside takes the press.
    pub fn over(&self, ui: &Ui, a: Rect) -> bool {
        let above = |p| {
            self.v.menu.is_some()
                || [Self::sort_id(), Self::more_id()].iter().any(|id| ui.ctx.popup_open(*id))
                || self.v.search_history_open
                || self.v.import.is_some()
                || self.v.account.sheet.is_some()
                || self.v.share.is_some()
                || self.v.lyric_sheet
                || self.v.floating.iter().any(|r| r.contains(p))
        };
        inside(ui, a) && !ui.ctx.input.pointer.is_some_and(above)
    }
    pub fn heart(&mut self, ui: &mut Ui, key: impl Hash, a: Rect, t: &Track, shown: f32) {
        if local_files::is_local_uri(&t.uri) {
            return;
        }
        let on = self.saved(&t.uri);
        let (r, h) = hit(ui, key, a, if on { tr("Remove from Liked Songs") } else { tr("Add to Liked Songs") });
        let c = if on { accent_color().fade(0.86 + 0.14 * h) } else { muted_color().lerp(text_color(), h).fade(shown.max(h)) };
        let d = press(ui, &r);
        ui.painter().icon(a.center(), 17. + h - d * 2., Icon::Heart, c);
        if r.clicked() {
            self.like(ui.ctx, t)
        }
    }
    /// Artist names as links. Returns whether one of them took a right click.
    pub fn artist_line(&mut self, ui: &mut Ui, id: Id, a: Rect, t: &Track, size: f32) -> bool {
        let mut targets = Vec::new();
        let hit = artist_links(ui, id, a, &t.artists, &t.artist_names, size, Weight::Regular, muted_color(), &mut targets);
        for (r, artist) in targets {
            self.v.right_targets.push((r, Menu::artist(artist)));
        }
        match hit {
            Some(h) if h.secondary => {
                self.popup(ui.ctx, Menu::artist(h.artist));
                true
            }
            Some(h) => {
                self.v.expanded = false;
                self.open(ui.ctx, &h.artist.uri);
                false
            }
            None => false,
        }
    }

    // ----- the cover that flies from a card to the page it opens -----

    fn morph_hides_hero(&self, now: f64) -> bool {
        self.v.cover_morph.as_ref().is_some_and(|m| {
            if m.reverse {
                self.v.rendering_old
            } else if !self.v.rendering_old && m.dest_route == self.route {
                let x = if m.at >= 0. {
                    ((now - m.at).max(0.) / MORPH_DURATION).clamp(0., 1.) as f32
                } else {
                    0.
                };
                let fade = if self.v.page_in_at > 0. {
                    ((now - self.v.page_in_at) / MORPH_DURATION).clamp(0., 1.) as f32
                } else {
                    x
                };
                fade < 0.999
            } else {
                false
            }
        })
    }
    pub(crate) fn morph_open_overlay(
        &mut self,
        route: Route,
        art: ImageSet,
        round: bool,
        fallback: Icon,
        from: Rect,
    ) -> bool {
        self.morph_open(route, art, round, fallback, from, false)
    }
    fn morph_open(
        &mut self,
        route: Route,
        art: ImageSet,
        round: bool,
        fallback: Icon,
        from: Rect,
        remember: bool,
    ) -> bool {
        if !matches!(route, Route::Item(..)) || route == self.route {
            return false;
        }
        let origin = self.route.clone();
        let round = [round, route.uri().starts_with("wavly:artist:")];
        self.v.cover_morph = Some(CoverMorph {
            art: art.clone(),
            round,
            fallback,
            from,
            to: Rect::default(),
            dest_route: route.clone(),
            at: -1.,
            reverse: false,
        });
        self.v.morph_back = remember.then(|| MorphBack {
            origin,
            dest: route.clone(),
            art,
            round,
            fallback,
            card: from,
            hero: None,
        });
        self.v.next_transition = Some(Transition::Morph);
        self.go(route);
        true
    }
    fn morph_card(
        &mut self,
        c: &Card,
        (cover, round): (Rect, bool),
        fallback: Icon,
    ) -> bool {
        if c.track.is_some() {
            return false;
        }
        let Some(route) = Route::link(&c.uri) else {
            return false;
        };
        if !matches!(route, Route::Item(..)) || route == self.route {
            return false;
        }
        if let Route::Search(q) = &self.route {
            let q = q.clone();
            self.extra.remember(&q);
            self.remember_history(recent_item_from_card(c));
        }
        self.morph_open(route, c.art.clone(), round, fallback, cover, true)
    }
    pub(crate) fn draw_cover_morph(
        &mut self,
        ui: &mut Ui,
        body: Option<Rect>,
        hero: Rect,
        page_ready: bool,
        scroll_y: f32,
    ) {
        if self.extra.reduce {
            self.v.cover_morph = None;
            return;
        }
        if let Some(m) = &mut self.v.cover_morph {
            if m.at < 0. {
                m.at = ui.ctx.time;
            }
            if !m.reverse && m.to.width() < 1. {
                m.to = hero;
            }
        } else {
            return;
        }
        let m = self.v.cover_morph.clone().unwrap();
        let target = if m.reverse {
            m.to
        } else {
            m.to.translate(vec2(0., -scroll_y))
        };
        let x = ((ui.ctx.time - m.at).max(0.) / MORPH_DURATION).clamp(0., 1.) as f32;
        let late_page = self.v.page_in_at > 0.0;
        let fade_t = if page_ready {
            if late_page {
                ((ui.ctx.time - self.v.page_in_at) / MORPH_DURATION).clamp(0., 1.) as f32
            } else {
                x
            }
        } else {
            0.
        };
        if page_ready && late_page && fade_t < 1. {
            ui.ctx.request_repaint();
        }
        if x < 1. {
            ui.ctx.request_repaint();
        }
        let e = 1. - (1. - x).powi(3);
        let lerp = |a: f32, b: f32| a + (b - a) * e;
        let a = Rect {
            min: vec2(lerp(m.from.min.x, target.min.x), lerp(m.from.min.y, target.min.y)),
            max: vec2(lerp(m.from.max.x, target.max.x), lerp(m.from.max.y, target.max.y)),
        };
        let [from, to] = m.round.map(|r| r as u8 as f32);
        if let Some(body) = body {
            let old_clip = ui.clip;
            let old_mask = ui.mask;
            let view = Rect {
                min: vec2(body.min.x - 30., body.min.y),
                max: vec2(body.max.x + 30., body.max.y),
            };
            ui.clip = old_clip.intersect(view);
            ui.mask = ui.painter().add_mask(
                view,
                0.,
                false,
                rust_glass::paint::Feather {
                    top: 14.,
                    ..Default::default()
                },
            );
            self.morph_cover(ui, a, &m.art, lerp(from, to), m.fallback, 1.);
            ui.clip = old_clip;
            ui.mask = old_mask;
        } else {
            self.morph_cover(ui, a, &m.art, lerp(from, to), m.fallback, 1.);
        }
    }

    // ----- opening and playing -----

    pub fn choose(&mut self, ctx: &mut Context, c: &Card, autoplay: bool) {
        if let Route::Search(q) = &self.route {
            let q = q.clone();
            self.extra.remember(&q);
            self.remember_history(recent_item_from_card(c));
        }
        if let Some(t) = &c.track {
            if self.current(&t.uri) {
                if self.v.recent_start.as_ref().is_some_and(|(uri, at)| uri == &t.uri && ctx.time - *at < 0.45) {
                    return;
                }
                self.toggle()
            } else if self.track_blocked(t) {
                ctx.toast(Some(Icon::Warning), tr("This artist is blocked."));
            } else {
                let page = self.pages.get(&self.route).cloned();
                let context =
                    page.as_deref()
                        .and_then(Page::playback)
                        .and_then(|(label, uri, tracks)| {
                            let idx = tracks.iter().position(|x| x.uri == t.uri)?;
                            (tracks.len() > 1)
                                .then(|| (label.to_string(), uri.to_string(), tracks.to_vec(), idx))
                        });
                self.v.recent_start = Some((t.uri.clone(), ctx.time));
                if let Some((label, uri, ts, idx)) = context {
                    self.start(&label, &uri, &ts, idx);
                } else {
                    self.single(t);
                }
            }
        } else if autoplay {
            if self.current(&c.uri) {
                // Its button says Pause, also when the song came from a list.
                self.toggle()
            } else if let Some(r) = Route::link(&c.uri) {
                self.play_route(ctx, r)
            } else {
                self.open(ctx, &c.uri)
            }
        } else {
            self.open(ctx, &c.uri)
        }
    }
    /// 1 while the card plays, 0 otherwise.
    fn plays(&self, c: &Card) -> f32 {
        self.playing(if is_liked(&c.uri) { LIKED } else { &c.uri }) as u8 as f32
    }
    /// The play button of a card, as visible as `shown` says.
    fn card_play(&self, ui: &mut Ui, id: Id, b: Rect, c: &Card, shown: f32) -> bool {
        // Register the same target on every frame, even when the overlay is transparent.
        let u = if is_liked(&c.uri) { LIKED } else { &c.uri };
        let busy = self.v.pending_play.as_ref().is_some_and(|r| r.uri() == u);
        let old = ui.opacity;
        let key = id.with("play-overlay");
        if !busy {
            ui.opacity *= shown
        }
        let clicked = play(ui, key, b, self.plays(c) > 0., busy);
        ui.opacity = old;
        clicked
    }
    fn card_target(&self, c: &Card) -> Menu {
        if let Some(t) = &c.track {
            Menu::track(t.clone(), None)
        } else if c.kind == EntityKind::Artist || c.uri.starts_with("wavly:artist:") {
            Menu::artist(ArtistRef {
                uri: c.uri.clone(),
                name: c.title.clone(),
            })
        } else {
            Menu::Details(c.uri.clone(), c.title.clone(), false)
        }
    }
}
#[test]
fn play_target_survives_hover_and_press() {
    use rust_glass::input::Event::*;
    let mut ctx = Context::new();
    let mut clicks = 0;
    for n in 0..90 {
        let events = match n {
            1 => vec![PointerMoved(vec2(60., 50.))],
            21 => vec![PointerMoved(vec2(170., 50.))],
            60 => vec![PointerDown],
            70 => vec![PointerUp],
            _ => vec![],
        };
        ctx.begin_frame(vec2(400., 200.), 1., n as f64 / 60., &events);
        let a = rect(20., 20., 180., 60.);
        region(&mut ctx, "page", a, |ui| {
            let (r, _) = hit(ui, "song", a, "Song");
            let over = inside(ui, a);
            let h = ui.ctx.animate_bool(r.id.with("inside"), over, Tuning::SNAP);
            assert!(!r.clicked());
            if n > 22 {
                assert!(h > 0.95)
            }
            if play(
                ui,
                r.id.with("play-overlay"),
                rect(150., 30., 40., 40.),
                false,
                false,
            ) {
                clicks += 1
            }
        });
        ctx.end_frame()
    }
    assert_eq!(clicks, 1)
}

#[test]
fn a_page_with_missing_fields_shows_only_what_is_known() {
    let tracks = vec![Track { uri: "wavly:track:x".into(), ..Default::default() }];
    let page = Page::Album(AlbumPage { tracks, ..Default::default() });
    let h = Head::of(&page).unwrap();
    assert_eq!(h.title, "Untitled");
    assert_eq!(h.facts, ["1 song"]);
    let owned = |owner: &str| Page::List(PlaylistPage { title: "Mix".into(), owner: owner.into(), ..Default::default() });
    assert_eq!(Head::of(&owned("Loop Collective")).unwrap().owner, "Loop Collective");
    assert_eq!(Head::of(&owned("31abcdefghijklmnopqrstuvw0xy")).unwrap().owner, "");
    assert!(Head::of(&owned("You")).unwrap().own);
}
#[test]
fn the_flying_cover_lands_where_the_head_draws_it() {
    let body = rect(328., 0., 988., 844.);
    assert_eq!(Desk::hero_slot(body, 24.), rect(328., 24., HEAD, HEAD));
    // A very wide page keeps its left edge.
    let wide = rect(0., 0., PAGE + 200., 900.);
    assert_eq!(Desk::hero_slot(wide, 0.).left(), 0.);
    assert_eq!(Desk::hero_slot(rect(0., 0., TIGHT - 1., 500.), 0.).width(), TIGHT_HEAD);
}
