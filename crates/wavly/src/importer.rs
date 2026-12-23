//! The window that brings playlists over from other services, or from a file another app saved.
use super::*;
use wavly_core::{import::{self, Source, Trouble}, matching::Wanted, services::{Offer, Service}};

const FILES: [&str; 4] = ["csv", "m3u", "m3u8", "txt"];
/// Lists are text. What is larger is something else.
const LARGEST: u64 = 20 * 1024 * 1024;

/// What the window shows. It is there while this is.
#[derive(Default)]
pub struct Sheet {
    link: String,
    /// Link, account or file.
    tab: usize,
    service: Option<Service>,
    focused: bool,
    typing: bool,
    work: Option<Work>,
    trouble: Option<&'static str>,
    leave: bool,
    pub done: Option<Done>,
}
struct Work {
    id: u64,
    task: tokio::task::AbortHandle,
    /// Songs looked for, and all of them once the list was read.
    songs: Option<(usize, usize)>,
}
impl Drop for Work {
    fn drop(&mut self) {
        self.task.abort()
    }
}
#[derive(Default)]
pub struct Done {
    pub uri: String,
    pub name: String,
    pub count: usize,
    pub missing: Vec<Wanted>,
    pub unread: usize,
    /// Songs nobody looked for, because YouTube stopped answering.
    pub rest: Vec<Wanted>,
}
impl Done {
    fn summary(&self) -> String {
        let songs = if self.count == 1 { "{count} song" } else { "{count} songs" };
        format!("{} · {}", self.name, tf(songs, &[("count", &self.count.to_string())]))
    }
}
pub enum News {
    Songs(usize, usize),
    Failed(&'static str),
    Done(Done),
}
enum From {
    Link(Source),
    File(PathBuf),
    Account(Offer),
    /// What an earlier search left.
    Rest(Done),
}

impl From {
    /// The songs, and what the window will say about them.
    async fn read(self, jobs: &Jobs) -> Result<(Done, import::Found), &'static str> {
        let found = match self {
            From::Rest(mut done) => {
                let wanted = std::mem::take(&mut done.rest);
                return Ok((done, import::Found { wanted, ..Default::default() }));
            }
            From::Link(source) => import::read(&jobs.api, &source).await.map_err(|e| match e {
                Trouble::Closed => tr("Couldn’t open this playlist. Check that it is public."),
                Trouble::Empty => tr("No songs could be read from this link."),
                Trouble::Offline => tr("The service didn’t answer. Check your connection and try again."),
            })?,
            From::Account(offer) => accounts::songs(jobs, offer).await?,
            From::File(path) => {
                let read = move || {
                    let size = std::fs::metadata(&path).ok()?.len();
                    let bytes = (size <= LARGEST).then(|| std::fs::read(&path).ok())??;
                    Some(import::read_file(&path.file_name()?.to_string_lossy(), &String::from_utf8_lossy(&bytes)))
                };
                let found = tokio::task::spawn_blocking(read).await.ok().flatten().ok_or(tr("Couldn’t read this file."))?;
                if found.wanted.is_empty() {
                    return Err(tr("No songs could be read from this file."));
                }
                found
            }
        };
        Ok((Done { name: found.name.clone(), unread: found.unread, ..Default::default() }, found))
    }
}
impl Jobs {
    fn import(&self, from: From, id: u64) -> tokio::task::AbortHandle {
        let j = self.clone();
        let run = async move {
            let (mut done, found) = from.read(&j).await?;
            let (mut tracks, tell) = (found.ready, j.clone());
            tell.send(Event::Import(id, News::Songs(tracks.len(), tracks.len() + found.wanted.len())));
            let looked = import::search(&j.api, found.wanted, move |n, of| tell.send(Event::Import(id, News::Songs(n, of)))).await;
            tracks.extend(looked.tracks);
            if tracks.is_empty() && done.uri.is_empty() {
                return Err(if looked.rest.is_empty() { tr("None of these songs is on YouTube Music.") } else { tr("YouTube doesn’t answer searches right now. Try again in a while.") });
            }
            done.count += tracks.len();
            done.missing.extend(looked.missing);
            done.rest = looked.rest;
            let (library, name, uri) = (j.api.library.clone(), done.name.clone(), done.uri.clone());
            let save = move || if uri.is_empty() { library.create_with(&name, found.cover, &tracks) } else { library.add_all(&uri, &tracks).map(|_| uri) };
            let saved = tokio::task::spawn_blocking(save).await.ok().and_then(Result::ok);
            done.uri = saved.ok_or(tr("Couldn’t save changes. Check the free space on your drive."))?;
            Ok(done)
        };
        let tell = self.clone();
        let task = tokio::spawn(async move {
            let news = run.await.map_or_else(News::Failed, News::Done);
            tell.send(Event::Import(id, news))
        });
        task.abort_handle()
    }
}

impl Desk {
    pub fn open_import(&mut self) {
        self.v.menu = None;
        self.v.search_history_open = false;
        self.v.import = Some(Sheet::default())
    }
    /// The playlists of an account, to choose from.
    pub fn open_import_from(&mut self, s: Service) {
        self.open_import();
        self.look_for_offers(s, false);
        if let Some(sheet) = &mut self.v.import { (sheet.tab, sheet.service) = (1, Some(s)) }
    }
    /// A list that was dropped on the window. Returns whether it is one.
    pub fn import_dropped(&mut self, path: &std::path::Path) -> bool {
        let known = path.extension().and_then(|e| e.to_str()).is_some_and(|e| FILES.iter().any(|f| f.eq_ignore_ascii_case(e)));
        if known && self.v.import.as_ref().is_none_or(|s| s.work.is_none()) {
            self.v.import = Some(Sheet { tab: 2, ..Default::default() });
            self.begin_import(From::File(path.into()))
        }
        known
    }
    fn begin_import(&mut self, from: From) {
        self.v.import_id += 1;
        let id = self.v.import_id;
        let Some(sheet) = self.v.import.as_mut() else { return };
        sheet.trouble = None;
        sheet.work = Some(Work { id, task: self.jobs.import(from, id), songs: None })
    }
    pub fn import_news(&mut self, ctx: &mut Context, id: u64, news: News) {
        // The library has a new list, whether the window is still there or not.
        if matches!(news, News::Done(_)) {
            self.reload(Route::library())
        }
        let Some(sheet) = self.v.import.as_mut().filter(|s| s.work.as_ref().is_some_and(|w| w.id == id)) else { return };
        match news {
            News::Songs(n, of) => {
                if let Some(w) = &mut sheet.work { w.songs = Some((n, of)) }
            }
            News::Failed(why) => {
                sheet.work = None;
                sheet.trouble = Some(why)
            }
            News::Done(done) => {
                sheet.work = None;
                if done.missing.is_empty() && done.rest.is_empty() && done.unread == 0 {
                    self.v.import = None;
                    ctx.toast(Some(Icon::Check), done.summary());
                    self.go(Route::item(&done.uri))
                } else {
                    sheet.done = Some(done)
                }
            }
        }
        ctx.request_repaint()
    }

    pub fn import_sheet(&mut self, ctx: &mut Context) {
        let Some(mut sheet) = self.v.import.take() else { return };
        let listed = sheet.done.as_ref().map_or(0, |d| d.missing.len().min(6));
        let notes: Vec<String> = sheet.done.iter().flat_map(|d| [
            (d.missing.len() + d.unread, tr("{count} could not be found or read")),
            (d.rest.len(), tr("YouTube stopped answering. {count} are left, look for them in a while.")),
        ]).filter(|n| n.0 > 0).map(|(n, s)| s.replace("{count}", &n.to_string())).collect();
        let tall = if sheet.done.is_some() { 161. + 21. * notes.len() as f32 + 30. * listed as f32 } else if sheet.tab == 1 && sheet.work.is_none() { 460. } else { 214. };
        let busy = sheet.work.is_some();
        let (mut start, mut open) = (None, None);
        let enter = ctx.input.key(Key::Enter);
        let mut more = false;
        let ((), close) = over(ctx, "import", vec2(480., tall), tr("Import playlist"), busy, |ui| {
            if let Some(done) = &sheet.done {
                let a = row(ui, 23. + 21. * notes.len() as f32);
                ui.painter().icon(vec2(a.left() + 10., a.top() + 11.), 17., Icon::Check, accent_color());
                text(ui, sub(a, 28., 0., a.width() - 28., 22.), &done.summary(), 13., Weight::Semibold, text_color());
                for (n, note) in notes.iter().enumerate() {
                    text(ui, sub(a, 28., 21. * (n + 1) as f32, a.width() - 28., 20.), note, 12., Weight::Regular, muted_color())
                }
                ui.space(6.);
                let h = 30. * listed as f32;
                ScrollArea::new().id("missing").height(h).show_rows(ui, 30., done.missing.len(), |ui, range| {
                    for w in &done.missing[range] {
                        let a = row(ui, 30.);
                        ui.painter().fill(sub(a, 0., 0., a.width(), 1.), 0., Color::white(0.06));
                        let line = if w.artist.is_empty() { w.title.clone() } else { format!("{} · {}", w.title, w.artist) };
                        text(ui, a, &line, 12., Weight::Regular, muted_color())
                    }
                });
                ui.space(14.);
                let a = row(ui, 36.);
                let label = tr("Open playlist");
                let w = ui.ctx.measure(label, 13., Weight::Semibold).x + 50.;
                if slab(ui, "open", vec2(a.right() - w, a.top()), Icon::ListMusic, label, true).0 {
                    open = Some(done.uri.clone())
                }
                if !done.rest.is_empty() {
                    let label = tr("Look for the rest");
                    let w = w + 10. + ui.ctx.measure(label, 13., Weight::Semibold).x + 50.;
                    more = slab(ui, "rest", vec2(a.right() - w, a.top()), Icon::Search, label, false).0
                }
                return;
            }
            let mut tab = sheet.tab;
            let a = row(ui, 34.);
            ui.add_enabled(!busy, |ui| ui.in_rect("from", a, |ui| ui.add(Segmented::new(&mut tab, &[tr("Link"), tr("Accounts"), tr("File")]).width(a.width()))));
            if tab != sheet.tab {
                (sheet.tab, sheet.trouble, sheet.focused) = (tab, None, false)
            }
            ui.space(14.);
            if let Some(work) = &sheet.work {
                let a = row(ui, 40.);
                sized_spinner(ui, vec2(a.left() + 9., a.top() + 12.), 0.9, 8.);
                let line = match work.songs {
                    None => tr("Reading the playlist…").to_owned(),
                    Some((n, of)) => tf("Looking for the songs: {count} of {total}", &[("count", &n.to_string()), ("total", &of.to_string())]),
                };
                text(ui, sub(a, 28., 0., a.width() - 28., 24.), &line, 13., Weight::Medium, text_color());
                let part = work.songs.map_or(0., |(n, of)| n as f32 / of.max(1) as f32);
                let shown = ui.ctx.animate(Id::new("import-part"), part, Tuning::SMOOTH);
                let line = sub(a, 0., 34., a.width(), 4.);
                ui.painter().fill(line, Corner::Capsule, Color::white(0.1));
                ui.painter().fill(sub(line, 0., 0., (line.width() * shown).max(4.), 4.), Corner::Capsule, accent_color());
            } else if sheet.tab == 1 {
                start = self.offers(ui, &mut sheet).map(From::Account);
                return;
            } else if sheet.tab == 2 {
                let a = row(ui, 40.);
                let label = tr("Choose a file");
                if slab(ui, "file", a.min, Icon::Folder, label, true).0 {
                    if let Some(path) = native::pick_file() { start = Some(From::File(path.into())) }
                }
                let w = ui.ctx.measure(label, 13., Weight::Semibold).x + 64.;
                text(ui, sub(a, w, 0., a.width() - w, 36.), tr("or drop it on the window"), 12.5, Weight::Regular, muted_color())
            } else {
                let source = Source::of(&sheet.link);
                let a = row(ui, 40.);
                let label = tr("Import");
                let w = ui.ctx.measure(label, 13., Weight::Semibold).x + 50.;
                let r = ui.in_rect("link", sub(a, 0., 0., a.width() - w - 10., 38.), |ui| ui.add(TextEdit::new(&mut sheet.link).hint(tr("Paste the link of a playlist or album")).width(a.width() - w - 10.)));
                ui.ctx.access_label(r.id, tr("Link"));
                if !std::mem::replace(&mut sheet.focused, true) {
                    ui.ctx.set_focus(Some(r.id))
                }
                if r.changed { sheet.trouble = None }
                // Enter takes the focus away, so what counts is that it was here.
                let enter = std::mem::replace(&mut sheet.typing, r.focused) && enter;
                let go = ui.add_enabled(source.is_some(), |ui| slab(ui, "import", vec2(a.right() - w, a.top() + 1.), Icon::Download, label, true).0);
                match source {
                    Some(source) if go || enter => start = Some(From::Link(source)),
                    None if enter && !sheet.link.trim().is_empty() => {
                        sheet.trouble = Some(tr("This is not the link of a playlist or album."));
                        ui.ctx.set_focus(Some(r.id))
                    }
                    _ => {}
                }
            }
            ui.space(12.);
            let hint = match (sheet.trouble, sheet.tab == 2, Source::of(&sheet.link)) {
                (Some(why), ..) => why.to_owned(),
                _ if busy => tr("Closing this window stops the import.").into(),
                (_, true, _) => tr("CSV of Exportify, TuneMyMusic or Soundiiz, M3U, or a text file with a line “Artist - Title” for each song.").into(),
                (_, _, Some(source)) => tf("A list on {name}. It has to be public.", &[("name", source.name())]),
                _ => tr("Spotify, Apple Music, Deezer, YouTube Music or SoundCloud. The list has to be public.").into(),
            };
            let words = clamp(ui, &hint, 12., Weight::Regular, ui.available_width(), 3);
            let a = row(ui, words.size.y);
            ui.painter().text(a.min, &words, if sheet.trouble.is_some() { accent_color() } else { muted_color() })
        });
        self.v.editing = true;
        if busy {
            ctx.request_repaint_after(Duration::from_millis(33))
        }
        if close || sheet.leave {
            // Dropping the sheet stops its work.
            ctx.set_focus(None);
            self.v.editing = false;
            return;
        }
        if let Some(uri) = open {
            self.v.editing = false;
            return self.go(Route::item(&uri));
        }
        if more {
            start = sheet.done.take().map(From::Rest)
        }
        self.v.import = Some(sheet);
        if let Some(from) = start {
            ctx.set_focus(None);
            self.begin_import(from)
        }
    }
    /// The playlists of the connected accounts. Returns the one to bring over.
    fn offers(&mut self, ui: &mut Ui, sheet: &mut Sheet) -> Option<Offer> {
        let connected: Vec<Service> = Service::ALL.into_iter().filter(|s| self.jobs.api.services.member(*s).is_some()).collect();
        let Some(now) = sheet.service.filter(|s| connected.contains(s)).or(connected.first().copied()) else {
            if state(ui, Icon::User, tr("No account is connected"), tr("Connect Spotify, YouTube Music and others in the settings."), Some((tr("Open settings"), Icon::Gear))) {
                self.go(Route::Settings);
                sheet.leave = true
            }
            return None;
        };
        self.look_for_offers(now, false);
        let a = row(ui, 32.);
        let mut x = 0.;
        for s in connected {
            let w = ui.ctx.measure(s.name(), 12., Weight::Semibold).x + 24.;
            if chip(ui, ("service", s), sub(a, x, 0., w, 30.), s.name(), 12., s == now) { sheet.service = Some(s) }
            x += w + 6.
        }
        if frame::ghost(ui, "again", sub(a, a.width() - 30., 0., 30., 30.), Icon::Repeat, 14., tr("Refresh"), false) { self.look_for_offers(now, true) }
        ui.space(10.);
        if let Some(why) = sheet.trouble {
            let l = clamp(ui, why, 12., Weight::Regular, ui.available_width(), 2);
            let a = row(ui, l.size.y + 8.);
            ui.painter().text(a.min, &l, accent_color())
        }
        let h = ui.available_height();
        let mut picked = None;
        match self.v.account.offers.get(&now).cloned() {
            None => {
                let a = row(ui, h);
                spinner(ui, a.center() - vec2(0., 14.), 0.8);
                center(ui, sub(a, 0., h * 0.5 + 14., a.width(), 20.), tr("Reading your playlists…"), 12.5, Weight::Regular, muted_color())
            }
            Some(Err(why)) => { let a = row(ui, h); center(ui, a, why, 12.5, Weight::Regular, muted_color()) }
            Some(Ok(list)) if list.is_empty() => { let a = row(ui, h); center(ui, a, tr("No playlists yet."), 12.5, Weight::Regular, muted_color()) }
            Some(Ok(list)) => ScrollArea::new().id("offers").height(h).show_rows(ui, 52., list.len(), |ui, range| {
                ui.spacing = 0.;
                for o in &list[range] {
                    let b = row(ui, 52.);
                    let (r, h) = hit(ui, ("offer", &o.id), b, &o.title);
                    ui.painter().fill(b, 9., Color::white(0.06 * h));
                    self.cover(ui, sub(b, 7., 6., 40., 40.), &art_from_url(&o.cover), false, if o.id == "liked" || o.service == Service::LastFm { Icon::Heart } else { Icon::Music });
                    text(ui, sub(b, 58., 8., b.width() - 100., 19.), &o.title, 13., Weight::Medium, text_color());
                    let detail = if !o.detail.is_empty() && o.detail.bytes().all(|b| b.is_ascii_digit()) { tf("{count} songs", &[("count", &o.detail)]) } else { o.detail.clone() };
                    text(ui, sub(b, 58., 27., b.width() - 100., 17.), if detail.is_empty() { o.service.name() } else { &detail }, 11.5, Weight::Regular, muted_color());
                    ui.painter().icon(vec2(b.right() - 20., b.center().y), 15., Icon::Download, faint_color().lerp(text_color(), h));
                    if r.clicked() { picked = Some(o.clone()) }
                }
            }),
        }
        picked
    }
}
