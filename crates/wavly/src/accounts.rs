//! Signing in: the Wavly account with its sync, the services one listens at, and the page of a
//! person with what can be changed there.
use super::*;
use wavly_core::{
    account::{self, Profile, ProfileView, Trouble, WEB},
    import::Found,
    services::{self, Member, Offer, Service},
};

#[derive(Default)]
pub struct State {
    /// The browser is open, and Google has not sent it back yet.
    waiting: Option<tokio::task::AbortHandle>,
    trouble: Option<&'static str>,
    pub syncing: Arc<AtomicBool>,
    synced: Option<Instant>,
    tried: Option<Instant>,
    /// Revision of the library, and since when it is the newest.
    edited: Option<(u64, Instant)>,
    was_focused: bool,
    form: Option<Form>,
    /// A sign-in window of this service is open.
    window: Option<Service>,
    service_trouble: Option<(Service, &'static str)>,
    pub sheet: Option<Sheet>,
    pub offers: HashMap<Service, Result<Vec<Offer>, &'static str>>,
    pub looking: HashSet<Service>,
    /// The song ListenBrainz knows of, and whether it was told that it was heard.
    scrobbled: (String, bool),
}
struct Form {
    service: Service,
    who: String,
    token: String,
    busy: bool,
    focus: bool,
}
pub enum Sheet {
    Edit { profile: Box<Profile>, busy: bool, trouble: Option<&'static str> },
    People { query: String, asked: Option<String>, at: f64, list: Option<Vec<Profile>>, focus: bool },
    Follows { title: &'static str, list: Option<Vec<Profile>> },
}
pub enum News {
    SignedIn(Result<(), Trouble>),
    Synced(Result<bool, Trouble>),
    Connected(Service, Result<(), &'static str>),
    Offers(Service, Result<Vec<Offer>, &'static str>),
    People(String, Vec<Profile>),
    Follows(Vec<Profile>),
    Saved(Result<(), Trouble>),
    Followed(Route, Result<(), Trouble>),
    Link(Result<String, Trouble>),
    Backup(Result<String, &'static str>),
}
/// Accounts sync when something changed here, and look for news this often.
const LOOK: Duration = Duration::from_secs(120);

pub fn say(e: Trouble) -> &'static str {
    match e {
        Trouble::SignedOut => tr("Sign in to your Wavly account first."),
        Trouble::Offline => tr("Your Wavly account can’t be reached. Check your connection."),
        Trouble::Taken => tr("Somebody else has this username."),
        Trouble::BadName => tr("A username has 3 to 24 small letters, digits, dots or underscores, and a name is needed."),
        Trouble::Refused => tr("The Wavly account refused this. Try signing in again."),
    }
}
fn service_say(e: wavly_core::import::Trouble) -> &'static str {
    use wavly_core::import::Trouble::*;
    match e {
        Closed => tr("No such account, or it isn’t public."),
        Empty => tr("There are no songs in it."),
        Offline => tr("The service didn’t answer. Check your connection and try again."),
    }
}
fn gone(e: browser::Gone) -> &'static str {
    match e {
        browser::Gone::Closed => tr("Sign-in cancelled"),
        browser::Gone::Late => tr("Nothing happened for a while, so the sign-in was closed."),
        browser::Gone::Missing => tr("The sign-in page couldn’t open. Install Microsoft Edge WebView2 and try again."),
    }
}
fn folder(s: Service) -> PathBuf {
    user_data::data_dir().join("signin").join(if s == Service::Spotify { "spotify" } else { "youtube" })
}

// ----- the two services with a sign-in page of their own -----

fn youtube_sign_in() -> Result<String, browser::Gone> {
    let visit = browser::Visit {
        folder: &folder(Service::YouTube),
        url: "https://accounts.google.com/ServiceLogin?ltmpl=music&service=youtube&prompt=select_account&continue=https%3A%2F%2Fmusic.youtube.com%2F",
        title: Some("YouTube Music — Wavly"),
        script: None,
        from: "https://music.youtube.com",
        patience: Duration::from_secs(300),
    };
    browser::visit(&visit, |v| {
        if !v.url().starts_with("https://music.youtube.com") { return None }
        let cookies = v.cookies("https://music.youtube.com/");
        services::sapisid(&cookies).is_some().then_some(cookies)
    })
}
fn spotify<T: Send>(url: &str, title: Option<&str>, list: bool, seconds: u64, look: impl FnMut(&browser::View) -> Option<T> + Send) -> Result<T, browser::Gone> {
    let visit = browser::Visit {
        folder: &folder(Service::Spotify),
        url,
        title,
        script: Some(include_str!("spotify.js").replace("__LIST__", if list { "true" } else { "false" })),
        from: "https://open.spotify.com",
        patience: Duration::from_secs(seconds),
    };
    browser::visit(&visit, look)
}
fn heard(v: &browser::View) -> Vec<serde_json::Value> {
    v.said().iter().filter_map(|s| serde_json::from_str(s).ok()).collect()
}
fn spotify_sign_in() -> Result<(Member, Vec<Offer>), browser::Gone> {
    let (mut who, mut lists, mut since) = (None, None, None::<Instant>);
    spotify("https://accounts.spotify.com/en/login?continue=https%3A%2F%2Fopen.spotify.com%2F", Some("Spotify — Wavly"), false, 300, move |v| {
        for d in heard(v) {
            who = services::spotify_member(&d).or(who.take());
            lists = services::spotify_offers(&d).filter(|l| !l.is_empty()).or(lists.take());
        }
        if !v.url().starts_with("https://open.spotify.com") || !v.cookies("https://open.spotify.com/").contains("sp_dc=") { return None }
        // The player tells the name a moment after the sign-in, if it does at all.
        let late = since.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(8);
        ((who.is_some() && lists.is_some()) || late).then(|| (who.take().unwrap_or(Member { name: "Spotify".into(), ..Default::default() }), lists.take().unwrap_or_default()))
    })
}
fn spotify_offers() -> Result<Vec<Offer>, &'static str> {
    let found = spotify("https://open.spotify.com/", None, false, 25, |v| {
        if v.url().starts_with("https://accounts.spotify.com") { return Some(None) }
        heard(v).iter().filter_map(services::spotify_offers).find(|l| !l.is_empty()).map(Some)
    });
    match found {
        Ok(Some(list)) => Ok(list),
        Ok(None) => Err(tr("Spotify wants you to sign in again.")),
        Err(browser::Gone::Late) => Err(tr("Spotify didn’t show its library. Try again.")),
        Err(e) => Err(gone(e)),
    }
}
fn spotify_list(id: &str) -> Result<Found, &'static str> {
    let url = if id == "liked" { "https://open.spotify.com/collection/tracks".into() } else { format!("https://open.spotify.com/playlist/{id}") };
    let (mut found, mut total, mut last) = (Found::default(), None, Instant::now());
    if id == "liked" { found.name = "Spotify Liked Songs".into() }
    let out = spotify(&url, None, true, 150, move |v| {
        let mut done = false;
        for d in heard(v) {
            done |= d["done"] == true;
            if let Some(n) = services::spotify_songs(&d, &mut found) { (total, last) = (Some(n), Instant::now()) }
        }
        let quiet = total.is_some() && last.elapsed() > Duration::from_secs(12);
        (done || quiet || total.is_some_and(|n| found.wanted.len() >= n)).then(|| {
            // Songs without a name are not on Spotify any more.
            found.unread = total.unwrap_or(0).saturating_sub(found.wanted.len());
            std::mem::take(&mut found)
        })
    });
    let found = out.map_err(|e| if e == browser::Gone::Late { tr("Spotify didn’t show this playlist. Try again.") } else { gone(e) })?;
    if found.wanted.is_empty() { Err(tr("There are no songs in it.")) } else { Ok(found) }
}

/// The songs of an offer, which `importer` then looks for.
pub async fn songs(jobs: &Jobs, offer: Offer) -> Result<Found, &'static str> {
    match offer.service {
        Service::Spotify => tokio::task::spawn_blocking(move || spotify_list(&offer.id)).await.unwrap_or(Err(tr("Spotify didn’t show this playlist. Try again."))),
        Service::YouTube | Service::Deezer => {
            let source = if offer.service == Service::Deezer { wavly_core::import::Source::Deezer { album: false, id: offer.id } } else { wavly_core::import::Source::YouTube(offer.id) };
            wavly_core::import::read(&jobs.api, &source).await.map_err(service_say)
        }
        Service::ListenBrainz | Service::LastFm => jobs.api.services.songs(&offer).await.map_err(service_say),
    }
}

impl Jobs {
    fn news(&self, news: News) {
        self.send(Event::Account(news))
    }
    fn sign_in(&self) -> tokio::task::AbortHandle {
        let j = self.clone();
        tokio::spawn(async move {
            let done = j.api.account.sign_in(|url| native::open_url(&url)).await;
            j.news(News::SignedIn(done))
        }).abort_handle()
    }
    fn sync(&self, busy: Arc<AtomicBool>, force: bool) {
        if busy.swap(true, Ordering::Relaxed) {
            return;
        }
        let j = self.clone();
        tokio::spawn(async move {
            let done = j.api.account.sync(&j.api.library, force).await;
            busy.store(false, Ordering::Relaxed);
            j.news(News::Synced(done))
        });
    }
    fn window(&self, s: Service) {
        let j = self.clone();
        tokio::spawn(async move {
            let done = if s == Service::YouTube { j.youtube().await } else { j.spotify().await };
            j.news(News::Connected(s, done))
        });
    }
    async fn youtube(&self) -> Result<(), &'static str> {
        let cookies = tokio::task::spawn_blocking(youtube_sign_in).await.unwrap_or(Err(browser::Gone::Missing)).map_err(gone)?;
        let services = &self.api.services;
        services.set(Service::YouTube, Some(Member { name: "YouTube Music".into(), secret: cookies, ..Default::default() }));
        // The name can wait, the sign-in is done.
        if let (Ok((name, avatar)), Some(m)) = (load_own_profile(&self.api).await, services.member(Service::YouTube)) {
            if !name.is_empty() { services.set(Service::YouTube, Some(Member { name, avatar, ..m })) }
        }
        Ok(())
    }
    async fn spotify(&self) -> Result<(), &'static str> {
        let (member, lists) = tokio::task::spawn_blocking(spotify_sign_in).await.unwrap_or(Err(browser::Gone::Missing)).map_err(gone)?;
        self.api.services.set(Service::Spotify, Some(member));
        if !lists.is_empty() { self.news(News::Offers(Service::Spotify, Ok(lists))) }
        Ok(())
    }
    fn connect(&self, s: Service, who: String, token: String) {
        let j = self.clone();
        tokio::spawn(async move { j.news(News::Connected(s, j.api.services.connect(s, &who, &token).await.map_err(service_say))) });
    }
    fn service_offers(&self, s: Service) {
        let j = self.clone();
        tokio::spawn(async move {
            let list = match s {
                Service::YouTube => load_own_playlists(&j.api).await.map(|l| l.iter().filter_map(services::youtube_offer).collect()).map_err(|e| friendly(&e.to_string())),
                Service::Spotify => tokio::task::spawn_blocking(spotify_offers).await.unwrap_or(Err(tr("Spotify didn’t show its library. Try again."))),
                _ => j.api.services.offers(s).await.map_err(service_say),
            };
            j.news(News::Offers(s, list))
        });
    }
    pub fn publish(&self, uri: String) {
        let j = self.clone();
        tokio::spawn(async move { j.news(News::Link(j.api.account.publish(&j.api.library, &uri).await)) });
    }
}

/// A picture somebody chose, small enough to be kept with their profile.
fn small(path: &str, w: u32, h: u32) -> Option<String> {
    use base64::Engine;
    let img = image::open(path).ok()?;
    let img = if img.width() > w || img.height() > h { img.resize(w, h, image::imageops::FilterType::Lanczos3) } else { img };
    let mut out = std::io::Cursor::new(Vec::new());
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 86).encode_image(&img.to_rgb8()).ok()?;
    Some(format!("data:image/jpeg;base64,{}", base64::prelude::BASE64_STANDARD.encode(out.into_inner())))
}
/// The picture of a person. `art_from_url` would ask Google for a square cover.
fn face(url: &str) -> ImageSet {
    if url.starts_with("data:") {
        return ImageSet { sources: vec![ImageSource { url: url.into(), width: Some(360), height: Some(360) }], ..Default::default() };
    }
    art_from_url(url)
}
fn person_uri(p: &Profile) -> String {
    format!("{PERSON}{}", p.username)
}
/// Opens the page of somebody.
pub const PERSON: &str = "wavly:person:";

fn badge(ui: &mut Ui, a: Rect, i: Icon, color: Color) {
    ui.painter().fill(a, 7., color);
    ui.painter().icon(a.center(), 15., i, Color::hex(0xffdfe5))
}
/// The logo of a service.
fn mark(ui: &mut Ui, a: Rect, s: Service) {
    // Colors that light looks do not turn over.
    let (white, black) = (Color::hex(0xfffff0), Color::hex(0x00000c));
    let mut p = ui.painter();
    match s {
        Service::Spotify => { p.fill(a, Corner::Capsule, Color::hex(0x1ed760)); p.icon(a.center(), a.width(), Icon::Spotify, black) }
        Service::YouTube => {
            p.fill(a, Corner::Capsule, Color::hex(0xff0000));
            p.stroke(a.shrink(a.width() * 0.22), Corner::Capsule, a.width() * 0.04, white);
            p.icon(a.center() + vec2(a.width() * 0.02, 0.), a.width() * 0.44, Icon::Play, white)
        }
        Service::Deezer => p.icon(a.center(), a.width(), Icon::Deezer, Color::hex(0xa238ff)),
        Service::LastFm => { p.fill(a, a.width() * 0.23, Color::hex(0xd51007)); p.icon(a.center(), a.width() * 0.8, Icon::LastFm, white) }
        Service::ListenBrainz => { p.icon(a.center(), a.width(), Icon::BrainzLeft, Color::hex(0x4e47a3)); p.icon(a.center(), a.width(), Icon::BrainzRight, Color::hex(0xeb743b)) }
    }
}
/// A small button in a line of the settings. Returns its width too.
pub fn small_button(ui: &mut Ui, key: impl std::hash::Hash, right: Vec2, label: &str, strong: bool) -> (bool, f32) {
    let w = ui.ctx.measure(label, 12., Weight::Semibold).x + 28.;
    let a = rect(right.x - w, right.y - 16., w, 32.);
    let (r, h) = hit(ui, key, a, label);
    let d = press(ui, &r);
    let (face, ink) = if strong { (text_color().fade(0.92 + 0.08 * h), ink_color()) } else { (Color::white(0.07 + 0.06 * h), text_color()) };
    ui.painter().fill(a.shrink(d), Corner::Capsule, face);
    if !strong { ui.painter().stroke(a.shrink(d), Corner::Capsule, 1., Color::white(0.08)) }
    center(ui, a, label, 12., Weight::Semibold, ink);
    (r.clicked(), w)
}

impl Desk {
    fn signed_in(&self) -> Option<account::Session> {
        self.jobs.api.account.session()
    }
    fn sign_in(&mut self) {
        self.v.account.trouble = None;
        if let Some(old) = self.v.account.waiting.take() { old.abort() }
        self.v.account.waiting = Some(self.jobs.sign_in())
    }
    /// A line in the settings with room for a picture at its start. Returns the line.
    pub fn line(&self, ui: &mut Ui, h: f32) -> Rect {
        let a = row(ui, h);
        let theme = css::active();
        let bg = theme.surface_bg.unwrap_or_else(|| Color::white(0.044));
        ui.painter().fill(a, 13., bg.fade(theme.surface_opacity.unwrap_or(1.0)));
        a
    }
    /// A line that does something. `detail` stands at its end.
    pub fn doing(&self, ui: &mut Ui, key: &str, i: Icon, color: u32, label: &str, detail: &str) -> bool {
        let a = self.line(ui, 48.);
        let (r, h) = hit(ui, key, a, label);
        ui.painter().fill(a, 13., Color::white(0.05 * h));
        badge(ui, sub(a, 13., 11., 26., 26.), i, Color::hex(color));
        let w = ui.ctx.measure(detail, 12.5, Weight::Regular).x.min(a.width() * 0.5);
        text(ui, sub(a, 51., 0., a.width() - w - 92., 48.), label, 13.5, Weight::Medium, text_color());
        text(ui, sub(a, a.width() - w - 34., 0., w + 1., 48.), detail, 12.5, Weight::Regular, muted_color());
        ui.painter().icon(vec2(a.right() - 19., a.center().y), 14., Icon::ChevronRight, faint_color());
        r.clicked()
    }
    /// The picture of a person, or the first letter of their name.
    pub fn person(&mut self, ui: &mut Ui, a: Rect, name: &str, picture: &str) {
        if picture.is_empty() {
            let first = name.trim().chars().next().unwrap_or('W').to_uppercase().to_string();
            ui.painter().fill(a, Corner::Capsule, Color::white(0.11));
            center(ui, a, &first, a.width() * 0.4, Weight::Semibold, text_color())
        } else {
            self.cover(ui, a, &face(picture), true, Icon::User)
        }
    }

    // ----- settings -----

    pub fn account_settings(&mut self, ui: &mut Ui) {
        let a = self.line(ui, 66.);
        let art = sub(a, 14., 14., 38., 38.);
        let right = vec2(a.right() - 14., a.center().y);
        let Some(s) = self.signed_in() else {
            ui.painter().fill(art, Corner::Capsule, Color::white(0.09));
            ui.painter().icon(art.center(), 20., Icon::User, muted_color());
            let waiting = self.v.account.waiting.is_some();
            let (clicked, w) = if waiting { small_button(ui, "stop", right, tr("Cancel"), false) } else { small_button(ui, "google", right, tr("Continue with Google"), true) };
            let names = a.width() - w - 92.;
            text(ui, sub(a, 64., 14., names, 20.), tr("Sign in with Google"), 13.5, Weight::Semibold, text_color());
            let line = if waiting { tr("Waiting for your browser…") } else { tr("Playlists, likes and statistics on all your devices") };
            text(ui, sub(a, 64., 34., names, 18.), line, 12., Weight::Regular, muted_color());
            if clicked {
                if waiting {
                    if let Some(task) = self.v.account.waiting.take() { task.abort() }
                } else {
                    self.sign_in()
                }
            }
            if let Some(why) = self.v.account.trouble { para(ui, why) }
            return;
        };
        self.person(ui, art, &s.name, s.avatar.as_deref().unwrap_or_default());
        let out = frame::ghost(ui, "sign-out", rect(right.x - 32., right.y - 16., 32., 32.), Icon::LogOut, 16., tr("Sign out"), false);
        let (page, w) = small_button(ui, "profile", right - vec2(38., 0.), tr("Profile"), false);
        let names = a.width() - w - 134.;
        text(ui, sub(a, 64., 14., names, 20.), &s.name, 13.5, Weight::Semibold, text_color());
        let st = &self.v.account;
        let state = if st.syncing.load(Ordering::Relaxed) {
            tr("Syncing…")
        } else if let Some(why) = st.trouble {
            why
        } else if st.synced.is_some() {
            tr("Synced")
        } else {
            ""
        };
        let line = if state.is_empty() { s.email } else { format!("{} · {state}", s.email) };
        text(ui, sub(a, 64., 34., names, 18.), &line, 12., Weight::Regular, muted_color());
        if page { self.go(Route::Profile(String::new())) }
        if out { self.sign_out(ui.ctx) }
    }
    fn sign_out(&mut self, ctx: &mut Context) {
        self.jobs.api.account.sign_out();
        let syncing = self.v.account.syncing.clone();
        self.v.account = State { syncing, ..Default::default() };
        self.pages.retain(|r, _| !matches!(r, Route::Profile(_)));
        self.errors.retain(|r, _| !matches!(r, Route::Profile(_)));
        ctx.toast(Some(Icon::Check), tr("Signed out. Your library stays on this device."))
    }

    pub fn service_settings(&mut self, ui: &mut Ui) {
        for s in Service::ALL {
            let member = self.jobs.api.services.member(s);
            let a = self.line(ui, 58.);
            let art = sub(a, 14., 13., 32., 32.);
            match member.as_ref().filter(|m| !m.avatar.is_empty()) {
                Some(m) => self.person(ui, art, &m.name, &m.avatar),
                None => mark(ui, art, s),
            }
            let right = vec2(a.right() - 14., a.center().y);
            let mut used = 0.;
            let line = match (&member, s) {
                (Some(m), _) => m.name.clone(),
                (None, Service::YouTube) => tr("Your playlists, and a Home that knows you").into(),
                (None, Service::Spotify) => tr("Public and private playlists, and Liked Songs").into(),
                (None, Service::Deezer) => tr("Your public playlists").into(),
                (None, Service::ListenBrainz) => tr("Your playlists, and a history of what you play").into(),
                (None, Service::LastFm) => tr("Your Loved Tracks").into(),
            };
            if member.is_some() {
                if frame::ghost(ui, ("leave", s), rect(right.x - 32., right.y - 16., 32., 32.), Icon::LogOut, 16., tr("Disconnect"), false) {
                    self.disconnect(ui.ctx, s)
                }
                let (lists, w) = small_button(ui, ("lists", s), right - vec2(38., 0.), tr("Playlists"), false);
                used = w + 38.;
                if lists { self.open_import_from(s) }
            } else {
                let open = self.v.account.form.as_ref().is_some_and(|f| f.service == s);
                let page = matches!(s, Service::YouTube | Service::Spotify);
                let waiting = self.v.account.window == Some(s);
                let label = if waiting { tr("Waiting…") } else if open { tr("Cancel") } else if page { tr("Sign in") } else { tr("Connect") };
                let (pressed, w) = small_button(ui, ("connect", s), right, label, false);
                used += w;
                if pressed && !waiting {
                    self.v.account.service_trouble = None;
                    if !page {
                        self.v.account.form = (!open).then(|| Form { service: s, who: String::new(), token: String::new(), busy: false, focus: true })
                    } else if self.v.account.window.is_none() {
                        self.v.account.window = Some(s);
                        self.jobs.window(s)
                    }
                }
            }
            let names = a.width() - used - 86.;
            text(ui, sub(a, 60., 11., names, 19.), s.name(), 13.5, Weight::Medium, text_color());
            text(ui, sub(a, 60., 30., names, 17.), &line, 12., Weight::Regular, muted_color());
            if self.v.account.form.as_ref().is_some_and(|f| f.service == s) { self.connect_form(ui) }
            if let Some((_, why)) = self.v.account.service_trouble.filter(|t| t.0 == s) { para(ui, why) }
            if let Some(m) = member.filter(|m| s == Service::ListenBrainz && !m.secret.is_empty()) {
                if self.setting_switch(ui, tr("Report what you play to ListenBrainz"), m.scrobble) {
                    self.jobs.api.services.set(s, Some(Member { scrobble: !m.scrobble, ..m }))
                }
            }
        }
        para(ui, tr("Sign-ins are encrypted and stay on this device."))
    }
    fn connect_form(&mut self, ui: &mut Ui) {
        let Some(mut f) = self.v.account.form.take() else { return };
        let a = row(ui, 38.);
        let label = if f.busy { tr("Connecting…") } else { tr("Connect") };
        let bw = ui.ctx.measure(label, 12., Weight::Semibold).x + 28.;
        let token = f.service == Service::ListenBrainz;
        let w = (a.width() - bw - if token { 20. } else { 10. }) * if token { 0.45 } else { 1. };
        let hint = match f.service { Service::Deezer => tr("Deezer user number or link to your profile"), _ => tr("Username") };
        let r = ui.in_rect("who", sub(a, 0., 0., w, 38.), |ui| ui.add(TextEdit::new(&mut f.who).hint(hint).width(w)));
        ui.ctx.access_label(r.id, hint);
        if std::mem::take(&mut f.focus) { ui.ctx.set_focus(Some(r.id)) }
        self.v.editing |= r.focused;
        if token {
            let hint = tr("User token, to report what you play (optional)");
            let tw = a.width() - bw - 20. - w;
            let r = ui.in_rect("token", sub(a, w + 10., 0., tw, 38.), |ui| ui.add(TextEdit::new(&mut f.token).password().hint(hint).width(tw)));
            ui.ctx.access_label(r.id, hint);
            self.v.editing |= r.focused
        }
        let go = small_button(ui, "form-connect", vec2(a.right(), a.center().y), label, true).0 || self.v.editing && ui.ctx.input.key(Key::Enter);
        if go && !f.busy && !f.who.trim().is_empty() {
            f.busy = true;
            self.v.account.service_trouble = None;
            self.jobs.connect(f.service, f.who.clone(), f.token.clone())
        }
        self.v.account.form = Some(f)
    }
    fn disconnect(&mut self, ctx: &mut Context, s: Service) {
        self.jobs.api.services.set(s, None);
        self.v.account.offers.remove(&s);
        if matches!(s, Service::YouTube | Service::Spotify) {
            // The cookies of its sign-in page, which only this app puts there.
            let _ = std::fs::remove_dir_all(folder(s));
        }
        if s == Service::YouTube { self.reload(Route::home()) }
        ctx.toast(Some(Icon::Check), tr("Disconnected"))
    }
    /// The playlists of a service, asked for once.
    pub fn look_for_offers(&mut self, s: Service, again: bool) {
        if again { self.v.account.offers.remove(&s); }
        let connected = self.jobs.api.services.member(s).is_some();
        if connected && !self.v.account.offers.contains_key(&s) && self.v.account.looking.insert(s) {
            self.jobs.service_offers(s)
        }
    }

    pub fn library_settings(&mut self, ui: &mut Ui) {
        let lists = self.library().iter().filter(|i| i.kind == LibraryKind::Playlist).count();
        let a = self.line(ui, 48.);
        badge(ui, sub(a, 13., 11., 26., 26.), Icon::Library, Color::hex(0x4b5568));
        text(ui, sub(a, 51., 0., 200., 48.), tr("On this device"), 13.5, Weight::Medium, text_color());
        let line = tf("{likes} liked · {lists} playlists", &[("likes", &self.likes.len().to_string()), ("lists", &lists.to_string())]);
        right(ui, sub(a, 200., 0., a.width() - 216., 48.), &line, 12.5, Weight::Regular, muted_color());
        if self.doing(ui, "import", Icon::Upload, 0x4b5568, tr("Import playlist"), tr("Link, account or file")) { self.open_import() }
        if self.doing(ui, "backup", Icon::Download, 0x4b5568, tr("Save a backup"), tr("Your library in one file")) {
            let j = self.jobs.clone();
            tokio::task::spawn_blocking(move || {
                let name = format!("wavly-library-{}.json", &user_data::iso(local_ms())[..10]);
                let done = native::save_download(&name, &j.api.library.backup()).ok_or(tr("Couldn’t save changes. Check the free space on your drive."));
                j.news(News::Backup(done.map(|_| tr("Saved in Downloads").into())))
            });
        }
        if self.doing(ui, "restore", Icon::Folder, 0x4b5568, tr("Restore a backup"), tr("Adds what is missing")) {
            let j = self.jobs.clone();
            tokio::task::spawn_blocking(move || {
                let Some(path) = native::pick_file() else { return };
                let done = std::fs::read(path).ok().and_then(|b| j.api.library.restore(&b).ok()).ok_or(tr("This is not a backup of Wavly."));
                j.news(News::Backup(done.map(|(lists, likes)| tf("Added {lists} playlists and {likes} songs", &[("lists", &lists.to_string()), ("likes", &likes.to_string())]))))
            });
        }
        if self.doing(ui, "forget", Icon::Trash, 0xd9364a, tr("Clear the library on this device"), "") { self.popup(ui.ctx, menus::Menu::Forget) }
    }

    // ----- in the background -----

    /// Keeps the library in step with the account, and tells ListenBrainz what plays.
    pub fn accounts_tick(&mut self, focused: bool) {
        let came_back = focused && !std::mem::replace(&mut self.v.account.was_focused, focused);
        self.scrobble();
        if cfg!(test) || self.signed_in().is_none() {
            return;
        }
        let now = self.jobs.api.library.revision();
        let st = &mut self.v.account;
        if st.edited.is_none_or(|e| e.0 != now) { st.edited = Some((now, Instant::now())) }
        let since = st.tried.map(|t| t.elapsed());
        // Several edits in a row go up together.
        let settled = st.edited.is_some_and(|e| e.1.elapsed() > Duration::from_secs(3)) && self.jobs.api.account.behind(&self.jobs.api.library);
        let due = match since {
            None => true,
            // What failed is not tried again at once.
            Some(t) => t > LOOK || t > Duration::from_secs(8) && st.trouble.is_none() && (came_back || settled),
        };
        if due && !st.syncing.load(Ordering::Relaxed) {
            st.tried = Some(Instant::now());
            self.jobs.sync(st.syncing.clone(), since.is_none())
        }
    }
    fn scrobble(&mut self) {
        let Some(t) = self.audio.now_playing.as_ref().filter(|t| self.audio.is_playing() && t.uri.starts_with("wavly:track:")) else { return };
        let known = &mut self.v.account.scrobbled;
        let new = known.0 != t.uri;
        if new { *known = (t.uri.clone(), false) }
        let enough = (t.duration_ms / 2).clamp(10_000, 30_000);
        let heard = !known.1 && self.audio.position_ms >= enough;
        if heard { known.1 = true }
        if (new || heard) && self.jobs.api.services.member(Service::ListenBrainz).is_some_and(|m| m.scrobble) {
            let (api, title, by) = (self.jobs.api.clone(), t.title.clone(), t.artist_names.clone());
            tokio::spawn(async move { api.services.scrobble(&title, &by, heard).await });
        }
    }
    pub fn forget_library(&mut self, ctx: &mut Context) {
        match self.jobs.api.library.clear() {
            Ok(()) => {
                self.library_changed();
                ctx.toast(Some(Icon::Check), tr("Your library here is empty"))
            }
            Err(_) => ctx.toast(Some(Icon::Warning), tr("Couldn’t save changes. Check the free space on your drive.")),
        }
    }
    /// Shows a library that something other than a press changed.
    fn library_changed(&mut self) {
        self.pages.retain(|r, _| !(r.uri().starts_with("wavly:playlist:my.") && *r != self.route) && *r != Route::Recents(0));
        for r in [Route::library(), Route::item(LIKED)] { self.reload(r) }
        if self.route.uri().starts_with("wavly:playlist:my.") { self.reload(self.route.clone()) }
    }
    pub fn account_news(&mut self, ctx: &mut Context, news: News) {
        ctx.request_repaint();
        match news {
            News::SignedIn(done) => {
                self.v.account.waiting = None;
                match done {
                    Ok(()) => {
                        self.v.account.tried = None;
                        self.errors.retain(|r, _| !matches!(r, Route::Profile(_)));
                        ctx.show_window();
                        ctx.toast(Some(Icon::Check), tr("Signed in. Your library is syncing."))
                    }
                    // Nobody came back from the browser, which is no error.
                    Err(Trouble::SignedOut) => (),
                    Err(e) => self.v.account.trouble = Some(say(e)),
                }
            }
            News::Synced(done) => {
                self.v.account.trouble = None;
                match done {
                    Ok(changed) => {
                        self.v.account.synced = Some(Instant::now());
                        if changed { self.library_changed() }
                    }
                    Err(e) => self.v.account.trouble = Some(if e == Trouble::SignedOut { tr("Your sign-in has expired.") } else { say(e) }),
                }
            }
            News::Connected(s, done) => {
                if self.v.account.window == Some(s) { self.v.account.window = None }
                match done {
                    Ok(()) => {
                        self.v.account.form = None;
                        self.v.account.service_trouble = None;
                        if s == Service::YouTube { self.reload(Route::home()) }
                        ctx.toast(Some(Icon::Check), tf("{name} is connected", &[("name", s.name())]))
                    }
                    Err(why) => {
                        if let Some(f) = &mut self.v.account.form { f.busy = false }
                        self.v.account.service_trouble = Some((s, why))
                    }
                }
            }
            News::Offers(s, list) => {
                self.v.account.looking.remove(&s);
                self.v.account.offers.insert(s, list);
            }
            News::People(q, people) => {
                if let Some(Sheet::People { asked, list, .. }) = &mut self.v.account.sheet {
                    if *asked == Some(q) { *list = Some(people) }
                }
            }
            News::Follows(people) => {
                if let Some(Sheet::Follows { list, .. }) = &mut self.v.account.sheet { *list = Some(people) }
            }
            News::Saved(done) => match done {
                Ok(()) => {
                    self.v.account.sheet = None;
                    self.pages.retain(|r, _| !matches!(r, Route::Profile(_)) || *r == self.route);
                    self.reload(Route::Profile(String::new()));
                    ctx.toast(Some(Icon::Check), tr("Profile saved"))
                }
                Err(e) => {
                    if let Some(Sheet::Edit { busy, trouble, .. }) = &mut self.v.account.sheet { (*busy, *trouble) = (false, Some(say(e))) }
                }
            },
            News::Followed(r, done) => {
                if let Err(e) = done { ctx.toast(Some(Icon::Warning), say(e)) }
                self.reload(r)
            }
            News::Link(done) => match done {
                Ok(link) => {
                    ctx.copy_text(link);
                    ctx.toast(Some(Icon::Link), tr("Link copied. Everybody who has it can open this playlist."))
                }
                Err(e) => ctx.toast(Some(Icon::Warning), say(e)),
            },
            News::Backup(done) => match done {
                Ok(line) => {
                    self.library_changed();
                    ctx.toast(Some(Icon::Check), line)
                }
                Err(why) => ctx.toast(Some(Icon::Warning), why),
            },
        }
    }

    // ----- the sidebar -----

    /// Who is signed in, at the foot of the sidebar.
    pub fn sidebar_person(&mut self, ui: &mut Ui, a: Rect, folded: bool) {
        let s = self.signed_in();
        let label = s.as_ref().map_or(tr("Sign in").to_owned(), |s| s.name.clone());
        let on = self.route == Route::Profile(String::new());
        let (r, h) = hit(ui, "me", a, &label);
        ui.painter().fill(a, if folded { Corner::Capsule } else { Corner::Radius(9.) }, Color::white(if on { 0.09 } else { 0.055 * h }));
        let art = if folded { Rect::from_center_size(a.center(), vec2(28., 28.)) } else { sub(a, 7., (a.height() - 26.) * 0.5, 26., 26.) };
        match &s {
            Some(s) => self.person(ui, art, &s.name, s.avatar.as_deref().unwrap_or_default()),
            None => {
                ui.painter().fill(art, Corner::Capsule, Color::white(0.09));
                ui.painter().icon(art.center(), 15., Icon::User, muted_color().lerp(text_color(), h))
            }
        }
        if !folded {
            text(ui, sub(a, 42., 0., a.width() - 48., a.height()), &label, 12.5, Weight::Medium, muted_color().lerp(text_color(), h))
        } else if r.hovered {
            beside(ui, r.id, a, &label)
        }
        if r.clicked() { self.go(Route::Profile(String::new())) }
    }

    // ----- the page of a person -----

    /// The own page while nobody is signed in.
    pub fn profile_door(&mut self, ui: &mut Ui) {
        lower(ui);
        let waiting = self.v.account.waiting.is_some();
        let detail = if waiting { tr("Waiting for your browser…") } else { tr("Playlists, likes and statistics on all your devices, and a page for your friends to follow.") };
        if state(ui, Icon::User, tr("Sign in to Wavly"), detail, Some(if waiting { (tr("Cancel"), Icon::Close) } else { (tr("Continue with Google"), Icon::User) })) {
            if waiting {
                if let Some(task) = self.v.account.waiting.take() { task.abort() }
            } else {
                self.sign_in()
            }
        }
        if let Some(why) = self.v.account.trouble {
            let a = row(ui, 24.);
            center(ui, a, why, 12.5, Weight::Regular, accent_color())
        }
    }
    pub fn profile_page(&mut self, ui: &mut Ui, p: &ProfileView) {
        ui.spacing = 0.;
        let who = &p.profile;
        if !who.banner_url.is_empty() {
            let view = ui.clip;
            let a = row(ui, 150.);
            let b = rect(view.left(), a.top() - 20., view.width(), 200.);
            if b.intersects(&view) {
                self.banner(ui, b, &face(&who.banner_url));
                let m = self.extra.theme.meta();
                let floor = m.paint(m.panel);
                ui.painter().gradient(b, 0., floor.fade(0.), floor, vec2(0., 1.))
            }
        }
        let tight = ui.available_width() < 560.;
        let z = if tight { 76. } else { 104. };
        let a = row(ui, z);
        let art = sub(a, 0., 0., z, z);
        self.person(ui, art, who.name(), &who.avatar_url);
        if p.own && hit(ui, "face", art, tr("Edit profile")).0.clicked() { self.edit_profile(who) }
        let b = Rect { min: vec2(a.left() + z + 22., a.top()), max: a.max };
        let mut y = if who.bio.is_empty() { z * 0.5 - 32. } else { z * 0.5 - 44. };
        let size = if tight { 22. } else { 30. };
        text(ui, sub(b, 0., y, b.width(), 36.), who.name(), size, Weight::ExtraBold, text_color());
        let nw = ui.ctx.measure(who.name(), size, Weight::ExtraBold).x + 12.;
        text(ui, sub(b, nw, y + 6., b.width() - nw, 28.), &format!("@{}", who.username), 13., Weight::Medium, faint_color());
        y += 38.;
        if !who.bio.is_empty() {
            text(ui, sub(b, 0., y, b.width(), 20.), &who.bio, 13., Weight::Regular, muted_color());
            y += 24.
        }
        let own_lists: Vec<LibraryItem> = if p.own { self.library().iter().filter(|i| i.kind == LibraryKind::Playlist).cloned().collect() } else { Vec::new() };
        let lists = if p.own { own_lists.len() } else { p.playlists.len() };
        let mut x = 0.;
        for (n, one, many, followers) in [(p.followers, "{count} follower", "{count} followers", Some(true)), (p.following.len(), "{count} following", "{count} following", Some(false)), (lists, "{count} playlist", "{count} playlists", None)] {
            let label = tf(if n == 1 { one } else { many }, &[("count", &n.to_string())]);
            let w = ui.ctx.measure(&label, 13., Weight::Medium).x + 1.;
            if x + w > b.width() { break }
            let at = sub(b, x, y, w, 20.);
            match followers {
                Some(f) => if link_text_ex(ui, ("follow-list", f), at, &label, 13., Weight::Medium, muted_color()).0 {
                    self.v.account.sheet = Some(Sheet::Follows { title: if f { tr("Followers") } else { tr("Following") }, list: None });
                    let (j, id) = (self.jobs.clone(), who.user_id.clone());
                    tokio::spawn(async move { j.news(News::Follows(j.api.account.follows(&id, f).await.unwrap_or_default())) });
                },
                None => text(ui, at, &label, 13., Weight::Medium, muted_color()),
            }
            x += w + 16.
        }
        ui.space(18.);
        let (mut a, mut x) = (row(ui, 36.), 0.);
        let mut button = |ui: &mut Ui, key: &str, i: Icon, label: &str, strong: bool| {
            if x > 0. && x + ui.ctx.measure(label, 13., Weight::Semibold).x + 50. > a.width() {
                ui.space(8.);
                (a, x) = (row(ui, 36.), 0.)
            }
            let (on, w) = slab(ui, key, vec2(a.left() + x, a.top()), i, label, strong);
            x += w + 8.;
            on
        };
        if p.own {
            if button(ui, "edit", Icon::Pencil, tr("Edit profile"), false) { self.edit_profile(who) }
            if button(ui, "people", Icon::Search, tr("Find people"), false) {
                self.v.account.sheet = Some(Sheet::People { query: String::new(), asked: None, at: 0., list: None, focus: true })
            }
        } else if self.signed_in().is_some() {
            let (i, label) = if p.followed { (Icon::Check, tr("Following")) } else { (Icon::Plus, tr("Follow")) };
            if button(ui, "follow", i, label, !p.followed) && !self.loading.contains_key(&self.route) {
                let (j, id, on, r) = (self.jobs.clone(), who.user_id.clone(), !p.followed, self.route.clone());
                // Shown at once. The page is read again after the server has it.
                let mut now = p.clone();
                now.followed = on;
                now.followers = if on { now.followers + 1 } else { now.followers.saturating_sub(1) };
                self.pages.insert(r.clone(), Arc::new(Page::Profile(Box::new(now))));
                tokio::spawn(async move { j.news(News::Followed(r, j.api.account.follow(&id, on).await)) });
            }
        }
        if button(ui, "share", Icon::Share, tr("Copy link"), false) {
            ui.ctx.copy_text(format!("{WEB}/u/{}", who.username));
            ui.ctx.toast(Some(Icon::Copy), tr("Link copied"))
        }
        let card = |uri: String, kind: EntityKind, title: &str, subtitle: String, art: ImageSet, round: bool| Card { uri, kind, title: title.into(), subtitle, art, round, color: None, track: None };
        let songs = |n: u64| tf(if n == 1 { "{count} song" } else { "{count} songs" }, &[("count", &n.to_string())]);
        let cards: Vec<Card> = if p.own {
            own_lists.iter().map(|i| card(i.uri.clone(), EntityKind::Playlist, &i.name, i.count.map(songs).unwrap_or_default(), i.art.clone(), false)).collect()
        } else {
            p.playlists.iter().map(|l| card(l.uri.clone(), EntityKind::Playlist, &l.title, songs(l.total_tracks), l.art.clone(), false)).collect()
        };
        if cards.is_empty() {
            ui.space(28.);
            section_title(ui, tr("Playlists"));
            para(ui, if p.own { tr("No playlists yet.") } else { tr("No public playlists yet.") })
        } else {
            self.shelf_strip(ui, tr("Playlists"), &cards)
        }
        if !p.following.is_empty() {
            let people: Vec<Card> = p.following.iter().map(|f| card(person_uri(f), EntityKind::Artist, f.name(), String::new(), face(&f.avatar_url), true)).collect();
            self.shelf_strip(ui, tr("Following"), &people)
        }
        if p.own {
            let heard = self.jobs.api.library.history();
            self.track_shelf(ui, "Recently Played", &heard[..heard.len().min(16)], "", Some(Route::Recents(0)))
        }
        ui.space(20.)
    }
    fn edit_profile(&mut self, p: &Profile) {
        self.v.account.sheet = Some(Sheet::Edit { profile: Box::new(p.clone()), busy: false, trouble: None })
    }

    pub fn account_sheet(&mut self, ctx: &mut Context) {
        let Some(mut sheet) = self.v.account.sheet.take() else { return };
        self.v.editing = true;
        let mut open = None;
        let close = match &mut sheet {
            Sheet::Edit { profile: p, busy, trouble } => {
                let mut save = false;
                let ((), close) = over(ctx, "edit-profile", vec2(460., 580.), tr("Edit profile"), *busy, |ui| { let h = ui.available_height(); ScrollArea::new().id("edit").height(h).show(ui, |ui| {
                    ui.spacing = 0.;
                    let a = row(ui, 104.);
                    ui.painter().fill(a, 12., Color::white(0.045));
                    if p.banner_url.is_empty() {
                        center(ui, a, tr("No banner"), 12., Weight::Regular, faint_color())
                    } else {
                        let old = ui.mask;
                        ui.mask = ui.painter().add_mask(a, 12., false, Default::default());
                        self.banner(ui, a, &face(&p.banner_url));
                        ui.mask = old
                    }
                    let (pick, w) = small_button(ui, "banner", vec2(a.right() - 10., a.bottom() - 26.), tr("Banner"), true);
                    if pick { if let Some(url) = native::pick_file().and_then(|f| small(&f, 1440, 480)) { p.banner_url = url } }
                    if !p.banner_url.is_empty() && small_button(ui, "no-banner", vec2(a.right() - w - 18., a.bottom() - 26.), tr("Remove"), true).0 { p.banner_url.clear() }
                    ui.space(12.);
                    let a = row(ui, 60.);
                    self.person(ui, sub(a, 0., 0., 60., 60.), p.name(), &p.avatar_url);
                    let (change, remove) = (ui_width(ui, tr("Change picture")), ui_width(ui, tr("Remove")));
                    let pick = small_button(ui, "picture", vec2(a.left() + 76. + change, a.center().y), tr("Change picture"), false).0;
                    if pick { if let Some(url) = native::pick_file().and_then(|f| small(&f, 360, 360)) { p.avatar_url = url } }
                    if !p.avatar_url.is_empty() && small_button(ui, "no-picture", vec2(a.left() + 84. + change + remove, a.center().y), tr("Remove"), false).0 { p.avatar_url.clear() }
                    ui.space(12.);
                    let w = ui.available_width();
                    let label = |ui: &mut Ui, s: &str| { let a = row(ui, 20.); text(ui, sub(a, 3., 0., w, 18.), s, 11.5, Weight::Medium, muted_color()) };
                    label(ui, tr("Name"));
                    let r = ui.add(TextEdit::new(&mut p.display_name).width(w));
                    ui.ctx.access_label(r.id, tr("Name"));
                    ui.space(9.);
                    label(ui, tr("Username"));
                    let r = ui.add(TextEdit::new(&mut p.username).width(w));
                    if r.changed { p.username = account::username(&p.username) }
                    ui.ctx.access_label(r.id, tr("Username"));
                    ui.space(9.);
                    label(ui, tr("About you"));
                    let r = ui.add(TextEdit::new(&mut p.bio).width(w).rows(2));
                    ui.ctx.access_label(r.id, tr("About you"));
                    ui.space(9.);
                    let a = row(ui, 34.);
                    text(ui, sub(a, 2., 0., w - 70., 34.), tr("Everybody can find and follow me"), 13., Weight::Medium, text_color());
                    let r = ui.in_rect("public", sub(a, w - 54., 1., 52., 32.), |ui| ui.add(Toggle::new(&mut p.is_public).scale(0.86).tint(accent_color())));
                    ui.ctx.access_label(r.id, tr("Everybody can find and follow me"));
                    ui.space(8.);
                    let a = row(ui, 36.);
                    if let Some(why) = trouble { let l = clamp(ui, why, 12., Weight::Regular, w - 130., 2); ui.painter().text(vec2(a.left(), a.center().y - l.size.y * 0.5), &l, accent_color()) }
                    let label = if *busy { tr("Saving…") } else { tr("Save") };
                    let bw = ui.ctx.measure(label, 13., Weight::Semibold).x + 50.;
                    save = slab(ui, "save", vec2(a.right() - bw, a.top()), Icon::Check, label, true).0 && !*busy;
                }) });
                if save {
                    (*busy, *trouble) = (true, None);
                    let (j, p) = (self.jobs.clone(), p.clone());
                    tokio::spawn(async move { j.news(News::Saved(j.api.account.update_profile(&p).await.map(|_| ()))) });
                }
                close
            }
            Sheet::People { query, asked, at, list, focus } => {
                let ((), close) = over(ctx, "people", vec2(440., 460.), tr("Find people"), false, |ui| {
                    let w = ui.available_width();
                    let r = ui.add(TextEdit::new(query).search().hint(tr("Name or @username")).width(w));
                    if std::mem::take(focus) { ui.ctx.set_focus(Some(r.id)) }
                    if r.changed { *at = ui.ctx.time + 0.25 }
                    open = self.people(ui, list.as_deref())
                });
                if asked.as_ref() != Some(query) && ctx.time >= *at {
                    *asked = Some(query.clone());
                    let (j, q) = (self.jobs.clone(), query.clone());
                    tokio::spawn(async move { let found = j.api.account.people(&q).await.unwrap_or_default(); j.news(News::People(q, found)) });
                } else if ctx.time < *at {
                    ctx.request_repaint_after(Duration::from_millis(60))
                }
                close
            }
            Sheet::Follows { title, list } => over(ctx, "follows", vec2(400., 420.), title, false, |ui| open = self.people(ui, list.as_deref())).1,
        };
        if let Some(name) = open {
            ctx.set_focus(None);
            self.go(Route::Profile(name))
        } else if close {
            ctx.set_focus(None)
        } else {
            self.v.account.sheet = Some(sheet)
        }
    }
    /// People below each other. Returns the name of the one that was picked.
    fn people(&mut self, ui: &mut Ui, list: Option<&[Profile]>) -> Option<String> {
        let mut picked = None;
        let h = ui.available_height();
        match list {
            None => { let a = row(ui, h); spinner(ui, a.center(), 0.7) }
            Some([]) => { let a = row(ui, h * 0.7); center(ui, a, tr("Nobody here yet"), 13., Weight::Regular, muted_color()) }
            Some(list) => ScrollArea::new().id("people").height(h).show(ui, |ui| {
                ui.spacing = 0.;
                for p in list {
                    let b = row(ui, 56.);
                    let (r, h) = hit(ui, ("person", &p.user_id), b, p.name());
                    ui.painter().fill(b, 10., Color::white(0.06 * h));
                    self.person(ui, sub(b, 8., 8., 40., 40.), p.name(), &p.avatar_url);
                    text(ui, sub(b, 60., 9., b.width() - 70., 20.), p.name(), 13.5, Weight::Semibold, text_color());
                    text(ui, sub(b, 60., 29., b.width() - 70., 17.), &format!("@{}", p.username), 12., Weight::Regular, muted_color());
                    if r.clicked() { picked = Some(p.username.clone()) }
                }
            }),
        }
        picked
    }
}
fn ui_width(ui: &mut Ui, label: &str) -> f32 {
    ui.ctx.measure(label, 12., Weight::Semibold).x + 28.
}
