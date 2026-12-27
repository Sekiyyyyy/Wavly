//! The library: the column that is always there, its cover grid, track tables, local files and settings.
use super::*;
use menus::Menu;
use std::rc::Rc;

/// Library filters. At most four choices; none selected means everything.
pub const KINDS: [&str; 3] = ["Playlists", "Albums", "Artists"];
const SHORTCUTS: [(&str, &str); 15] = [
    ("Space", "Play or pause"),
    ("Ctrl ← →", "Previous or next"),
    ("Shift ← →", "5 seconds back or ahead"),
    ("Ctrl S", "Shuffle"),
    ("Ctrl R", "Repeat"),
    ("Ctrl ↑ ↓", "Volume"),
    ("M", "Mute"),
    ("Ctrl K", "Search"),
    ("Alt ← →", "Back or forward"),
    ("L", "Lyrics"),
    ("Q", "Queue"),
    ("F11", "Full screen"),
    ("Esc", "Close"),
    ("Ctrl + −", "Zoom"),
    ("Ctrl 0", "Default size"),
];

/// A filtered and sorted library, kept until something it is made of changes.
pub struct Found {
    page: Arc<Page>,
    kind: Option<usize>,
    sort: LibrarySort,
    q: String,
    items: Rc<Vec<LibraryItem>>,
}
/// A track table.
pub struct Rows<'a> {
    pub name: &'a str,
    pub uri: &'a str,
    pub tracks: &'a [Track],
    /// Row order into `tracks`, when the listener sorted the list.
    pub order: Option<&'a [usize]>,
    /// Set for the listener's own playlist: its rows can be moved and removed from the menu.
    pub own: Option<&'a PlaylistPage>,
    pub limit: usize,
    /// Album pages leave covers out, they would all be the same.
    pub art: bool,
}
pub fn item_route(i: &LibraryItem) -> Option<Route> {
    Route::link(&i.uri)
}
/// "Album, Vera Lund": the kind first, then whatever is known.
pub fn item_line(i: &LibraryItem) -> String {
    use LibraryKind::*;
    let raw_kind = match i.kind {
        Playlist => "Playlist",
        Album => "Album",
        Artist => "Artist",
        LikedSongs | Other => "",
    };
    let kind = tr(raw_kind);
    let count = i.count.filter(|_| i.kind == LikedSongs && i.subtitle.is_empty()).map(|n| {
        let count = n.to_string();
        if n == 1 {
            tf("{count} song", &[("count", &count)])
        } else {
            tf("{count} songs", &[("count", &count)])
        }
    });
    let more = count.as_deref().unwrap_or(&i.subtitle);
    let more = if more == kind || more == raw_kind || !readable(more) { "" } else { i18n::label(more) };
    [kind, more].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ")
}
/// Owners who never chose a name come as a generated id, which tells a reader nothing.
pub fn readable(name: &str) -> bool {
    let generated = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    !(name.len() >= 20 && name.bytes().all(generated) && name.bytes().any(|b| b.is_ascii_digit()))
}
pub fn item_card(i: &LibraryItem) -> Card {
    let round = i.kind == LibraryKind::Artist;
    let uri = item_route(i).map_or_else(|| i.uri.clone(), |r| r.uri().to_owned());
    let title = item_title(&i.uri, &i.name).to_owned();
    Card { uri, kind: if round { EntityKind::Artist } else { EntityKind::Other }, title, subtitle: item_line(i), art: i.art.clone(), color: i.color, round, track: None }
}
/// Whether an entry belongs under `kind`, an index into [`KINDS`].
fn fits(i: &LibraryItem, kind: usize) -> bool {
    use LibraryKind::*;
    match kind {
        0 => matches!(i.kind, Playlist | LikedSongs),
        1 => i.kind == Album,
        _ => i.kind == Artist,
    }
}
/// The later of the days an entry was played and saved.
fn used(i: &LibraryItem) -> &str {
    if i.played_at > i.added_at { &i.played_at } else { &i.added_at }
}
/// Sorts by creator: what is yours, then everybody else by name, then what has no creator.
fn creator(i: &LibraryItem) -> (u8, String, String) {
    let by = match i.kind {
        LibraryKind::LikedSongs => "You",
        LibraryKind::Artist => &i.name,
        _ => Some(&*i.subtitle).filter(|s| readable(s)).unwrap_or_default(),
    };
    (if by == "You" { 0 } else if by.is_empty() { 2 } else { 1 }, by.to_lowercase(), i.name.to_lowercase())
}
/// Entries of one kind that match `q`, sorted, pinned ones first.
fn filter<'a>(all: impl Iterator<Item = &'a LibraryItem>, kind: Option<usize>, q: &str, sort: LibrarySort) -> Vec<LibraryItem> {
    let q = q.trim().to_lowercase();
    let mut seen = HashSet::new();
    let mut out: Vec<_> = all
        .filter(|i| {
            // Every artist has the subtitle "Artist", so it says nothing about a match.
            kind.is_none_or(|k| fits(i, k)) && (q.is_empty() || i.name.to_lowercase().contains(&q) || i.kind != LibraryKind::Artist && i.subtitle.to_lowercase().contains(&q))
        })
        .filter(|i| q.is_empty() || seen.insert(&i.uri))
        .cloned()
        .collect();
    // All of these are stable: what has no date keeps its order.
    match sort {
        LibrarySort::Recents => out.sort_by(|a, b| used(b).cmp(used(a))),
        LibrarySort::Added => out.sort_by(|a, b| b.added_at.cmp(&a.added_at)),
        LibrarySort::Name => out.sort_by_cached_key(|i| i.name.to_lowercase()),
        LibrarySort::Creator => out.sort_by_cached_key(creator),
    }
    // Liked Songs were never saved on a day, and would end up last for it.
    let undated = |i: &LibraryItem| {
        i.kind == LibraryKind::LikedSongs
            && match sort {
                LibrarySort::Recents => used(i).is_empty(),
                LibrarySort::Added => i.added_at.is_empty(),
                _ => false,
            }
    };
    out.sort_by_key(|i| (!i.pinned, !undated(i)));
    out
}

impl Desk {
    /// What the column and the library page show, or the `whole` library for the rail.
    pub fn found(&mut self, whole: bool) -> Option<Rc<Vec<LibraryItem>>> {
        self.sorted(whole as usize, self.v.kind.filter(|_| !whole), String::new())
    }
    fn sorted(&mut self, slot: usize, kind: Option<usize>, q: String) -> Option<Rc<Vec<LibraryItem>>> {
        let page = self.pages.get(&Route::library())?.clone();
        let sort = self.extra.library_sort;
        if let Some(f) = self.v.found[slot].as_ref().filter(|f| Arc::ptr_eq(&f.page, &page) && (f.kind, f.sort) == (kind, sort) && f.q == q) {
            return Some(f.items.clone());
        }
        let Page::Library(l) = &*page else { return None };
        let items = Rc::new(filter(l.items.iter(), kind, &q, sort));
        self.v.found[slot] = Some(Found { page, kind, sort, q, items: items.clone() });
        Some(items)
    }
    pub fn fold_library(&mut self, fold: bool) {
        if self.extra.compact != fold {
            self.extra.compact = fold;
            self.save()
        }
    }
    pub fn sort_id() -> Id {
        Id::new("library-sort")
    }
    fn sort_button(&mut self, ui: &mut Ui, a: Rect, label: &str) {
        self.v.library_sort = a;
        let on = ui.ctx.popup_open(Self::sort_id());
        if icon(ui, "sort", a, Icon::Sort, label, on) {
            ui.ctx.toggle_popup(Self::sort_id())
        }
    }
    /// Sort orders, and views of the column. It stays open, so they can be tried one after another.
    pub fn library_menu(&mut self, ctx: &mut Context) {
        let anchor = std::mem::take(&mut self.v.library_sort);
        if anchor.width() < 1. && ctx.popup_open(Self::sort_id()) {
            ctx.set_popup(Self::sort_id(), false)
        }
        rust_glass::widgets::popup::popup(ctx, Self::sort_id(), anchor, 208., |ui| {
            let title = |ui: &mut Ui, s: &str| {
                let a = row(ui, 28.);
                text(ui, sub(a, 12., 2., a.width() - 24., 26.), s, 12.5, Weight::Semibold, muted_color())
            };
            let before = self.extra.library_sort;
            title(ui, tr("Sort by"));
            for (sort, label) in LibrarySort::ALL {
                if ui.add(MenuItem::new(tr(label)).checked(sort == before)).clicked() {
                    self.extra.library_sort = sort
                }
            }
            if before != self.extra.library_sort {
                self.save()
            }
        })
    }
    /// Filters for the kinds the library has, in as many lines as they need. Returns their height.
    fn kinds(&mut self, ui: &mut Ui, a: Rect) -> f32 {
        let size = 12.5;
        // The chosen one stays even when nothing is left of its kind, so it can be turned off.
        let all = self.library();
        let shown: Vec<usize> = (0..KINDS.len()).filter(|k| self.v.kind == Some(*k) || all.iter().any(|i| fits(i, *k))).collect();
        let words: Vec<f32> = shown.iter().map(|k| ui.ctx.measure(tr(KINDS[*k]), size, Weight::Semibold).x).collect();
        let spare = (a.width() + 4. - words.iter().map(|w| w + 4.).sum::<f32>()) / words.len().max(1) as f32;
        let pad = if spare < 14. { 22. } else { spare.min(28.) };
        let widths: Vec<f32> = words.iter().map(|w| w + pad).collect();
        let at = flow(&widths, 4., a.width());
        for (n, i) in shown.into_iter().enumerate() {
            let on = self.v.kind == Some(i);
            if chip(ui, ("kind", i), sub(a, at[n].0, at[n].1 as f32 * 32., widths[n], 28.), tr(KINDS[i]), size, on) {
                self.v.kind = (!on).then_some(i)
            }
        }
        28. + 32. * at.last().map_or(0, |p| p.1) as f32
    }
    /// The library as covers, for people who search by eye. It follows the filters of the column.
    pub fn library_page(&mut self, ui: &mut Ui) {
        ui.spacing = 0.;
        page_title(ui, tr("Library"));
        ui.space(12.);
        {
            let a = Rect::from_min_size(ui.next_pos(), vec2(ui.available_width(), 32.));
            let kinds = self.kinds(ui, sub(a, 0., 0., (a.width() - 114.).min(480.), 28.));
            row(ui, kinds);
            self.sort_button(ui, sub(a, a.width() - 102., -2., 32., 32.), tr("Sort"));
            if icon(ui, "import", sub(a, a.width() - 67., -2., 32., 32.), Icon::Upload, tr("Import playlist"), false) {
                self.open_import()
            }
            if icon(ui, "create", sub(a, a.width() - 32., -2., 32., 32.), Icon::Plus, tr("Create playlist"), false) {
                self.popup(ui.ctx, Menu::Create)
            }
            ui.space(16.);
        }
        let items = self.found(false).unwrap_or_default();
        if items.is_empty() {
            state(ui, Icon::Library, tr("Nothing here"), tr("Choose another filter, or clear the search"), None);
            return;
        }
        let (cols, z) = self.tiles_across(ui);
        for (n, b) in cells(ui, items.len(), cols, vec2(pages::TILE_GAP, 22.), z + pages::TILE_TEXT) {
            let i = &items[n];
            self.tile(ui, ("tile", &i.uri), b, &item_card(i), Menu::library_item(i));
        }
    }
    pub fn current(&self, u: &str) -> bool {
        self.audio.now_playing.as_ref().is_some_and(|t| t.uri == u)
    }
    pub fn playing(&self, u: &str) -> bool {
        self.audio.is_playing() && (self.current(u) || self.audio.is_context_active(u))
    }
    /// Pressing this row pauses or resumes instead of starting over.
    fn is_here(&self, u: &str, t: &Track, _idx: usize) -> bool {
        self.current(&t.uri) && self.audio.context_uri == u
    }
    pub fn play_index(&mut self, name: &str, u: &str, ts: &[Track], idx: usize, now: f64) {
        if ts.get(idx).is_none_or(|t| self.track_blocked(t)) {
            return;
        }
        if self.is_here(u, &ts[idx], idx) {
            if self.v.recent_start.as_ref().is_some_and(|(uri, at)| uri == &ts[idx].uri && now - *at < 0.45) {
                return;
            }
            self.toggle()
        } else {
            self.v.recent_start = Some((ts[idx].uri.clone(), now));
            self.start(name, u, ts, idx)
        }
    }
    pub fn rows(&mut self, ui: &mut Ui, list: Rows) {
        let ts = list.tracks;
        let len = list.order.map_or(ts.len(), |o| o.len().min(ts.len()));
        let (w, h) = (ui.available_width(), if list.art { 54. } else { 46. });
        // Song, artist, album and time, in the widths Wavly has always had. Narrow tables and
        // albums put the artist below the title.
        let wide = list.art && w >= 560.;
        let album = wide && ts.iter().take(30).any(|t| t.album.as_ref().is_some_and(|a| !a.name.is_empty()));
        let (song_w, by_w) = match (wide, album) {
            (false, _) => (w - 84., 0.),
            (true, false) => (w * 0.5, w * 0.37),
            (true, true) => (w * 0.365, w * 0.2525),
        };
        let text_x = if list.art { 59. } else { 46. };
        let line = |ui: &mut Ui, y: f32, x: f32, w: f32, shown: f32| ui.painter().fill(rect(x, y, w, 1.), 0., Color::white(0.075 * shown));
        if wide {
            let a = row(ui, 30.);
            let mut name = |x: f32, s: &str| text(ui, sub(a, x, 0., 120., 26.), s, 12., Weight::Medium, muted_color());
            name(7., tr("Song"));
            name(song_w, tr("Artist"));
            if album {
                name(song_w + by_w, tr("Album"))
            }
            right(ui, sub(a, w - 98., 0., 80., 26.), tr("Time"), 12., Weight::Medium, muted_color());
        }
        let n = list.limit.min(len);
        let area = row(ui, h * n as f32);
        // Only rows in view are laid out, so three thousand cost the same as twenty.
        let first = ((ui.clip.top() - area.top()) / h).floor().max(0.) as usize;
        let last = (((ui.clip.bottom() - area.top()) / h).ceil().max(0.) as usize).min(n);
        for i in first..last {
            let src = list.order.map_or(i, |o| o.get(i).copied().unwrap_or(i));
            let Some(t) = ts.get(src) else { continue };
            let b = sub(area, 0., h * i as f32, w, h);
            let mid = |x: f32, w: f32| sub(b, x, 0., w, h);
            let id = ui.make_id(("row", list.limit, i, &t.uri));
            let source = list.own.and_then(|l| l.uids.get(src).filter(|x| !x.is_empty()).map(|x| (list.uri.to_owned(), x.clone())));
            self.v.right_targets.push((b, Menu::track(t.clone(), source.clone())));
            let name = if t.title.is_empty() { tr("Untitled") } else { item_title(&t.uri, &t.title) };
            let (r, _) = hit(ui, id, b, name);
            let menu_open = matches!(&self.v.menu, Some(Menu::Song(song, _)) if song.uri == t.uri);
            let inside = r.hovered || self.over(ui, b) || menu_open;
            let hover = ui.ctx.animate_bool(id.with("inside"), inside, Tuning::SNAP).clamp(0., 1.);
            let on = self.current(&t.uri);
            let shown = hover.max(on as u8 as f32);
            line(ui, b.top(), b.left(), w, 1. - shown);
            ui.painter().fill(b, if list.art { 12. } else { 8. }, Color::white(if on { 0.12 } else { 0.07 * hover }));
            let glyph = if self.audio.is_playing() && self.is_here(list.uri, t, i) { Icon::Pause } else { Icon::Play };
            // The play sign sits on the cover, or takes the place of the number.
            let (sign, ink) = if list.art {
                let art = sub(b, 7., 7., 40., 40.);
                self.cover(ui, art, &t.art, false, Icon::Music);
                ui.painter().fill(art, cover_radius(40.), shade(0.5 * shown));
                (art.center(), Color::hex(0xffdfe5))
            } else {
                center(ui, mid(0., 40.), &(i + 1).to_string(), 13., Weight::Regular, muted_color().fade(1. - shown));
                (mid(0., 40.).center(), text_color())
            };
            if on && hover < 0.5 {
                bars(ui, sign, 14., self.audio.is_playing())
            } else {
                ui.painter().icon(sign, 17., glyph, ink.fade(hover))
            }
            let y = h * 0.5;
            let below = !wide && !t.artist_names.is_empty();
            let title_w = (song_w - text_x - 12.).max(60.);
            let badge = if t.explicit { 22. } else { 0. };
            let used = ui.ctx.measure(name, 13., Weight::Medium).x.min(title_w - badge);
            text(ui, sub(b, text_x, if below { y - 19. } else { y - 10. }, title_w - badge, 20.), name, 13., Weight::Medium, if on { accent_color() } else { text_color() });
            if t.explicit {
                explicit_badge(ui, sub(b, text_x + used + 5., if below { y - 18. } else { y - 9. }, 17., 18.));
            }
            let mut on_artist = false;
            if below || wide {
                let at = if below { sub(b, text_x, y, title_w, 18.) } else { sub(b, song_w, y - 9., by_w - 10., 18.) };
                on_artist = self.artist_line(ui, id.with("by"), at, t, if below { 12. } else { 13. })
            }
            if let Some(al) = t.album.as_ref().filter(|_| album) {
                let a = sub(b, song_w + by_w, y - 9., w - song_w - by_w - 96., 18.);
                if link_text_ex(ui, id.with("album"), a, &al.name, 13., Weight::Regular, muted_color()).0 && !al.uri.is_empty() {
                    self.open(ui.ctx, &al.uri)
                }
            }
            // The menu takes the place of the time.
            self.heart(ui, id.with("like"), sub(b, w - 84., y - 15., 30., 30.), t, hover);
            let time = if t.duration_ms == 0 { "–".into() } else { format_ms(t.duration_ms) };
            right(ui, mid(w - 68., 50.), &time, 13., Weight::Regular, muted_color().fade(1. - hover));
            let old = ui.opacity;
            ui.opacity *= hover;
            let dots = frame::ghost(ui, id.with("dots"), sub(b, w - 46., y - 15., 30., 30.), Icon::Ellipsis, 16., tr("Song options"), false);
            ui.opacity = old;
            if dots || r.secondary_clicked && !on_artist {
                self.popup(ui.ctx, Menu::track(t.clone(), source))
            } else if r.clicked() {
                if self.track_blocked(t) {
                    ui.ctx.toast(Some(Icon::Warning), tr("This artist is blocked."))
                } else {
                    if let Route::Search(q) = &self.route {
                        let q = q.clone();
                        self.extra.remember(&q);
                        self.remember_history(recent_item_from_track(t));
                    }
                    let ordered: Vec<Track>;
                    let play_ts: &[Track] = if let Some(o) = list.order {
                        ordered = o.iter().filter_map(|&j| ts.get(j).cloned()).collect();
                        &ordered
                    } else {
                        ts
                    };
                    self.play_index(list.name, list.uri, play_ts, i, ui.ctx.time)
                }
            }
        }
    }
    pub fn files(&mut self, ui: &mut Ui, ts: &[Track]) {
        ui.spacing = 0.;
        page_title(ui, tr("Local files"));
        let folders = self.prefs.local_folders.clone();
        if folders.is_empty() && ts.is_empty() {
            if state(ui, Icon::Folder, tr("No music folders yet"), tr("Add one or drop it here: MP3, M4A, AAC, FLAC, Ogg, WAV"), Some((tr("Add folder"), Icon::Plus))) {
                self.jobs.pick_folder()
            }
            return;
        }
        ui.space(12.);
        for (i, path) in folders.iter().enumerate() {
            let a = row(ui, 36.);
            let (_, h) = hit(ui, ("folder", i), a, path);
            ui.painter().fill(a, 10., Color::white(0.05 * h));
            ui.painter().icon(vec2(a.left() + 14., a.center().y), 17., Icon::Folder, muted_color());
            text(ui, sub(a, 34., 0., a.width() - 76., 36.), path, 13., Weight::Regular, muted_color().lerp(text_color(), h));
            if !self.v.scanning && icon(ui, ("remove", i), sub(a, a.width() - 34., 1., 34., 34.), Icon::Close, tr("Remove folder"), false) {
                self.forget_folder(path)
            }
        }
        ui.space(8.);
        let (add, again) = (tr("Add folder"), if self.v.scanning { tr("Scanning…") } else { tr("Rescan") });
        let [add_w, again_w] = [add, again].map(|s| ui.ctx.measure(s, 13., Weight::Semibold).x + 56.);
        let spare = ui.available_width() - add_w - again_w - 24.;
        // Next to a side panel the filter gets a line of its own.
        let w = if spare < 120. { ui.available_width() } else { spare.min(320.) };
        let at = flow(&[add_w, again_w, w], 8., ui.available_width());
        let a = row(ui, 36. + 44. * at[2].1 as f32);
        let place = |n: usize, w: f32| sub(a, at[n].0, 44. * at[n].1 as f32, w, 36.);
        if pill(ui, "add", place(0, add_w), add, Some(Icon::Plus), false) {
            self.jobs.pick_folder()
        }
        if pill(ui, "rescan", place(1, again_w), again, Some(Icon::Repeat), false) {
            self.scan()
        }
        self.v.editing |= ui.in_rect("local-filter", sub(a, a.width() - w, 44. * at[2].1 as f32, w, 36.), |ui| ui.add(TextEdit::new(&mut self.v.local_filter).search().hint(tr("Filter")).width(w)).focused);
        ui.space(12.);
        let q = self.v.local_filter.trim().to_lowercase();
        let filter: Vec<Track> = if q.is_empty() {
            vec![]
        } else {
            ts.iter().filter(|t| t.title.to_lowercase().contains(&q) || t.artist_names.to_lowercase().contains(&q)).cloned().collect()
        };
        let songs = if q.is_empty() { ts } else { &filter };
        if songs.is_empty() {
            let (title, hint) = if q.is_empty() {
                (tr("No songs in these folders"), tr("Add another one, or rescan after copying music here"))
            } else {
                (tr("No songs match the filter"), tr("Try part of a title or an artist"))
            };
            state(ui, Icon::Music, title, hint, None);
        } else {
            self.rows(ui, Rows { name: tr("Local files"), uri: LOCAL, tracks: songs, order: None, own: None, limit: usize::MAX, art: ui.available_width() >= pages::TIGHT })
        }
    }
    fn forget_folder(&mut self, path: &str) {
        self.prefs.local_folders.retain(|p| p != path);
        self.save();
        let root = PathBuf::from(path);
        let jobs = self.jobs.clone();
        self.v.scanning = true;
        let keep: Vec<_> = self.prefs.local_folders.iter().map(PathBuf::from).collect();
        tokio::task::spawn_blocking(move || {
            let mut files = local_files::load_registry();
            files.retain(|f| !f.path.starts_with(&root) || keep.iter().any(|k| f.path.starts_with(k)));
            jobs.send(Event::Scanned(local_files::save_registry(&files).is_ok()))
        });
    }
    /// The four looks, each with a small picture of itself.
    fn themes(&mut self, ui: &mut Ui) {
        let cols = if ui.available_width() < 560. { 1 } else { 2 };
        for (n, b) in cells(ui, theme::ALL.len(), cols, vec2(12., 12.), 84.) {
            let m = &theme::ALL[n];
            let on = self.extra.theme == m.id;
            let (r, h) = hit(ui, ("theme", n), b, m.name);
            let mut p = ui.painter();
            p.fill(b, 18., Color::white(0.05 + 0.05 * h));
            p.stroke(b, 18., if on { 2. } else { 1. }, if on { accent_color() } else { Color::white(0.1) });
            // The colors as they are, whichever look is on.
            let show = |c: Color| if theme::ThemeId::Pearl == self.extra.theme && c != m.accent { Color::rgba(1. - c.r, 1. - c.g, 1. - c.b, c.a) } else { c };
            let mini = sub(b, 12., 12., 84., 60.);
            p.fill(mini, 10., show(m.frame));
            p.fill(sub(mini, 6., 6., 18., 48.), 5., show(m.panel));
            p.fill(sub(mini, 28., 6., 50., 32.), 5., show(m.panel));
            p.fill(sub(mini, 28., 42., 50., 12.), Corner::Capsule, show(m.panel));
            p.fill(sub(mini, 33., 47., 24., 2.5), Corner::Capsule, m.accent);
            drop(p);
            text(ui, sub(b, 112., 18., b.width() - 148., 24.), tr(m.name), 14., Weight::Semibold, text_color());
            text(ui, sub(b, 112., 42., b.width() - 124., 20.), tr(m.about), 13., Weight::Regular, muted_color());
            if on {
                ui.painter().icon(vec2(b.right() - 24., b.top() + 30.), 18., Icon::Check, accent_color())
            }
            if r.clicked() && !on {
                self.extra.theme = m.id;
                self.save()
            }
        }
        ui.space(8.)
    }
    pub fn settings(&mut self, ui: &mut Ui) {
        page_title(ui, tr("Settings"));
        group(ui, tr("Wavly account"));
        self.account_settings(ui);
        group(ui, tr("Connected accounts"));
        self.service_settings(ui);
        group(ui, tr("Library and backup"));
        self.library_settings(ui);
        group(ui, tr("Appearance"));
        self.themes(ui);
        let b = self.setting(ui, tr("Surfaces"));
        let mut surface = self.extra.solid as usize;
        if ui.in_rect("surfaces", b, |ui| ui.add(Segmented::new(&mut surface, &[tr("Liquid Glass"), tr("Solid")]).width(b.width()))).changed() {
            self.extra.solid = surface == 1;
            self.save()
        }
        para(ui, if self.extra.solid { tr("Opaque panels. The lightest choice for your graphics card.") } else { tr("Panels bend and blur what is behind them.") });
        self.zoom_level(ui);
        if self.setting_switch(ui, tr("Blurred artwork"), !self.extra.plain) {
            self.extra.plain ^= true;
            self.save()
        }
        let b = self.setting(ui, tr("Artwork quality"));
        let mut quality = self.extra.artwork as usize;
        let labels = ArtworkQuality::ALL.map(|q| tr(q.label()));
        if ui.in_rect("artwork-quality", b, |ui| ui.add(Segmented::new(&mut quality, &labels).width(b.width()))).changed() {
            self.set_artwork(ui.ctx, ArtworkQuality::ALL[quality])
        }
        para(
            ui,
            match self.extra.artwork {
                ArtworkQuality::Low => tr("Loads the smallest covers. Saves traffic and memory, but looks soft."),
                ArtworkQuality::Default => tr("Loads covers as large as they are shown."),
                ArtworkQuality::Highest => tr("Loads the original of large covers, up to 700 KB each."),
            },
        );
        let b = self.setting(ui, tr("Frame rate limit"));
        let mut limit = match self.extra.fps_limit {
            FpsLimit::Fps60 => 0,
            FpsLimit::Fps90 => 1,
            FpsLimit::Adaptive => 2,
        };
        let fps_labels = [tr("60 fps"), tr("90 fps"), tr("Adaptive")];
        if ui
            .in_rect("fps-limit", b, |ui| {
                ui.add(Segmented::new(&mut limit, &fps_labels).width(b.width()))
            })
            .changed()
        {
            self.extra.fps_limit = match limit {
                0 => FpsLimit::Fps60,
                1 => FpsLimit::Fps90,
                _ => FpsLimit::Adaptive,
            };
            self.save();
        }
        para(ui, tr("Adaptive follows the display refresh rate."));
        if self.setting_switch(ui, tr("Energy saver, 30 fps"), self.extra.eco) {
            self.extra.eco ^= true;
            self.save()
        }
        if self.setting_switch(ui, tr("Reduce motion"), self.extra.reduce) {
            self.extra.reduce ^= true;
            self.save()
        }
        if self.setting_switch(ui, tr("Narrow sidebar"), self.extra.compact) {
            let next = !self.extra.compact;
            self.fold_library(next)
        }
        if self.setting_switch(ui, tr("Custom CSS (hot-reload)"), self.extra.custom_css) {
            self.extra.custom_css ^= true;
            self.save();
        }
        if self.extra.custom_css {
            let css_path = css::default_css_path();
            para(
                ui,
                &tf(
                    "CSS file: {path}",
                    &[("path", &css_path.display().to_string())],
                ),
            );
            ui.horizontal(|ui| {
                if action(ui, tr("Open folder"), Icon::Folder, false) {
                    css::open_folder(&css_path);
                }
                if action(ui, tr("Open file"), Icon::Pencil, false) {
                    css::open_file(&css_path);
                }
            });
        }
        let b = self.setting(ui, tr("Language"));
        let current = self.extra.language.unwrap_or_else(i18n::current);
        let mut selected = current.index();
        let names: Vec<&str> = Language::ALL.iter().map(|l| l.native_name()).collect();
        let picked = ui.in_rect("language", b, |ui| {
            ComboBox::new(&mut selected, &names)
                .width(b.width())
                .max_height(220.)
                .show(ui)
        });
        if picked {
            let next = Language::from_index(selected);
            if next != current {
                self.extra.language = Some(next);
                i18n::set(next);
                self.v.lang_at = ui.ctx.time.max(0.001);
                self.save();
                crate::tray::refresh_language();
                ui.ctx.request_repaint();
            }
        }
        group(ui, tr("Playback"));
        let a = self.setting(ui, tr("Volume"));
        self.volume(ui, a);
        let b = self.setting(ui, tr("Audio output"));
        if pill(ui, "output", b, tr("Choose device"), Some(Icon::Devices), false) {
            self.v.pane = Pane::AudioOutput;
            self.jobs.outputs()
        }
        let b = self.setting(ui, tr("Streaming quality"));
        let mut quality = self.extra.audio_quality.index();
        let labels: Vec<&str> = AudioQuality::ALL.iter().map(|q| tr(q.label())).collect();
        let picked = ui.in_rect("streaming-quality", b, |ui| {
            ComboBox::new(&mut quality, &labels)
                .width(b.width())
                .max_height(220.)
                .show(ui)
        });
        if picked {
            self.extra.audio_quality = AudioQuality::from_index(quality);
            stream::set_audio_quality(self.extra.audio_quality);
            self.save();
        }
        let format = &self.audio.format_label;
        let badge = playback::stream_badge(format).filter(|_| self.audio.now_playing.is_some());
        let display_format = playback::localized_format(format);
        let a = row(ui, 28.);
        if let Some(badge) = badge {
            let line = tf("Currently playing: {format}", &[("format", &display_format)]);
            let text_w = ui.ctx.measure(&line, 13., Weight::Regular).x;
            text(
                ui,
                rect(a.left(), a.top(), (text_w + 2.).min(a.width()), a.height()),
                &line,
                13.,
                Weight::Regular,
                muted_color(),
            );
            let badge_w = ui.ctx.measure(badge, 11.5, Weight::Semibold).x + 22.;
            let bx = (a.left() + text_w + 10.).min((a.right() - badge_w).max(a.left()));
            let b = rect(bx, a.center().y - 11., badge_w, 22.);
            ui.painter().fill(b, Corner::Capsule, Color::white(0.12));
            center(ui, b, badge, 11.5, Weight::Semibold, text_color());
        } else {
            para(
                ui,
                tr("High is AAC at 128 kbps, the best YouTube offers without an account. Data saver is 48 kbps."),
            );
        }
        self.equalizer(ui);
        let mut mode = match self.audio.repeat {
            RepeatMode::Off => 0,
            RepeatMode::Context => 1,
            RepeatMode::Track => 2,
        };
        let b = self.setting(ui, tr("Repeat"));
        let repeat_labels = [tr("Off"), tr("All"), tr("One")];
        if ui
            .in_rect("rep", b, |ui| {
                ui.add(Segmented::new(&mut mode, &repeat_labels).width(b.width()))
            })
            .changed()
        {
            self.player.set_repeat([RepeatMode::Off, RepeatMode::Context, RepeatMode::Track][mode])
        }
        if self.setting_switch(ui, tr("Shuffle"), self.audio.shuffle) {
            self.toggle_shuffle_active()
        }
        if self.setting_switch(ui, tr("Auto-advance"), self.audio.auto_advance) {
            self.player.set_auto_advance(!self.audio.auto_advance)
        }
        const OVERLAPS: [u8; 5] = [0, 3, 6, 9, 12];
        let mut n = OVERLAPS.iter().position(|s| *s >= self.extra.crossfade).unwrap_or(0);
        let b = self.setting(ui, tr("Crossfade"));
        let labels = [tr("Off"), "3 s", "6 s", "9 s", "12 s"];
        if ui.in_rect("crossfade", b, |ui| ui.add(Segmented::new(&mut n, &labels).width(b.width()))).changed() {
            self.extra.crossfade = OVERLAPS[n];
            self.set_overlap();
            self.save()
        }
        if self.setting_switch(ui, "AutoMix", self.extra.automix) {
            self.extra.automix ^= true;
            self.set_overlap();
            self.save()
        }
        if self.extra.automix {
            const BARS: [u8; 4] = [4, 8, 16, 32];
            let mut n = BARS.iter().position(|b| *b == self.extra.bars()).unwrap_or(2);
            let b = self.setting(ui, tr("Length of a mix"));
            let labels = [tr("4 bars"), tr("8 bars"), tr("16 bars"), tr("32 bars")];
            if ui.in_rect("automix-bars", b, |ui| ui.add(Segmented::new(&mut n, &labels).width(b.width()))).changed() {
                self.extra.automix_bars = BARS[n];
                self.set_overlap();
                self.save()
            }
        }
        para(ui, if self.extra.automix {
            tr("Mixes are that long at most, shorter where the beat is hard to hear. After AutoMix by David Finnegan (AGPL-3.0).")
        } else {
            tr("AutoMix finds the beat and the phrases of each song and goes over into the next one like a DJ, in place of the crossfade.")
        });
        if self.setting_switch(ui, tr("Media keys"), !self.extra.no_keys) {
            self.extra.no_keys ^= true;
            self.save()
        }
        if !self.extra.no_keys {
            para(
                ui,
                if self.media.is_some() && !self.v.media_error {
                    tr("Media session ready")
                } else {
                    tr("Media session unavailable. Toggle to retry.")
                },
            )
        }
        #[cfg(windows)]
        {
            group(ui, tr("Startup and window behavior"));
            self.startup_setting(ui);
        }
        #[cfg(not(windows))]
        group(ui, tr("Window"));
        let minimize = self.extra.close_behavior == CloseBehavior::MinimizeToTray;
        if self.setting_switch(ui, tr("Close button should minimize the Wavly window"), minimize) {
            self.extra.close_behavior = if minimize { CloseBehavior::Quit } else { CloseBehavior::MinimizeToTray };
            self.save();
        }
        para(
            ui,
            match (tray::enabled(), minimize) {
                (false, _) => tr("This desktop has no tray, so closing the window quits Wavly."),
                (true, true) => tr("Wavly keeps playing and waits in the tray."),
                (true, false) => tr("Closing the window quits Wavly."),
            },
        );
        group(ui, tr("Lyrics"));
        let b = self.setting(ui, tr("Text size"));
        let lyric_sizes = [tr("Small"), tr("Normal"), tr("Large")];
        if ui
            .in_rect("text-size", b, |ui| {
                ui.add(
                    Segmented::new(&mut self.extra.lyric_size, &lyric_sizes)
                        .width(b.width()),
                )
            })
            .changed()
        {
            self.save()
        }
        self.lyric_settings(ui);
        if self.setting_switch(ui, tr("Progressive highlight"), !self.extra.no_sweep) {
            self.extra.no_sweep ^= true;
            self.save()
        }
        let b = self.setting(ui, tr("Timing adjustment"));
        if icon(
            ui,
            "earlier",
            sub(b, 0., 0., 34., 34.),
            Icon::Minus,
            tr("Delay by 100 ms"),
            false,
        ) {
            self.extra.offset = (self.extra.offset - 100).max(-5000);
            self.save()
        }
        if icon(
            ui,
            "later",
            sub(b, b.width() - 34., 0., 34., 34.),
            Icon::Plus,
            tr("Advance by 100 ms"),
            false,
        ) {
            self.extra.offset = (self.extra.offset + 100).min(5000);
            self.save()
        }
        if pill(
            ui,
            "offset-reset",
            b.shrink2(vec2(42., 0.)),
            &format!("{:+} ms", self.extra.offset),
            None,
            false,
        ) {
            self.extra.offset = 0;
            self.save()
        }
        group(ui, tr("Moving pictures"));
        if self.setting_switch(ui, tr("Moving covers"), !self.extra.still_covers) {
            self.extra.still_covers ^= true;
            self.save()
        }
        if self.setting_switch(ui, tr("Music videos in the full screen player"), !self.extra.no_video) {
            self.extra.no_video ^= true;
            self.save()
        }
        para(ui, tr("Covers move where Apple Music has a clip of the album. Both rest while the energy saver is on."));
        group(ui, "Listen Together");
        if self.doing(ui, "party", Icon::Radio, 0x7c3aed, "Listen Together", &self.party_line()) {
            self.go(Route::Party(String::new()))
        }
        group(ui, tr("Discord Rich Presence"));
        if self.setting_switch(ui, tr("Share listening activity"), self.extra.discord) {
            self.extra.discord ^= true;
            if self.extra.discord {
                self.presence = discord::spawn()
            } else if let Some(p) = self.presence.take() {
                p.clear()
            }
            self.v.last_presence = None;
            self.save();
        }
        para(
            ui,
            if let Some(p) = &self.presence {
                if self.v.last_presence.is_none() {
                    tr("Ready to share when you play music.")
                } else if p.connected() {
                    tr("Discord accepted your listening activity.")
                } else {
                    tr("Waiting for the Discord desktop app.")
                }
            } else if self.extra.discord {
                tr("Waiting for the Discord desktop app.")
            } else {
                tr("Sharing is off.")
            },
        );
        para(
            ui,
            tr("Uses the Wavly Discord application. The GitHub button is visible to other viewers; Discord hides it from your own profile."),
        );
        group(ui, tr("Storage"));
        let a = self.setting(ui, tr("Cache limit after restart"));
        let limits = [128, 256, 512, 1024, 2048];
        let mut i = limits
            .iter()
            .position(|v| *v == self.prefs.audio_cache_limit_mb)
            .unwrap_or(2);
        if ui
            .in_rect("limit", a, |ui| {
                ui.add(Segmented::new(&mut i, &["128", "256", "512", "1G", "2G"]).width(a.width()))
            })
            .changed()
        {
            self.prefs.audio_cache_limit_mb = limits[i];
            self.save()
        }
        ui.horizontal(|ui| {
            let size = (self.v.cache_bytes.unwrap_or(0) / 1048576).to_string();
            if action(
                ui,
                &tf("Clear cache, {size} MB", &[("size", &size)]),
                Icon::Trash,
                false,
            ) {
                self.popup(ui.ctx, Menu::Clear)
            }
        });
        group(ui, tr("Keyboard"));
        let columns = if ui.available_width() < 560. { 1 } else { 2 };
        let half = ui.available_width() / columns as f32;
        for pair in SHORTCUTS.chunks(columns) {
            let a = row(ui, 26.);
            for (n, (key, what)) in pair.iter().enumerate() {
                let x = n as f32 * half;
                text(ui, sub(a, x, 0., 98., 26.), key, 13., Weight::Medium, text_color());
                text(ui, sub(a, x + 102., 0., half - 110., 26.), tr(what), 13., Weight::Regular, muted_color());
            }
        }
        group(ui, tr("About Wavly"));
        let about = tf(
            "Wavly {version} is not affiliated with Google or YouTube.",
            &[("version", updater::CURRENT_VERSION)],
        );
        para(ui, &about);
        para(ui, tr("Built on Rustify by Davidonchik, MIT license."));
        let u = row(ui, 42.);
        text(ui, sub(u, 0., 0., u.width() - 200., 42.), &debug_info::build(), 13., Weight::Medium, muted_color());
        if pill(ui, "copy-debug-info", sub(u, u.width() - 176., 2., 176., 38.), tr("Copy debug info"), Some(Icon::Copy), false) {
            self.v.copy_debug_info = true
        }
        para(ui, tr("For bug reports: this build, your system and how playback does. No account, file or song names."));
        let u = row(ui, 42.);
        let checking = self.updater.checking();
        let spinning = checking && !self.extra.reduce;
        if spinning {
            sized_spinner(ui, u.min + vec2(10., 21.), 0.9, 8.);
        }
        let x = if spinning { 26. } else { 0. };
        text(
            ui,
            sub(u, x, 0., u.width() - 180. - x, 42.),
            &self.updater.summary(),
            13.,
            Weight::Medium,
            muted_color(),
        );
        if pill(
            ui,
            "check-update",
            sub(u, u.width() - 176., 2., 176., 38.),
            tr("Check for updates"),
            Some(Icon::Download),
            false,
        ) && !checking
        {
            self.updater.check_now();
        }
        #[cfg(windows)]
        crate::setup::portable_action(ui, &mut self.setup_child);
        #[cfg(windows)]
        if let Some(older) = crate::setup::older::find() {
            if action(ui, tr("Remove the older Wavly?"), Icon::Trash, false) {
                self.popup(ui.ctx, Menu::Older(older.version))
            }
        }
        ui.hyperlink(
            tr("View license"),
            "https://www.gnu.org/licenses/gpl-3.0.html",
        );
    }
    /// The interface size: a line of stops, and above three of them how much fits a page then.
    fn zoom_level(&mut self, ui: &mut Ui) {
        let now = self.extra.zoom.clamp(-ZOOM_STEPS, ZOOM_STEPS);
        let w = ui.available_width();
        let hint = ui.layout_text(tr("Ctrl + and Ctrl − change it anywhere, Ctrl 0 goes back to 100%."), &TextStyle::new(13.).wrap(w - 122.));
        let a = row(ui, hint.size.y + 224.);
        ui.painter().fill(a, 13., Color::white(0.044));
        text(ui, sub(a, 15., 12., w - 122., 22.), tr("Zoom level"), 13.5, Weight::Medium, text_color());
        ui.painter().text(vec2(a.left() + 15., a.top() + 36.), &hint, muted_color());
        let mut to = None;
        if ui.add_enabled(now != 0, |ui| pill(ui, "zoom-reset", sub(a, w - 92., 12., 78., 34.), tr("Reset"), None, false)) {
            to = Some(0)
        }
        ui.ctx.access_label(ui.make_id("zoom-reset"), tr("Reset zoom level"));
        // Next to a side panel in the smallest window the pictures shrink, so the outer ones stay inside.
        let k = if w < 380. { 0.75 } else { 1. };
        let step = ((w - 30.) / 7.).min((w - 30. - 84. * k) / 6.);
        let x = |n: i8| a.center().x + n as f32 * step;
        let color = |h: f32, t: f32| muted_color().lerp(text_color(), h).lerp(accent_color(), t);
        let top = a.top() + hint.size.y + 56.;
        for (n, raw_name, (cols, lines, tall), covers) in [(-3, "Dense", (3, 3, 4.), 6), (0, "Default", (2, 2, 7.), 4), (3, "Spacious", (2, 2, 13.), 3)] {
            let name = tr(raw_name);
            let b = rect(x(n) - 42. * k, top + 66. * (1. - k), 84. * k, 66. * k).snap(ui.ctx.pixels_per_point);
            let zoom_name = tf("{name} zoom", &[("name", name)]);
            let (r, h, t) = choice(ui, raw_name, sub(b, 0., 0., b.width(), b.height() + 26.), &zoom_name, n == now);
            let c = color(h, t);
            let mut p = ui.painter();
            p.fill(b, 9., Color::black(0.2));
            p.stroke(b, 9., 1., c.fade(0.45 + 0.55 * t));
            let c = c.fade(0.5 + 0.5 * t);
            let mut tile = |x: f32, y: f32, w: f32, h: f32| p.fill(sub(b, x * k, y * k, w * k, h * k), 2. * k, c);
            let wide = 72. / cols as f32;
            for i in 0..cols * lines {
                tile(7. + (i % cols) as f32 * wide, 7. + (i / cols) as f32 * (tall + 2.), wide - 2., tall)
            }
            let (z, y) = (72. / covers as f32, 7. + lines as f32 * (tall + 2.));
            for i in 0..covers * ((61. - y) / z).round() as i32 {
                tile(7. + (i % covers) as f32 * z, y + (i / covers) as f32 * z, z - 2., z - 2.)
            }
            center(ui, rect(x(n) - 42., b.bottom() + 4., 84., 22.), name, 13., Weight::Medium, text_color().lerp(accent_color(), t));
            if r.clicked() {
                to = Some(n)
            }
        }
        for n in -ZOOM_STEPS..=ZOOM_STEPS {
            let name = format!("{:.0}%", zoom(n) * 100.);
            let b = rect(x(n) - step * 0.5, top + 104., step, 50.);
            let (r, h, t) = choice(ui, ("zoom", n), b, &name, n == now);
            // Only its place goes to whole pixels: rounding the size too would make it oval.
            let dot = Rect::from_min_size(rect(x(n) - 8., b.top() + 7., 16., 16.).snap(ui.ctx.pixels_per_point).min, vec2(16., 16.));
            let mut p = ui.painter();
            if n < ZOOM_STEPS {
                p.fill(rect(dot.right() + 4., dot.center().y - 1., step - 24., 2.), 1., Color::white(0.14))
            }
            p.stroke(dot, Corner::Capsule, 1.5, color(h, t));
            p.fill(dot.shrink(8. - 4. * t), Corner::Capsule, accent_color().fade(t));
            ui.focus_ring(r.id, dot, Corner::Capsule);
            center(ui, sub(b, 0., 28., step, 20.), &name, 12.5, Weight::Medium, color(h, t));
            // One Tab stop for all of them: the chosen one.
            if n == now {
                ui.ctx.focusable(r.id)
            } else if r.focused {
                ui.ctx.set_focus(Some(ui.make_id(("zoom", now))))
            }
            if r.clicked() {
                to = Some(n)
            } else if r.focused {
                let by = ui.ctx.input.take_key(Key::Right) as i8 - ui.ctx.input.take_key(Key::Left) as i8;
                to = to.or((by != 0).then_some((n + by).clamp(-ZOOM_STEPS, ZOOM_STEPS)))
            }
        }
        if let Some(n) = to.filter(|n| *n != now) {
            self.rescale(ui.ctx, if n == 0 { 0 } else { n - now })
        }
    }
    #[cfg(windows)]
    fn startup_setting(&mut self, ui: &mut Ui) {
        use crate::autostart::Mode;
        let modes = [Mode::Off, Mode::Normal, Mode::Minimized];
        let labels = [tr("No"), tr("Yes"), tr("Minimized")];
        let b = self.setting_with(ui, tr("Launch Wavly on Windows startup"), 158.);
        // Refresh external changes without querying the registry every frame.
        let current = match self.startup {
            Some((at, mode)) if at.elapsed() < Duration::from_secs(1) => mode,
            _ => {
                let mode = Mode::current().unwrap_or_default();
                self.startup = Some((Instant::now(), mode));
                mode
            }
        };
        let mut selected = current as usize;
        let picked = ui.in_rect("windows-startup", b, |ui| {
            ComboBox::new(&mut selected, &labels)
                .width(b.width())
                .show(ui)
        });
        let next = modes.get(selected).copied().unwrap_or(current);
        if picked && next != current {
            if next.apply().is_err() {
                ui.ctx.toast(
                    Some(Icon::Warning),
                    tr("Couldn’t change Windows startup settings."),
                );
            }
            self.startup = None;
        }
    }
    pub fn setting(&self, ui: &mut Ui, label: &str) -> Rect {
        // Three choices next to each other need the lower limit. The label wraps then.
        let size = (ui.available_width() * 0.47).clamp(190., 266.);
        self.setting_with(ui, label, size)
    }
    /// A line with a control of width `size` at its end. A label without enough room wraps.
    fn setting_with(&self, ui: &mut Ui, label: &str, size: f32) -> Rect {
        let w = ui.available_width();
        let l = ui.layout_text(label, &TextStyle::new(13.5).weight(Weight::Medium).wrap(w - size - 35.));
        let a = row(ui, (l.size.y + 24.).max(48.).round());
        let mut p = ui.painter();
        let theme = css::active();
        let bg = theme.surface_bg.unwrap_or_else(|| Color::white(0.044));
        let fg = theme.text.unwrap_or(text_color());
        p.fill(a, 13., bg.fade(theme.surface_opacity.unwrap_or(1.0)));
        p.text(vec2(a.left() + 15., (a.center().y - l.size.y * 0.5).round()), &l, fg);
        sub(a, w - size - 14., (a.height() * 0.5 - 17.).round(), size, 34.)
    }
    pub fn setting_switch(&self, ui: &mut Ui, label: &str, mut value: bool) -> bool {
        let a = self.setting_with(ui, label, 52.);
        let r = ui.in_rect(label, sub(a, 0., 3., 52., 32.), |ui| ui.add(Toggle::new(&mut value).scale(0.86).tint(accent_color())));
        ui.ctx.access_label(r.id, label);
        r.changed()
    }
}
/// One of several choices. Returns how far it is pointed at, and how far it is chosen.
fn choice(ui: &mut Ui, key: impl std::hash::Hash, a: Rect, label: &str, on: bool) -> (Response, f32, f32) {
    let id = ui.make_id(key);
    let r = ui.interact(id, a, Sense::Click);
    if let Some(n) = ui.access(id, rust_glass::accessibility::Role::RadioButton, a) {
        n.label(label).toggled(on);
    }
    if r.hovered {
        ui.ctx.cursor = rust_glass::context::Cursor::Pointer
    }
    let h = ui.ctx.animate_bool(id.with("hover"), r.hovered, Tuning::SNAP);
    let t = ui.ctx.animate_bool(id.with("on"), on, Tuning::SNAP);
    (r, h, t.clamp(0., 1.))
}

fn group(ui: &mut Ui, s: &str) {
    ui.space(14.);
    section_title(ui, s)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn library_lines_say_each_thing_once_and_hide_generated_names() {
        let line = |kind, subtitle: &str| item_line(&LibraryItem { kind, subtitle: subtitle.into(), ..Default::default() });
        assert_eq!(line(LibraryKind::Artist, "Artist"), "Artist");
        assert_eq!(line(LibraryKind::Playlist, "31abcdefghijklmnopqrstuvw0xy"), "Playlist");
        assert_eq!(line(LibraryKind::Playlist, "Loop Collective"), "Playlist, Loop Collective");
        assert_eq!(line(LibraryKind::Album, "Vera Lund"), "Album, Vera Lund");
        let counted = |kind| item_line(&LibraryItem { kind, count: Some(4), ..Default::default() });
        assert_eq!(counted(LibraryKind::LikedSongs), "4 songs");
    }
    #[test]
    fn filters_by_kind_and_text_and_keeps_pins_on_top() {
        let item = |name: &str, kind, pinned| LibraryItem { name: name.into(), uri: name.into(), kind, pinned, ..Default::default() };
        let all = [item("Ochre", LibraryKind::Album, false), item("Road", LibraryKind::Playlist, false), item("Дорога", LibraryKind::Playlist, true)];
        let names = |kind, q| filter(all.iter(), kind, q, LibrarySort::Recents).into_iter().map(|i| i.name).collect::<Vec<_>>();
        assert_eq!(names(None, ""), ["Дорога", "Ochre", "Road"], "without dates the order stays as it came");
        assert_eq!(names(Some(0), ""), ["Дорога", "Road"]);
        assert_eq!(names(None, " дОРо "), ["Дорога"]);
        assert!(names(Some(2), "").is_empty());
        let vera = LibraryItem { subtitle: "Artist".into(), ..item("Vera", LibraryKind::Artist, false) };
        assert!(filter([vera].iter(), None, "artist", LibrarySort::Name).is_empty(), "every artist is an Artist");
        let twice = [item("Road", LibraryKind::Playlist, false), item("Road", LibraryKind::Playlist, false)];
        assert_eq!(filter(twice.iter(), None, "road", LibrarySort::Name).len(), 1, "an entry is listed once");
    }
    #[test]
    fn sorts_the_library_four_ways() {
        let item = |name: &str, kind, by: &str, added: &str, played: &str| LibraryItem { name: name.into(), kind, subtitle: by.into(), added_at: added.into(), played_at: played.into(), ..Default::default() };
        let all = [
            item("Mix", LibraryKind::Playlist, "You", "2026-01-05T00:00:00Z", ""),
            item("ember", LibraryKind::Album, "Vera Lund", "2026-01-01T00:00:00Z", "2026-02-01T00:00:00Z"),
            item("Night Ferry", LibraryKind::Artist, "Artist", "2026-01-09T00:00:00Z", ""),
            item("Liked Songs", LibraryKind::LikedSongs, "", "", ""),
            item("Coast", LibraryKind::Playlist, "31abcdefghijklmnopqrstuvw0xy", "2026-01-03T00:00:00Z", "2025-12-01T00:00:00Z"),
        ];
        let names = |sort| filter(all.iter(), None, "", sort).into_iter().map(|i| i.name).collect::<Vec<_>>();
        assert_eq!(names(LibrarySort::Recents), ["Liked Songs", "ember", "Night Ferry", "Mix", "Coast"]);
        assert_eq!(names(LibrarySort::Added), ["Liked Songs", "Night Ferry", "Mix", "Coast", "ember"]);
        assert_eq!(names(LibrarySort::Name), ["Coast", "ember", "Liked Songs", "Mix", "Night Ferry"]);
        assert_eq!(names(LibrarySort::Creator), ["Liked Songs", "Mix", "Night Ferry", "ember", "Coast"], "a generated name is no creator");
    }
}
