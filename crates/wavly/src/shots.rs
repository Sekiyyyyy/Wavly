//! Pictures of the app with live data, drawn without a window:
//! `WAVLY_SHOTS=dir cargo test -p wavly shots -- --ignored`, and `WAVLY_SIZE=1000x640` for another window.
use super::*;
use rust_glass::{headless::Headless, input::Event as E};
use theme::ThemeId;

struct Demo(Desk, ImageId);
impl App for Demo {
    fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
        self.0.tick(ctx);
        css::set_active(self.0.extra.theme.meta().base(self.0.extra.solid));
        self.0.shell(ctx, self.1);
    }
}


/// Runs frames in real time until `done`, then lets everything settle.
async fn until(host: &mut Headless, app: &mut Demo, what: &str, done: impl Fn(&Desk) -> bool) {
    let start = Instant::now();
    while !done(&app.0) {
        host.step(app, 0.03, &[]);
        let d = &app.0;
        let words = d.audio.now_playing.as_ref().and_then(|t| d.pages.get(&Route::Lyrics(t.uri.clone()))).map(|p| match &**p { Page::Lyrics(l) => (l.lines.len(), l.lines.iter().filter(|l| !l.translation.is_empty()).count()), _ => (0, 0) });
        assert!(start.elapsed().as_secs() < 25, "{what}: {:?}, {:?}, at {} ms, words {words:?}", d.errors, d.audio.error, d.audio.position_ms);
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    if what == "words" { return }
    for _ in 0..60 {
        host.step(app, 0.03, &[]);
        if app.0.art.idle() { break }
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
    for _ in 0..30 { host.step(app, 0.03, &[]) }
}

/// The app without a window, on a library of its own that starts with that of an installed Wavly.
fn demo() -> (tempfile::TempDir, Headless, Demo, PathBuf, (u32, u32)) {
    let dir = PathBuf::from(std::env::var_os("WAVLY_SHOTS").expect("WAVLY_SHOTS"));
    let size = std::env::var("WAVLY_SIZE").ok().and_then(|s| s.split_once('x').map(|(w, h)| (w.parse().unwrap(), h.parse().unwrap())));
    let size: (u32, u32) = size.unwrap_or((1380, 818));
    let own = tempfile::tempdir().unwrap();
    let old = std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Wavly").join("library.json"));
    let library = wavly_core::library::Library::open(&own.path().join("library.json"), old.as_deref());
    let mut host = Headless::new(size.0, size.1, 1.).unwrap();
    host.ctx.theme.dark = true;
    fonts(&mut host.ctx);
    let glow = glow(&mut host.ctx);
    let mut desk = Desk::new(ApiClient::with_library(Arc::new(library)));
    desk.v.glow = Some(glow);
    desk.extra = Extras { lyric_size: 1, ..Default::default() };
    desk.presence = None;
    (own, host, Demo(desk, glow), dir, size)
}

/// The picker above the lyrics, the list of their sources, and the window of the cards.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the network and a GPU"]
async fn lyrics_can_come_from_elsewhere() {
    let (_own, mut host, mut app, dir, size) = demo();
    let shot = |host: &mut Headless, app: &mut Demo, name: &str| {
        for _ in 0..14 { host.step(app, 0.03, &[]) }
        image::RgbaImage::from_raw(size.0, size.1, host.pixels()).unwrap().save(dir.join(format!("{name}.png"))).unwrap()
    };
    host.step(&mut app, 0.02, &[E::Focus(true)]);
    until(&mut host, &mut app, "playing", |d| d.audio.now_playing.is_some()).await;
    let song = app.0.audio.now_playing.clone().unwrap();
    let key = Route::Lyrics(song.uri.clone());
    app.0.flip(Pane::Lyrics);
    until(&mut host, &mut app, "lyrics", |d| d.pages.contains_key(&key)).await;
    shot(&mut host, &mut app, "lyrics-panel");
    app.0.jobs.lyrics.lock().unwrap().picked.insert(song.uri.clone(), lyrics::Source::Lrclib);
    app.0.pages.remove(&key);
    until(&mut host, &mut app, "other lyrics", |d| matches!(d.pages.get(&key).map(|p| &**p), Some(Page::Lyrics(l)) if l.source == Some(lyrics::Source::Lrclib))).await;
    app.0.v.lyric_sheet = true;
    shot(&mut host, &mut app, "lyrics-sources");
    app.0.v.lyric_sheet = false;
    app.0.share_song(&song);
    until(&mut host, &mut app, "card", |d| d.v.share.as_ref().is_some_and(|s| s.ready())).await;
    shot(&mut host, &mut app, "share-window")
}

/// Where the memory goes, and what a frame of the full screen player costs.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the network and a GPU"]
async fn memory_and_player_costs() {
    fn private() -> u64 {
        use windows::Win32::System::{ProcessStatus::*, Threading::GetCurrentProcess};
        let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
        // SAFETY: the size says which of the two structures it is.
        unsafe { let _ = GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as *mut _, size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32); }
        m.PrivateUsage as u64 >> 20
    }
    let start = private();
    let (_own, mut host, mut app, _, _) = demo();
    println!("test {start} MB, with GPU, fonts and shaders {} MB", private());
    let report = |host: &Headless, what: &str| {
        let (list, reserved) = host.memory();
        let mut sums: Vec<(String, u64, usize)> = Vec::new();
        for (name, size) in list {
            match sums.iter_mut().find(|s| s.0 == name) { Some(s) => { s.1 += size; s.2 += 1 } None => sums.push((name, size, 1)) }
        }
        sums.sort_by_key(|s| std::cmp::Reverse(s.1));
        let line: Vec<String> = sums.iter().take(9).map(|s| format!("{} x{} {:.1}", s.0, s.2, s.1 as f64 / 1048576.)).collect();
        println!("{what}: private {} MB, gpu reserved {} MB: {}", private(), reserved >> 20, line.join(", "))
    };
    host.step(&mut app, 0.02, &[E::Focus(true)]);
    until(&mut host, &mut app, "home", |d| d.pages.contains_key(&Route::home()) && d.audio.now_playing.is_some()).await;
    for _ in 0..60 { host.step(&mut app, 0.03, &[]); tokio::time::sleep(Duration::from_millis(20)).await }
    report(&host, "home, glass");
    app.0.extra.solid = true;
    for _ in 0..300 { host.step(&mut app, 0.03, &[]) }
    report(&host, "home, solid");
    app.0.extra.solid = false;
    let song = Route::Lyrics(app.0.audio.now_playing.as_ref().unwrap().uri.clone());
    until(&mut host, &mut app, "lyrics", |d| d.pages.contains_key(&song)).await;
    app.0.player.set_volume(0.);
    app.0.toggle();
    for expanded in [false, true] {
        if expanded { app.0.expand_player(); app.0.v.stage.mode = stage::Mode::Lyrics }
        for _ in 0..80 { host.step(&mut app, 0.0166, &[]); tokio::time::sleep(Duration::from_millis(8)).await }
        let (mut sum, mut drawn) = ([0f32; 4], 0);
        for _ in 0..240 {
            host.step(&mut app, 0.0166, &[]);
            let (l, g) = (host.info.last, host.info.gpu);
            for (s, v) in sum.iter_mut().zip([l.ui_ms, l.encode_ms, l.gpu_ms.unwrap_or(0.), g.redrawn_px as f32 / 1000.]) { *s += v / 240. }
            drawn += (g.redrawn_px > 0) as u32;
            tokio::time::sleep(Duration::from_millis(4)).await
        }
        println!("{}, playing {}: ui {:.1}, encode {:.1}, gpu {:.1} ms, {:.0} kpx, {drawn} of 240 frames drew", if expanded { "full screen" } else { "home" }, app.0.audio.is_playing(), sum[0], sum[1], sum[2], sum[3]);
        report(&host, if expanded { "full screen" } else { "home, playing" })
    }
}

/// What a frame costs while a page scrolls, at the size of a Full HD screen.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs a GPU, and nothing else that uses it"]
async fn scrolling_costs() {
    let (_own, mut host, mut app, _, _) = demo();
    host.step(&mut app, 0.02, &[E::Focus(true)]);
    app.0.go(Route::Settings);
    for _ in 0..30 { host.step(&mut app, 0.0166, &[]) }
    // Twice, because the GPU of a laptop takes a while to wake up.
    let looks = [("glass", false, false), ("solid", true, false), ("glass, plain", false, true)];
    for (what, solid, plain) in looks.into_iter().chain(looks) {
        (app.0.extra.solid, app.0.extra.plain) = (solid, plain);
        for _ in 0..20 { host.step(&mut app, 0.0166, &[]) }
        let mut sum = [0f32; 6];
        for n in 0..240 {
            host.step(&mut app, 0.0166, &[E::PointerMoved(vec2(600., 400.)), E::Scroll(vec2(0., if n % 40 < 20 { -60. } else { 60. }))]);
            let (l, g) = (host.info.last, host.info.gpu);
            if std::env::var_os("EACH").is_some() && n % 20 == 0 { println!("{what} {n}: gpu {:.1}, {} kpx redrawn", l.gpu_ms.unwrap_or(0.), g.redrawn_px / 1000) }
            for (s, v) in sum.iter_mut().zip([l.ui_ms, l.encode_ms, l.gpu_ms.unwrap_or(0.), g.passes as f32, g.redrawn_px as f32 / 1000., g.captured_px as f32 / 1000.]) { *s += v / 240. }
        }
        println!("{what}: ui {:.1}, encode {:.1}, gpu {:.1} ms, {:.0} passes, {:.0} kpx redrawn, {:.0} kpx captured", sum[0], sum[1], sum[2], sum[3], sum[4], sum[5])
    }
}

/// The windows and pages of an account that is signed in, without one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs a GPU"]
async fn accounts_profiles_and_cards_have_their_windows() {
    use wavly_core::account::{Profile, ProfileView};
    let (_own, mut host, mut app, dir, size) = demo();
    let shot = |host: &mut Headless, app: &mut Demo, name: &str| {
        for _ in 0..14 { host.step(app, 0.03, &[]) }
        image::RgbaImage::from_raw(size.0, size.1, host.pixels()).unwrap().save(dir.join(format!("{name}.png"))).unwrap()
    };
    host.step(&mut app, 0.02, &[E::Focus(true)]);
    app.0.go(Route::Settings);
    shot(&mut host, &mut app, "settings-top");
    let (mut ui, mut encode, mut gpu) = (0., 0., 0.);
    for n in 0..60 {
        let events = [E::PointerMoved(vec2(600., 400.)), E::Scroll(vec2(0., if n < 30 { -20. } else { 0. }))];
        host.step(&mut app, 0.0166, &events);
        (ui, encode, gpu) = (ui + host.info.last.ui_ms, encode + host.info.last.encode_ms, gpu + host.info.last.gpu_ms.unwrap_or(0.));
    }
    println!("scrolling: ui {:.1}, encode {:.1}, gpu {:.1} ms a frame", ui / 60., encode / 60., gpu / 60.);
    shot(&mut host, &mut app, "settings-library");
    app.0.go(Route::Profile(String::new()));
    shot(&mut host, &mut app, "profile-door");
    let person = |n: usize| Profile { user_id: format!("u{n}"), username: format!("listener{n}"), display_name: ["Rani", "Bima", "Sari"][n % 3].into(), bio: "Pop, indie, and too much coffee".into(), is_public: true, ..Default::default() };
    let view = ProfileView { profile: person(1), followers: 12, following: vec![person(0), person(2)], ..Default::default() };
    let r = Route::Profile("listener1".into());
    app.0.pages.insert(r.clone(), Arc::new(Page::Profile(Box::new(view.clone()))));
    app.0.go(r);
    shot(&mut host, &mut app, "profile");
    app.0.v.account.sheet = Some(accounts::Sheet::Edit { profile: Box::new(view.profile.clone()), busy: false, trouble: None });
    shot(&mut host, &mut app, "profile-edit");
    app.0.v.account.sheet = Some(accounts::Sheet::Follows { title: "Followers", list: Some((0..9).map(person).collect()) });
    shot(&mut host, &mut app, "people");
    app.0.v.account.sheet = None;
    app.0.open_import_from(wavly_core::services::Service::Spotify);
    shot(&mut host, &mut app, "import-accounts");
    app.0.v.import = None;
    let song = app.0.jobs.api.library.history().into_iter().find(|t| t.title == "Snooze" || !t.art.sources.is_empty()).unwrap();
    app.0.share_song(&song);
    let start = Instant::now();
    while start.elapsed().as_secs() < 5 { host.step(&mut app, 0.03, &[]); tokio::time::sleep(Duration::from_millis(30)).await }
    shot(&mut host, &mut app, "share")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs a GPU"]
async fn an_import_that_stopped_says_what_is_left() {
    let (_own, mut host, mut app, dir, size) = demo();
    let song = |n: usize| wavly_core::matching::Wanted { title: format!("Song {n}"), artist: "Somebody".into(), ..Default::default() };
    let done = importer::Done { uri: "wavly:playlist:my.x".into(), name: "All Out 80s".into(), count: 104, missing: (0..9).map(song).collect(), rest: (0..37).map(song).collect(), ..Default::default() };
    app.0.open_import();
    app.0.v.import.as_mut().unwrap().done = Some(done);
    for _ in 0..20 { host.step(&mut app, 0.03, &[]) }
    image::RgbaImage::from_raw(size.0, size.1, host.pixels()).unwrap().save(dir.join("import-stopped.png")).unwrap()
}

/// Types, looks and presses as a listener would. It searches about twenty times: YouTube shuts
/// out who does that too often.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the network and a GPU"]
async fn search_waits_for_enter_and_a_playlist_comes_over() {
    let (_own, mut host, mut app, dir, size) = demo();
    let save = |host: &Headless, name: &str| {
        image::RgbaImage::from_raw(size.0, size.1, host.pixels()).unwrap().save(dir.join(format!("{name}.png"))).unwrap()
    };
    host.step(&mut app, 0.02, &[E::Focus(true)]);
    until(&mut host, &mut app, "home", |d| d.pages.contains_key(&Route::home())).await;

    app.0.v.focus_search = true;
    for _ in 0..3 { host.step(&mut app, 0.03, &[]) }
    for c in ["t", "u", "l", "u", "s"] {
        host.step(&mut app, 0.05, &[E::Text(c.into())])
    }
    until(&mut host, &mut app, "offers", |d| d.v.offered == "tulus" && !d.v.offers.cards.is_empty()).await;
    assert_eq!(app.0.route, Route::home(), "typing only offers");
    assert!(app.0.v.offers.queries.len() >= 3, "{:?}", app.0.v.offers.queries);
    host.step(&mut app, 0.03, &[E::Key(Key::Down)]);
    host.step(&mut app, 0.03, &[E::Key(Key::Down)]);
    for _ in 0..10 { host.step(&mut app, 0.03, &[]) }
    save(&host, "offers");
    let second = app.0.v.offers.queries[1].clone();
    host.step(&mut app, 0.03, &[E::Key(Key::Enter)]);
    assert_eq!(app.0.route, Route::Search(second.0 + &second.1), "the line that was chosen");
    app.0.v.focus_search = true;
    for _ in 0..3 { host.step(&mut app, 0.03, &[]) }
    app.0.v.query = "hindia".into();
    host.step(&mut app, 0.03, &[E::Key(Key::Enter)]);
    assert_eq!(app.0.route, Route::Search("hindia".into()), "and else what was typed");
    until(&mut host, &mut app, "results", |d| d.pages.contains_key(&d.route)).await;
    save(&host, "results");

    app.0.open_import();
    for _ in 0..3 { host.step(&mut app, 0.03, &[]) }
    save(&host, "import");
    host.step(&mut app, 0.03, &[E::Text("https://www.deezer.com/album/302127".into())]);
    for _ in 0..3 { host.step(&mut app, 0.03, &[]) }
    host.step(&mut app, 0.03, &[E::Key(Key::Enter)]);
    for _ in 0..12 {
        host.step(&mut app, 0.03, &[]);
        tokio::time::sleep(Duration::from_millis(80)).await
    }
    save(&host, "import-busy");
    let lists = app.0.jobs.api.library.clone();
    let start = Instant::now();
    while lists.overview().items.iter().all(|i| i.kind != LibraryKind::Playlist) {
        assert!(start.elapsed().as_secs() < 40);
        host.step(&mut app, 0.03, &[]);
        tokio::time::sleep(Duration::from_millis(30)).await
    }
    until(&mut host, &mut app, "imported", |_| true).await;
    save(&host, "import-done");
    let made = lists.overview().items.into_iter().find(|i| i.kind == LibraryKind::Playlist).unwrap();
    println!("{} with {:?} songs, at {:?}", made.name, made.count, app.0.route);
    assert!(made.count.unwrap() >= 12);

    // A list of a file, with a song nobody ever sang.
    let file = dir.join("My_mix.csv");
    std::fs::write(&file, "Track Name,Artist Name(s)\nMonokrom,Tulus\nQwertyuiop Nonexistent Zzz,Nobody At All Xyzzy\n").unwrap();
    app.0.v.import = None;
    assert!(app.0.import_dropped(&file) && !app.0.import_dropped(&dir.join("song.mp3")));
    until(&mut host, &mut app, "file", |d| d.jobs.api.library.overview().items.iter().any(|i| i.name == "My mix")).await;
    save(&host, "import-missing");
    std::fs::remove_file(file).unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the network and a GPU"]
async fn every_page_in_every_look() {
    let (_own, mut host, mut app, dir, size) = demo();
    let api = app.0.jobs.api.clone();
    let mix = api.library.create("Late drive").unwrap();
    let save = |host: &Headless, name: &str| {
        image::RgbaImage::from_raw(size.0, size.1, host.pixels()).unwrap().save(dir.join(format!("{name}.png"))).unwrap()
    };
    host.step(&mut app, 0.02, &[E::Focus(true)]);
    until(&mut host, &mut app, "home", |d| d.pages.contains_key(&Route::home())).await;
    save(&host, "home-idle");

    app.0.go(Route::Search("tulus".into()));
    until(&mut host, &mut app, "search", |d| d.pages.contains_key(&d.route)).await;
    save(&host, "search");
    let Some(Page::Search(found)) = app.0.pages.get(&app.0.route).map(|p| (**p).clone()) else { panic!() };
    for t in found.tracks.iter().take(6) { api.library.add(&mix, t).unwrap(); api.library.like(t, true).unwrap() }
    app.0.reload(Route::library());

    // A month of listening for the Replay page.
    for (n, t) in found.tracks.iter().take(8).enumerate() {
        for i in 0..60 - n as u64 * 6 { api.library.replay.heard(t, 15_000, local_ms() - i % 9 * 3_600_000) }
    }
    app.0.start("Late drive", &mix, &found.tracks, 0);
    until(&mut host, &mut app, "playing", |d| d.audio.is_playing() && d.audio.position_ms > 500).await;
    app.0.v.pane = Pane::Queue;
    app.0.go(Route::item(&mix));
    until(&mut host, &mut app, "playlist", |d| d.pages.contains_key(&d.route)).await;
    save(&host, "playlist");
    app.0.reload(Route::item(LIKED));
    app.0.go(Route::item(LIKED));
    until(&mut host, &mut app, "liked", |d| d.pages.contains_key(&d.route)).await;
    save(&host, "liked");
    app.0.go(Route::library());
    until(&mut host, &mut app, "library", |d| d.pages.contains_key(&d.route)).await;
    save(&host, "library");
    app.0.v.pane = Pane::Lyrics;
    let artist = found.artists[0].uri.clone();
    app.0.go(Route::item(&artist));
    let words = Route::Lyrics(found.tracks[0].uri.clone());
    until(&mut host, &mut app, "artist", |d| d.pages.contains_key(&d.route) && d.pages.contains_key(&words)).await;
    save(&host, "artist");
    app.0.go(Route::item(&found.albums[0].uri));
    until(&mut host, &mut app, "album", |d| d.pages.contains_key(&d.route)).await;
    save(&host, "album");
    app.0.go(Route::New);
    app.0.v.pane = Pane::None;
    until(&mut host, &mut app, "new", |d| d.pages.contains_key(&d.route)).await;
    save(&host, "new");
    app.0.go(Route::Settings);
    until(&mut host, &mut app, "settings", |_| true).await;
    save(&host, "settings");
    app.0.expand_player();
    until(&mut host, &mut app, "stage", |d| d.audio.position_ms > 30_000).await;
    save(&host, "stage");
    // An English song, for the Indonesian lines below its words.
    let english = load_track(&api, "wavly:track:uLL2xTK35Qc").await.unwrap();
    let words = Route::Lyrics(english.uri.clone());
    app.0.start("English", "", &[english], 0);
    let translated = |d: &Desk| matches!(d.pages.get(&words).map(|p| &**p), Some(Page::Lyrics(l)) if l.lines.iter().any(|l| !l.translation.is_empty()));
    until(&mut host, &mut app, "translated", |d| translated(d) && d.audio.position_ms > 14_000).await;
    save(&host, "translated");
    // How the words move, a third of a second apart.
    for n in 0..6 {
        until(&mut host, &mut app, "words", |d| d.audio.position_ms > 22_300 + n * 330).await;
        save(&host, &format!("words-{n}"));
    }
    app.0.expand_player();
    app.0.go(Route::Replay(Period::Month));
    until(&mut host, &mut app, "replay", |d| d.pages.contains_key(&d.route)).await;
    save(&host, "replay");
    app.0.go(Route::home());
    for (id, name) in [(ThemeId::Dynamic, "dynamic"), (ThemeId::Obsidian, "obsidian"), (ThemeId::Vinyl, "vinyl"), (ThemeId::Pearl, "pearl")] {
        for solid in [false, true] {
            (app.0.extra.theme, app.0.extra.solid) = (id, solid);
            until(&mut host, &mut app, name, |_| true).await;
            save(&host, &format!("home-{name}-{}", if solid { "solid" } else { "glass" }));
        }
    }
}

/// Seconds of processor time this process took.
#[cfg(windows)]
fn busy() -> f64 {
    use windows::Win32::{Foundation::FILETIME, System::Threading::{GetCurrentProcess, GetProcessTimes}};
    let mut t = [FILETIME::default(); 4];
    let [a, b, c, d] = &mut t;
    // SAFETY: four places to write to.
    unsafe { GetProcessTimes(GetCurrentProcess(), a, b, c, d).unwrap() };
    [t[2], t[3]].iter().map(|t| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 1e7).sum()
}

/// The page of a party, on the server in WAVLY_PARTY_TEST, a video, and a cover that moves.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the network and a GPU"]
async fn parties_videos_and_moving_covers() {
    let (_own, mut host, mut app, dir, size) = demo();
    let api = app.0.jobs.api.clone();
    let save = |host: &Headless, name: &str| {
        image::RgbaImage::from_raw(size.0, size.1, host.pixels()).unwrap().save(dir.join(format!("{name}.png"))).unwrap()
    };
    host.step(&mut app, 0.02, &[E::Focus(true)]);
    app.0.player.set_volume(0.);
    until(&mut host, &mut app, "the last song", |d| d.audio.now_playing.is_some()).await;
    if let Ok(server) = std::env::var("WAVLY_PARTY_TEST") {
        (app.0.extra.party_name, app.0.extra.party_server) = ("Rani".into(), server.clone());
        app.0.go(Route::Party(String::new()));
        until(&mut host, &mut app, "party", |_| true).await;
        save(&host, "party-start");
        app.0.enter_party(None);
        until(&mut host, &mut app, "in a party", |d| d.player.party().with(|s| s.synced())).await;
        let guest = wavly_core::party::Party::default();
        let code = app.0.player.party().state().code.unwrap();
        guest.join(&server, &code, "Bima", None).await.unwrap();
        until(&mut host, &mut app, "a guest", |d| d.player.party().with(|s| s.members.len() == 2 && s.members.iter().all(|m| m.connected))).await;
        save(&host, "party");
        guest.leave().await;
        app.0.player.party().leave().await;
        app.0.go(Route::home())
    }
    let own = app.0.audio.now_playing.clone();
    // Real time, about as often as a window would draw. Returns the share of one core.
    async fn watch(host: &mut Headless, app: &mut Demo, secs: f64) -> f64 {
        let (start, cpu) = (Instant::now(), busy());
        while start.elapsed().as_secs_f64() < secs {
            let at = Instant::now();
            host.step(app, 0.0333, &[]);
            tokio::time::sleep(Duration::from_millis(33).saturating_sub(at.elapsed())).await
        }
        (busy() - cpu) / start.elapsed().as_secs_f64() * 100.
    }
    let video = load_track(&api, "wavly:track:dQw4w9WgXcQ").await.unwrap();
    assert!(video.album.is_none(), "{:?}", video.album);
    app.0.start("Video", "", &[video], 0);
    until(&mut host, &mut app, "video plays", |d| d.audio.is_playing() && d.audio.context_label == "Video").await;
    app.0.expand_player();
    until(&mut host, &mut app, "video", |d| d.v.screen.shows_video()).await;
    app.0.player.seek_ms(43_000);
    let cost = watch(&mut host, &mut app, 2.).await;
    save(&host, "video");
    println!("video {:?}: {cost:.0} % of a core with its controls", app.0.video_heights());
    println!("{:.0} % without", watch(&mut host, &mut app, 4.).await);
    save(&host, "video-calm");
    app.0.show_words();
    println!("{:.0} % next to the words", watch(&mut host, &mut app, 3.).await);
    save(&host, "video-words");
    app.0.expand_player();
    app.0.v.screen.picked = false;

    // One with an album whose cover moves on Apple Music, or the last one that was played.
    let song = own.filter(|t| t.album.is_some()).expect("a song with an album");
    println!("{} on {:?}", song.title, song.album.as_ref().map(|a| &a.name));
    app.0.start("Song", "", &[song], 0);
    app.0.extra.still_covers = true;
    until(&mut host, &mut app, "song", |d| d.audio.is_playing() && d.audio.position_ms > 500).await;
    println!("still cover: {:.0} % of a core", watch(&mut host, &mut app, 4.).await);
    app.0.extra.still_covers = false;
    until(&mut host, &mut app, "moving cover", |d| d.v.screen.moves()).await;
    println!("moving cover: {:.0} % of a core", watch(&mut host, &mut app, 5.).await);
    save(&host, "cover-1");
    watch(&mut host, &mut app, 1.5).await;
    save(&host, "cover-2")
}

/// Every page with and without a column next to it, on songs that are made up. Zoom is only another
/// size here: 1140x810 at 150 % is 760x540, the smallest window there is.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs a GPU"]
async fn pages_at_any_size() {
    let (_own, mut host, mut app, dir, size) = demo();
    let shot = |host: &mut Headless, app: &mut Demo, name: &str| {
        for _ in 0..24 { host.step(app, 0.03, &[]) }
        image::RgbaImage::from_raw(size.0, size.1, host.pixels()).unwrap().save(dir.join(format!("{}x{}-{name}.png", size.0, size.1))).unwrap()
    };
    let api = app.0.jobs.api.clone();
    let by = |name: &str| ArtistRef { uri: format!("wavly:artist:UC{}", name.len()), name: name.into() };
    let artists = [vec![by("Tulus")], vec![by("The Quiet Orchestra of the Northern Harbour"), by("Hindia")]];
    let songs: Vec<Track> = (0..14).map(|n| Track {
        uri: format!("wavly:track:song{n:07}"),
        title: ["Monokrom", "A title that is much longer than any column could ever be wide", "Hati-Hati di Jalan"][n % 3].into(),
        artists: artists[n % 2].clone(), artist_names: join_artists(&artists[n % 2]),
        album: Some(AlbumRef { uri: "wavly:album:MPREb_a".into(), name: "Songs from a rather small room".into() }),
        duration_ms: 214_000 + n as u64 * 1000, playable: true, explicit: n % 4 == 1, ..Default::default()
    }).collect();
    let mix = api.library.create("Late drive along the coast, with the windows down").unwrap();
    for (n, t) in songs.iter().enumerate() {
        api.library.add(&mix, t).unwrap();
        api.library.like(t, true).unwrap();
        for i in 0..20 - n as u64 { api.library.replay.heard(t, 15_000, local_ms() - i % 9 * 3_600_000) }
    }
    let card = |n: usize, kind: EntityKind| Card { uri: format!("wavly:x:{n}"), kind, title: songs[n].title.clone(), subtitle: "Playlist · Somebody".into(), art: Default::default(), color: None, round: kind == EntityKind::Artist, track: None };
    let cards = |kind: EntityKind| (0..9).map(|n| card(n, kind)).collect::<Vec<_>>();
    let words = |n: usize| lyrics::LyricLine { start_ms: n as u64 * 6000, words: songs[n % 3].title.clone(), translation: "Baris terjemahan".into(), ..Default::default() };
    let (album, artist, search, person) = (Route::item("wavly:album:MPREb_a"), Route::item("wavly:artist:UC5"), Route::Search("tulus".into()), Route::Profile("listener".into()));
    let pages = [
        (album.clone(), Page::Album(AlbumPage { uri: album.uri().into(), title: songs[1].title.clone(), artists: artists[1].clone(), tracks: songs.clone(), total_ms: 3_000_000, year: "2026".into(), ..Default::default() })),
        (artist.clone(), Page::Artist(ArtistPage { uri: artist.uri().into(), name: artists[1][0].name.clone(), monthly_listeners: 5_060_000, top_tracks: songs.clone(), albums: cards(EntityKind::Album), bio: songs[1].title.repeat(9), ..Default::default() })),
        (search.clone(), Page::Search(SearchData { query: "tulus".into(), tracks: songs.clone(), albums: cards(EntityKind::Album), artists: cards(EntityKind::Artist), playlists: cards(EntityKind::Playlist), ..Default::default() })),
        (Route::Files, Page::Files(songs.clone())),
        (person.clone(), Page::Profile(Box::new(wavly_core::account::ProfileView { profile: wavly_core::account::Profile { user_id: "u".into(), username: "listener".into(), display_name: "Rani".into(), bio: "Pop, indie, and too much coffee".into(), is_public: true, ..Default::default() }, own: true, followers: 1200, ..Default::default() }))),
        (Route::Lyrics(songs[1].uri.clone()), Page::Lyrics(lyrics::Lyrics { sync_type: "LINE_SYNCED".into(), lines: (0..30).map(words).collect(), ..Default::default() })),
    ];
    host.step(&mut app, 0.02, &[E::Focus(true)]);
    app.0.prefs.local_folders = vec!["D:\\Music\\A folder with quite a long name\\And another one inside".into()];
    app.0.player.send(PlayerCommand::Restore { label: "Late drive".into(), uri: mix.clone(), tracks: songs.clone(), index: 1, position_ms: 61_000, volume: 0. });
    until(&mut host, &mut app, "the song", |d| d.audio.now_playing.is_some()).await;
    for (r, p) in &pages { app.0.pages.insert(r.clone(), Arc::new(p.clone())); }
    let all = [("playlist", Route::item(&mix)), ("liked", Route::item(LIKED)), ("album", album), ("artist", artist), ("search", search), ("files", Route::Files), ("replay", Route::Replay(Period::Month)), ("library", Route::library()), ("party", Route::Party(String::new())), ("profile", person), ("door", Route::Profile(String::new())), ("downloads", Route::Downloads), ("settings", Route::Settings)];
    for (pane, column) in [(Pane::None, "alone"), (Pane::Queue, "column")] {
        app.0.v.pane = pane;
        app.0.extra.dock_hidden = pane == Pane::None;
        for (name, route) in &all {
            app.0.go(route.clone());
            for (r, p) in pages.iter().filter(|p| p.0 == *route) { app.0.pages.insert(r.clone(), Arc::new(p.clone())); }
            until(&mut host, &mut app, name, |d| d.pages.contains_key(route) || matches!(route, Route::Party(_) | Route::Profile(_) | Route::Downloads | Route::Settings)).await;
            shot(&mut host, &mut app, &format!("{name}-{column}"))
        }
        // The rest of the settings, a window at a time.
        for part in 1..7 {
            let events = [E::PointerMoved(vec2(size.0 as f32 * 0.4, size.1 as f32 * 0.5)), E::Scroll(vec2(0., 110. - size.1 as f32))];
            host.step(&mut app, 0.03, &events);
            shot(&mut host, &mut app, &format!("settings{part}-{column}"))
        }
        host.step(&mut app, 0.03, &[E::PointerLeft])
    }
    app.0.v.pane = Pane::Lyrics;
    // From a source with a long name, whose menu opens at the left end of the tools.
    let named = Page::Lyrics(lyrics::Lyrics { source: Some(lyrics::Source::ALL[3]), lines: vec![lyrics::LyricLine { words: "Monokrom".into(), ..Default::default() }], ..Default::default() });
    app.0.pages.insert(Route::Lyrics(songs[1].uri.clone()), Arc::new(named));
    shot(&mut host, &mut app, "lyrics-column");
    let at = vec2(size.0 as f32 - 180., 34. + 27.);
    for e in [E::PointerMoved(at), E::PointerDown, E::PointerUp, E::PointerLeft] { host.step(&mut app, 0.03, &[e]) }
    shot(&mut host, &mut app, "lyrics-sources-menu");
    host.ctx.close_popups();
    for (r, p) in &pages { app.0.pages.insert(r.clone(), Arc::new(p.clone())); }
    app.0.expand_player();
    for (mode, name) in [(stage::Mode::Lyrics, "words"), (stage::Mode::Queue, "queue"), (stage::Mode::Cover, "cover")] {
        app.0.v.stage.mode = mode;
        shot(&mut host, &mut app, &format!("full-{name}"))
    }
    app.0.expand_player();
    app.0.share_song(&songs[1]);
    shot(&mut host, &mut app, "share");
    app.0.v.share = None;
    app.0.v.lyric_sheet = true;
    shot(&mut host, &mut app, "sources");
    app.0.v.lyric_sheet = false;
    app.0.open_import();
    shot(&mut host, &mut app, "import")
}
