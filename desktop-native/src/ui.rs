use crate::audio::{AudioEngine, AudioStatus};
use crate::innertube;
use crate::lyrics;
use crate::models::{
    format_mm_ss, now_millis, HomeShelf, LocalPlaylist, LyricLine, MediaCommand, PersistedLibrary,
    RepeatMode, SupabaseSession, Track, APP_VERSION,
};
use crate::spotify;
use crate::storage;
use crate::supabase;
use crate::taskbar;
use base64::Engine;
use egui::{self, Color32, CornerRadius, FontId, Margin, RichText, Stroke, TextureHandle, Vec2};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

// ---- Obsidian & Sonic Glass Palette ----
const BG_CANVAS: Color32 = Color32::from_rgb(9, 9, 13);
const BG_SIDEBAR: Color32 = Color32::from_rgb(13, 13, 20);
const BG_CARD: Color32 = Color32::from_rgb(20, 20, 30);
const BG_CARD_HOVER: Color32 = Color32::from_rgb(28, 28, 42);
const BG_CAPSULE: Color32 = Color32::from_rgb(17, 17, 26);
const BORDER_GLASS: Color32 = Color32::from_rgb(38, 38, 54);
const ACCENT_ROSE: Color32 = Color32::from_rgb(250, 45, 85);
const ACCENT_ROSE_SOFT: Color32 = Color32::from_rgb(54, 18, 30);
const ACCENT_GREEN: Color32 = Color32::from_rgb(46, 213, 115);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(244, 244, 249);
const TEXT_SECONDARY: Color32 = Color32::from_rgb(154, 154, 178);
const TEXT_MUTED: Color32 = Color32::from_rgb(104, 104, 128);

const LOGO_PNG: &[u8] = include_bytes!("../icons/icon.png");
const MAX_CACHED_TEXTURES: usize = 48;

#[derive(Debug, Clone, PartialEq, Eq)]
enum NavView {
    Home,
    Search,
    Liked,
    History,
    Playlist(String),
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DockTab {
    Lyrics,
    Queue,
}

enum BgEvent {
    HomeLoaded(Result<Vec<HomeShelf>, String>),
    SearchLoaded { query: String, res: Result<Vec<Track>, String> },
    UpNextLoaded { for_vid: String, tracks: Vec<Track> },
    LyricsLoaded { for_vid: String, lines: Vec<LyricLine> },
    LyricsTranslated { for_vid: String, translated: Vec<Option<String>> },
    ArtworkDecoded { key: String, image: egui::ColorImage },
    GoogleAuthResult(Result<SupabaseSession, String>),
    CloudPullResult(Result<Option<PersistedLibrary>, String>),
    CloudPushResult(Result<(), String>),
    SpotifyImported(Result<spotify::ImportedSpotifyPlaylist, String>),
    UpdateChecked(Result<String, String>),
}

struct ArtworkCache {
    textures: HashMap<String, TextureHandle>,
    order: VecDeque<String>,
    inflight: HashSet<String>,
}

impl ArtworkCache {
    fn new() -> Self {
        Self {
            textures: HashMap::new(),
            order: VecDeque::new(),
            inflight: HashSet::new(),
        }
    }

    fn insert(&mut self, ctx: &egui::Context, key: String, img: egui::ColorImage) {
        self.inflight.remove(&key);
        if self.textures.contains_key(&key) {
            return;
        }
        while self.order.len() >= MAX_CACHED_TEXTURES {
            if let Some(old) = self.order.pop_front() {
                self.textures.remove(&old);
            }
        }
        let handle = ctx.load_texture(&key, img, egui::TextureOptions::LINEAR);
        self.order.push_back(key.clone());
        self.textures.insert(key, handle);
    }

    fn get_or_fetch(
        &mut self,
        key: &str,
        rt: &tokio::runtime::Handle,
        http: &reqwest::Client,
        tx: &Sender<BgEvent>,
        ctx: &egui::Context,
    ) -> Option<&TextureHandle> {
        if let Some(tex) = self.textures.get(key) {
            return Some(tex);
        }
        if key.is_empty() || self.inflight.contains(key) {
            return None;
        }
        self.inflight.insert(key.to_string());
        let key_owned = key.to_string();
        let http = http.clone();
        let tx = tx.clone();
        let ctx = ctx.clone();

        rt.spawn(async move {
            let bytes: Option<Vec<u8>> = if let Some(rest) = key_owned.strip_prefix("data:") {
                rest.split_once(",")
                    .and_then(|(_, b64)| base64::engine::general_purpose::STANDARD.decode(b64).ok())
            } else if key_owned.starts_with("http://") || key_owned.starts_with("https://") {
                match http.get(&key_owned).send().await {
                    Ok(r) if r.status().is_success() => r.bytes().await.ok().map(|b| b.to_vec()),
                    _ => None,
                }
            } else {
                None
            };

            if let Some(raw) = bytes {
                if let Ok(dyn_img) = image::load_from_memory(&raw) {
                    let small = dyn_img.thumbnail(160, 160).to_rgba8();
                    let size = [small.width() as usize, small.height() as usize];
                    let color_img = egui::ColorImage::from_rgba_unmultiplied(size, small.as_raw());
                    let _ = tx.send(BgEvent::ArtworkDecoded {
                        key: key_owned,
                        image: color_img,
                    });
                    ctx.request_repaint();
                }
            }
        });
        None
    }
}

struct PlaylistModalState {
    editing_id: Option<String>,
    name: String,
    description: String,
    cover_image: Option<String>,
    initial_track: Option<Track>,
}

pub struct WavlyApp {
    rt: tokio::runtime::Runtime,
    http: reqwest::Client,
    audio: AudioEngine,
    bg_tx: Sender<BgEvent>,
    bg_rx: Receiver<BgEvent>,
    media_rx: Receiver<MediaCommand>,
    logo_tex: Option<TextureHandle>,
    artwork: ArtworkCache,

    // Navigation & layout
    view: NavView,
    dock_open: bool,
    dock_tab: DockTab,

    // Content state
    home_shelves: Vec<HomeShelf>,
    home_loading: bool,
    home_error: Option<String>,
    search_input: String,
    search_query: String,
    search_results: Vec<Track>,
    search_loading: bool,

    // Player & Queue
    queue: Vec<Track>,
    queue_index: Option<usize>,
    shuffle: bool,
    repeat: RepeatMode,
    muted: bool,
    saved_volume: f32,
    seeking_pos: Option<f64>,
    last_window_title: String,

    // Lyrics
    lyrics_for_vid: Option<String>,
    lyrics: Vec<LyricLine>,
    lyrics_loading: bool,
    translate_id: bool,

    // Persistent library + Cloud Sync
    library: PersistedLibrary,
    session: Option<SupabaseSession>,
    auth_busy: bool,
    sync_status: Option<String>,
    pending_cloud_push_at: Option<Instant>,
    update_banner: Option<String>,

    // Modals & transient menus
    playlist_modal: Option<PlaylistModalState>,
    confirm_delete_playlist: Option<(String, String)>,
    add_to_playlist_track: Option<Track>,
    spotify_modal_open: bool,
    spotify_url_input: String,
    spotify_importing: bool,
    toast: Option<(String, Instant)>,
}

impl WavlyApp {
    pub fn new(ctx: egui::Context, hwnd: Option<isize>) -> Self {
        apply_obsidian_theme(&ctx);

        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("tokio runtime");

        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::limited(5))
            .timeout(Duration::from_secs(25))
            .pool_max_idle_per_host(6)
            .build()
            .expect("reqwest client");

        let (bg_tx, bg_rx) = mpsc::channel();
        let (media_tx, media_rx) = mpsc::channel();

        // Install Windows Taskbar hover media controls immediately on our native HWND.
        if let Some(h) = hwnd {
            taskbar::install_for_hwnd(h, media_tx);
        }

        let logo_tex = image::load_from_memory(LOGO_PNG).ok().map(|img| {
            let rgba = img.thumbnail(64, 64).to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            ctx.load_texture(
                "wavly_logo",
                egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()),
                egui::TextureOptions::LINEAR,
            )
        });

        let library = storage::load_library();
        let session = storage::load_session();

        let mut app = Self {
            rt,
            http,
            audio: AudioEngine::new(),
            bg_tx,
            bg_rx,
            media_rx,
            logo_tex,
            artwork: ArtworkCache::new(),
            view: NavView::Home,
            dock_open: true,
            dock_tab: DockTab::Lyrics,
            home_shelves: Vec::new(),
            home_loading: true,
            home_error: None,
            search_input: String::new(),
            search_query: String::new(),
            search_results: Vec::new(),
            search_loading: false,
            queue: Vec::new(),
            queue_index: None,
            shuffle: false,
            repeat: RepeatMode::Off,
            muted: false,
            saved_volume: 0.85,
            seeking_pos: None,
            last_window_title: String::new(),
            lyrics_for_vid: None,
            lyrics: Vec::new(),
            lyrics_loading: false,
            translate_id: false,
            library,
            session,
            auth_busy: false,
            sync_status: None,
            pending_cloud_push_at: None,
            update_banner: None,
            playlist_modal: None,
            confirm_delete_playlist: None,
            add_to_playlist_track: None,
            spotify_modal_open: false,
            spotify_url_input: String::new(),
            spotify_importing: false,
            toast: None,
        };

        app.load_home(&ctx);
        app.check_for_update(&ctx);
        if app.session.is_some() {
            app.trigger_cloud_pull(&ctx);
        }
        app
    }

    fn notify(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now() + Duration::from_secs(4)));
    }

    fn persist_library(&mut self) {
        storage::save_library(&self.library);
        if self.session.is_some() {
            // Debounce Supabase cloud sync by 1.2s so rapid likes/edits batch cleanly.
            self.pending_cloud_push_at = Some(Instant::now() + Duration::from_millis(1200));
        }
    }

    fn current_track(&self) -> Option<&Track> {
        self.queue_index.and_then(|i| self.queue.get(i))
    }

    fn is_liked(&self, video_id: &str) -> bool {
        self.library.liked.iter().any(|t| t.video_id == video_id)
    }

    fn toggle_like(&mut self, track: &Track) {
        if let Some(pos) = self
            .library
            .liked
            .iter()
            .position(|t| t.video_id == track.video_id)
        {
            self.library.liked.remove(pos);
            self.notify(format!("Removed \"{}\" from Liked Songs", track.title));
        } else {
            self.library.liked.insert(0, track.clone());
            self.notify(format!("Saved \"{}\" to Liked Songs", track.title));
        }
        self.persist_library();
    }

    fn record_play(&mut self, track: &Track) {
        self.library.history.retain(|t| t.video_id != track.video_id);
        self.library.history.insert(0, track.clone());
        self.library.history.truncate(100);
        self.persist_library();
    }

    fn play_track_in_list(&mut self, list: &[Track], index: usize, ctx: &egui::Context) {
        if list.is_empty() || index >= list.len() {
            return;
        }
        self.queue = list.to_vec();
        self.queue_index = Some(index);
        let track = self.queue[index].clone();
        self.start_current_track(track, ctx, list.len() == 1);
    }

    fn start_current_track(&mut self, track: Track, ctx: &egui::Context, fetch_radio: bool) {
        self.record_play(&track);
        self.audio.play_video(
            self.rt.handle(),
            self.http.clone(),
            track.video_id.clone(),
            track.duration_sec,
            ctx.clone(),
        );
        self.fetch_lyrics_for(&track, ctx);

        if fetch_radio || self.queue.len() <= 2 {
            let http = self.http.clone();
            let tx = self.bg_tx.clone();
            let vid = track.video_id.clone();
            let ctx = ctx.clone();
            self.rt.spawn(async move {
                let tracks = innertube::fetch_up_next(&http, &vid).await;
                let _ = tx.send(BgEvent::UpNextLoaded {
                    for_vid: vid,
                    tracks,
                });
                ctx.request_repaint();
            });
        }
    }

    fn fetch_lyrics_for(&mut self, track: &Track, ctx: &egui::Context) {
        self.lyrics_for_vid = Some(track.video_id.clone());
        self.lyrics.clear();
        self.lyrics_loading = true;
        let http = self.http.clone();
        let tx = self.bg_tx.clone();
        let vid = track.video_id.clone();
        let title = track.title.clone();
        let artist = track.artist_text();
        let dur = track.duration_sec;
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let lines = lyrics::fetch_lyrics(&http, &title, &artist, dur).await;
            let _ = tx.send(BgEvent::LyricsLoaded {
                for_vid: vid,
                lines,
            });
            ctx.request_repaint();
        });
    }

    fn trigger_translate_lyrics(&mut self, ctx: &egui::Context) {
        let Some(vid) = self.lyrics_for_vid.clone() else {
            return;
        };
        if self.lyrics.is_empty() {
            return;
        }
        let http = self.http.clone();
        let tx = self.bg_tx.clone();
        let lines = self.lyrics.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let translated = lyrics::translate_lines(&http, &lines, "id").await;
            let _ = tx.send(BgEvent::LyricsTranslated {
                for_vid: vid,
                translated,
            });
            ctx.request_repaint();
        });
    }

    fn next_track(&mut self, ctx: &egui::Context) {
        if self.queue.is_empty() {
            return;
        }
        let cur = self.queue_index.unwrap_or(0);
        if self.repeat == RepeatMode::One {
            let t = self.queue[cur].clone();
            self.start_current_track(t, ctx, false);
            return;
        }
        let next = if self.shuffle && self.queue.len() > 1 {
            let mut n = (rand::random::<usize>()) % self.queue.len();
            if n == cur {
                n = (cur + 1) % self.queue.len();
            }
            n
        } else if cur + 1 < self.queue.len() {
            cur + 1
        } else if self.repeat == RepeatMode::All {
            0
        } else {
            return;
        };
        self.queue_index = Some(next);
        let t = self.queue[next].clone();
        self.start_current_track(t, ctx, false);
    }

    fn prev_track(&mut self, ctx: &egui::Context) {
        if self.queue.is_empty() {
            return;
        }
        if self.audio.position_sec() > 3.5 {
            self.audio.seek(0.0);
            return;
        }
        let cur = self.queue_index.unwrap_or(0);
        let prev = if cur > 0 {
            cur - 1
        } else if self.repeat == RepeatMode::All {
            self.queue.len() - 1
        } else {
            0
        };
        self.queue_index = Some(prev);
        let t = self.queue[prev].clone();
        self.start_current_track(t, ctx, false);
    }

    fn toggle_play_pause(&mut self, ctx: &egui::Context) {
        match self.audio.status() {
            AudioStatus::Playing { .. } => self.audio.pause(),
            AudioStatus::Paused { .. } => self.audio.resume(),
            AudioStatus::Idle | AudioStatus::Ended(_) | AudioStatus::Error(_) => {
                if let Some(t) = self.current_track().cloned() {
                    self.start_current_track(t, ctx, false);
                }
            }
            AudioStatus::Loading(_) => {}
        }
    }

    fn load_home(&mut self, ctx: &egui::Context) {
        self.home_loading = true;
        self.home_error = None;
        let http = self.http.clone();
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let res = innertube::fetch_home_shelves(&http).await;
            let _ = tx.send(BgEvent::HomeLoaded(res));
            ctx.request_repaint();
        });
    }

    fn run_search(&mut self, ctx: &egui::Context) {
        let q = self.search_input.trim().to_string();
        if q.is_empty() {
            return;
        }
        self.view = NavView::Search;
        self.search_query = q.clone();
        self.search_loading = true;
        let http = self.http.clone();
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let res = innertube::search_songs(&http, &q).await;
            let _ = tx.send(BgEvent::SearchLoaded { query: q, res });
            ctx.request_repaint();
        });
    }

    fn start_google_sign_in(&mut self, ctx: &egui::Context) {
        if self.auth_busy {
            return;
        }
        self.auth_busy = true;
        self.sync_status = Some("Opening Google sign-in in your browser…".into());
        let http = self.http.clone();
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let res = supabase::sign_in_with_google(&http).await;
            let _ = tx.send(BgEvent::GoogleAuthResult(res));
            ctx.request_repaint();
        });
    }

    fn trigger_cloud_pull(&mut self, ctx: &egui::Context) {
        let Some(sess) = self.session.clone() else {
            return;
        };
        let http = self.http.clone();
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();
        self.sync_status = Some("Syncing with Wavly Cloud…".into());
        self.rt.spawn(async move {
            let fresh = match supabase::refresh_if_needed(&http, &sess).await {
                Ok(s) => {
                    storage::save_session(&s);
                    s
                }
                Err(e) => {
                    let _ = tx.send(BgEvent::CloudPullResult(Err(e)));
                    ctx.request_repaint();
                    return;
                }
            };
            let res = supabase::pull_library(&http, &fresh).await;
            let _ = tx.send(BgEvent::CloudPullResult(res));
            ctx.request_repaint();
        });
    }

    fn trigger_cloud_push(&mut self, ctx: &egui::Context) {
        let Some(sess) = self.session.clone() else {
            return;
        };
        let http = self.http.clone();
        let tx = self.bg_tx.clone();
        let lib = self.library.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let fresh = match supabase::refresh_if_needed(&http, &sess).await {
                Ok(s) => {
                    storage::save_session(&s);
                    s
                }
                Err(e) => {
                    let _ = tx.send(BgEvent::CloudPushResult(Err(e)));
                    ctx.request_repaint();
                    return;
                }
            };
            let res = supabase::push_library(&http, &fresh, &lib).await;
            let _ = tx.send(BgEvent::CloudPushResult(res));
            ctx.request_repaint();
        });
    }

    fn check_for_update(&mut self, ctx: &egui::Context) {
        let http = self.http.clone();
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let res = async {
                let r = http
                    .get("https://wavly-web.vercel.app/api/download?info=1")
                    .header("user-agent", format!("Wavly-Native-Rust/{APP_VERSION}"))
                    .send()
                    .await
                    .map_err(|e| e.to_string())?;
                let val: serde_json::Value = r.json().await.map_err(|e| e.to_string())?;
                let ver = val
                    .get("version")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                Ok(ver)
            }
            .await;
            let _ = tx.send(BgEvent::UpdateChecked(res));
            ctx.request_repaint();
        });
    }

    fn drain_events(&mut self, ctx: &egui::Context) {
        while let Ok(cmd) = self.media_rx.try_recv() {
            match cmd {
                MediaCommand::PlayPause => self.toggle_play_pause(ctx),
                MediaCommand::Next => self.next_track(ctx),
                MediaCommand::Previous => self.prev_track(ctx),
                MediaCommand::ToggleLike => {
                    if let Some(t) = self.current_track().cloned() {
                        self.toggle_like(&t);
                    }
                }
            }
        }

        while let Ok(ev) = self.bg_rx.try_recv() {
            match ev {
                BgEvent::HomeLoaded(Ok(shelves)) => {
                    self.home_shelves = shelves;
                    self.home_loading = false;
                    self.home_error = None;
                }
                BgEvent::HomeLoaded(Err(err)) => {
                    self.home_loading = false;
                    self.home_error = Some(err);
                }
                BgEvent::SearchLoaded { query, res } => {
                    if query == self.search_query {
                        self.search_loading = false;
                        if let Ok(tracks) = res {
                            self.search_results = tracks;
                        }
                    }
                }
                BgEvent::UpNextLoaded { for_vid, tracks } => {
                    if self.current_track().map(|t| t.video_id.as_str()) == Some(for_vid.as_str()) {
                        let existing: HashSet<String> =
                            self.queue.iter().map(|t| t.video_id.clone()).collect();
                        for t in tracks {
                            if !existing.contains(&t.video_id) {
                                self.queue.push(t);
                            }
                        }
                    }
                }
                BgEvent::LyricsLoaded { for_vid, lines } => {
                    if self.lyrics_for_vid.as_deref() == Some(for_vid.as_str()) {
                        self.lyrics = lines;
                        self.lyrics_loading = false;
                        if self.translate_id && !self.lyrics.is_empty() {
                            self.trigger_translate_lyrics(ctx);
                        }
                    }
                }
                BgEvent::LyricsTranslated {
                    for_vid,
                    translated,
                } => {
                    if self.lyrics_for_vid.as_deref() == Some(for_vid.as_str()) {
                        for (line, tr) in self.lyrics.iter_mut().zip(translated.into_iter()) {
                            line.translated = tr;
                        }
                    }
                }
                BgEvent::ArtworkDecoded { key, image } => {
                    self.artwork.insert(ctx, key, image);
                }
                BgEvent::GoogleAuthResult(Ok(sess)) => {
                    self.auth_busy = false;
                    storage::save_session(&sess);
                    self.notify(format!("Signed in as {}", sess.name));
                    self.session = Some(sess);
                    self.sync_status = Some("Connected · Syncing…".into());
                    self.trigger_cloud_pull(ctx);
                }
                BgEvent::GoogleAuthResult(Err(err)) => {
                    self.auth_busy = false;
                    self.sync_status = Some(format!("Sign-in failed: {err}"));
                }
                BgEvent::CloudPullResult(Ok(Some(remote))) => {
                    let merged = storage::merge_libraries(&remote, &self.library);
                    self.library = merged;
                    storage::save_library(&self.library);
                    self.sync_status = Some("Cloud synced ✓".into());
                    self.trigger_cloud_push(ctx);
                }
                BgEvent::CloudPullResult(Ok(None)) => {
                    self.sync_status = Some("Cloud synced ✓".into());
                    self.trigger_cloud_push(ctx);
                }
                BgEvent::CloudPullResult(Err(err)) => {
                    self.sync_status = Some(format!("Sync paused: {err}"));
                }
                BgEvent::CloudPushResult(Ok(())) => {
                    self.sync_status = Some("Cloud synced ✓".into());
                }
                BgEvent::CloudPushResult(Err(err)) => {
                    self.sync_status = Some(format!("Sync warning: {err}"));
                }
                BgEvent::SpotifyImported(Ok(imp)) => {
                    self.spotify_importing = false;
                    self.spotify_modal_open = false;
                    self.spotify_url_input.clear();
                    let now = now_millis();
                    let id = format!("pl-sp-{now:x}");
                    let count = imp.tracks.len();
                    let pl = LocalPlaylist {
                        id: id.clone(),
                        name: imp.title.clone(),
                        description: Some("Imported from Spotify".into()),
                        cover_image: imp.cover_image,
                        tracks: imp.tracks,
                        created_at: now,
                        updated_at: Some(now),
                    };
                    self.library.playlists.insert(0, pl);
                    self.persist_library();
                    self.view = NavView::Playlist(id);
                    self.notify(format!("Imported \"{}\" ({count} tracks)", imp.title));
                }
                BgEvent::SpotifyImported(Err(err)) => {
                    self.spotify_importing = false;
                    self.notify(err);
                }
                BgEvent::UpdateChecked(Ok(ver)) => {
                    if is_newer_semver(&ver, APP_VERSION) {
                        self.update_banner = Some(ver);
                    }
                }
                BgEvent::UpdateChecked(Err(_)) => {}
            }
        }

        // Auto-advance queue when current track ends naturally.
        if let AudioStatus::Ended(vid) = self.audio.status() {
            if self.current_track().map(|t| t.video_id.as_str()) == Some(vid.as_str()) {
                self.audio.stop();
                self.next_track(ctx);
            }
        }

        // Flush debounced Supabase cloud push when timer elapses.
        if let Some(at) = self.pending_cloud_push_at {
            if Instant::now() >= at {
                self.pending_cloud_push_at = None;
                self.trigger_cloud_push(ctx);
            }
        }

        // Clear expired toast
        if let Some((_, until)) = &self.toast {
            if Instant::now() >= *until {
                self.toast = None;
            }
        }

        // Sync window title & native Windows Taskbar hover buttons.
        let (has_track, playing, liked, next_title) = match self.current_track() {
            Some(t) => (
                true,
                self.audio.is_playing(),
                self.is_liked(&t.video_id),
                format!("{} — {} · Wavly", t.title, t.artist_text()),
            ),
            None => (
                false,
                false,
                false,
                "Wavly — Music, effortlessly fluid.".to_string(),
            ),
        };
        taskbar::update_controls(has_track, playing, liked);
        if next_title != self.last_window_title {
            self.last_window_title = next_title.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(next_title));
        }
    }

    fn draw_thumb(
        &mut self,
        ui: &mut egui::Ui,
        url: Option<&str>,
        size: Vec2,
        rounding: f32,
        ctx: &egui::Context,
    ) -> egui::Response {
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(rounding as u8), BG_CARD_HOVER);

        if let Some(u) = url {
            if let Some(tex) = self
                .artwork
                .get_or_fetch(u, self.rt.handle(), &self.http, &self.bg_tx, ctx)
            {
                let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                painter.image(tex.id(), rect, uv, Color32::WHITE);
            } else {
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "♪",
                    FontId::proportional((size.y * 0.36).max(14.0)),
                    TEXT_MUTED,
                );
            }
        } else {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "♪",
                FontId::proportional((size.y * 0.36).max(14.0)),
                TEXT_MUTED,
            );
        }
        painter.rect_stroke(
            rect,
            CornerRadius::same(rounding as u8),
            Stroke::new(0.75_f32, BORDER_GLASS),
            egui::StrokeKind::Inside,
        );
        response
    }

    fn draw_track_row(
        &mut self,
        ui: &mut egui::Ui,
        list: &[Track],
        idx: usize,
        playlist_remove_id: Option<&str>,
        ctx: &egui::Context,
    ) {
        let track = list[idx].clone();
        let is_current = self
            .current_track()
            .map(|c| c.video_id == track.video_id)
            .unwrap_or(false);
        let liked = self.is_liked(&track.video_id);

        let frame = egui::Frame::new()
            .fill(if is_current {
                ACCENT_ROSE_SOFT
            } else {
                Color32::TRANSPARENT
            })
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::symmetric(10, 6));

        let mut play_clicked = false;
        let mut like_clicked = false;
        let mut add_pl_clicked = false;
        let mut remove_clicked = false;

        frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                if self
                    .draw_thumb(
                        ui,
                        track.thumbnail.as_deref(),
                        Vec2::splat(44.0),
                        8.0,
                        ctx,
                    )
                    .clicked()
                {
                    play_clicked = true;
                }

                let avail_title = (ui.available_width() - 175.0).max(120.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(avail_title, 44.0),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        let title_color = if is_current { ACCENT_ROSE } else { TEXT_PRIMARY };
                        if ui
                            .add(
                                egui::Label::new(
                                    RichText::new(&track.title)
                                        .size(14.0)
                                        .strong()
                                        .color(title_color),
                                )
                                .truncate()
                                .sense(egui::Sense::click()),
                            )
                            .clicked()
                        {
                            play_clicked = true;
                        }
                        ui.add(
                            egui::Label::new(
                                RichText::new(track.artist_text())
                                    .size(12.0)
                                    .color(TEXT_SECONDARY),
                            )
                            .truncate(),
                        );
                    },
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if playlist_remove_id.is_some()
                        && ui
                            .small_button(RichText::new("✕").color(TEXT_MUTED))
                            .on_hover_text("Remove from playlist")
                            .clicked()
                    {
                        remove_clicked = true;
                    }
                    if ui
                        .small_button(RichText::new("+").color(TEXT_SECONDARY))
                        .on_hover_text("Add to playlist")
                        .clicked()
                    {
                        add_pl_clicked = true;
                    }
                    let heart = if liked {
                        RichText::new("♥").size(15.0).color(ACCENT_ROSE)
                    } else {
                        RichText::new("♡").size(15.0).color(TEXT_SECONDARY)
                    };
                    if ui
                        .add(egui::Button::new(heart).frame(false))
                        .on_hover_text(if liked { "Unlike" } else { "Like" })
                        .clicked()
                    {
                        like_clicked = true;
                    }
                    let dur = track.duration_label();
                    if !dur.is_empty() {
                        ui.label(RichText::new(dur).size(12.0).color(TEXT_MUTED));
                    }
                });
            });
        });

        if play_clicked {
            self.play_track_in_list(list, idx, ctx);
        }
        if like_clicked {
            self.toggle_like(&track);
        }
        if add_pl_clicked {
            self.add_to_playlist_track = Some(track);
        }
        if remove_clicked {
            if let Some(pl_id) = playlist_remove_id {
                if let Some(pl) = self.library.playlists.iter_mut().find(|p| p.id == pl_id) {
                    if let Some(pos) = pl
                        .tracks
                        .iter()
                        .position(|t| t.video_id == list[idx].video_id)
                    {
                        pl.tracks.remove(pos);
                        pl.updated_at = Some(now_millis());
                        self.persist_library();
                    }
                }
            }
        }
    }

    fn draw_sidebar(&mut self, root_ui: &mut egui::Ui, _ctx: &egui::Context) {
        egui::Panel::left("wavly_sidebar")
            .resizable(false)
            .exact_size(212.0)
            .frame(
                egui::Frame::new()
                    .fill(BG_SIDEBAR)
                    .inner_margin(Margin::symmetric(14, 16))
                    .stroke(Stroke::new(1.0_f32, BORDER_GLASS)),
            )
            .show_inside(root_ui, |ui| {
                // Brand header
                ui.horizontal(|ui| {
                    if let Some(tex) = &self.logo_tex {
                        ui.add(egui::Image::new((tex.id(), Vec2::splat(28.0))).corner_radius(6.0));
                    }
                    ui.label(
                        RichText::new("Wavly")
                            .size(20.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                });
                ui.add_space(18.0);

                // Core nav
                let nav_items = [
                    (NavView::Home, "⌂  Home"),
                    (NavView::Search, "⌕  Search"),
                    (
                        NavView::Liked,
                        "♥  Liked Songs",
                    ),
                    (NavView::History, "◷  Recently Played"),
                ];
                for (target, label) in nav_items {
                    let active = self.view == target;
                    let btn = egui::Button::new(
                        RichText::new(label)
                            .size(14.0)
                            .color(if active { Color32::WHITE } else { TEXT_SECONDARY }),
                    )
                    .fill(if active {
                        ACCENT_ROSE_SOFT
                    } else {
                        Color32::TRANSPARENT
                    })
                    .corner_radius(CornerRadius::same(9))
                    .min_size(Vec2::new(ui.available_width(), 34.0));
                    if ui.add(btn).clicked() {
                        self.view = target;
                    }
                    ui.add_space(2.0);
                }

                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("PLAYLISTS")
                            .size(11.0)
                            .strong()
                            .color(TEXT_MUTED),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .small_button(RichText::new("+").color(TEXT_PRIMARY))
                            .on_hover_text("Create custom playlist")
                            .clicked()
                        {
                            self.playlist_modal = Some(PlaylistModalState {
                                editing_id: None,
                                name: String::new(),
                                description: String::new(),
                                cover_image: None,
                                initial_track: None,
                            });
                        }
                        if ui
                            .small_button(RichText::new("↓").color(TEXT_SECONDARY))
                            .on_hover_text("Import public Spotify playlist")
                            .clicked()
                        {
                            self.spotify_modal_open = true;
                        }
                    });
                });
                ui.add_space(6.0);

                let playlists_snapshot: Vec<(String, String, usize)> = self
                    .library
                    .playlists
                    .iter()
                    .map(|p| (p.id.clone(), p.name.clone(), p.tracks.len()))
                    .collect();

                let list_h = (ui.available_height() - 92.0).max(80.0);
                egui::ScrollArea::vertical()
                    .max_height(list_h)
                    .show(ui, |ui| {
                        if playlists_snapshot.is_empty() {
                            ui.label(
                                RichText::new("No playlists yet")
                                    .size(12.0)
                                    .color(TEXT_MUTED),
                            );
                        }
                        for (id, name, count) in playlists_snapshot {
                            let target = NavView::Playlist(id);
                            let active = self.view == target;
                            let text = format!("{name} ({count})");
                            let btn = egui::Button::new(
                                RichText::new(text)
                                    .size(13.0)
                                    .color(if active { Color32::WHITE } else { TEXT_SECONDARY }),
                            )
                            .fill(if active {
                                ACCENT_ROSE_SOFT
                            } else {
                                Color32::TRANSPARENT
                            })
                            .corner_radius(CornerRadius::same(8))
                            .min_size(Vec2::new(ui.available_width(), 30.0));
                            if ui.add(btn).clicked() {
                                self.view = target;
                            }
                        }
                    });

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    let active = self.view == NavView::Settings;
                    let settings_btn = egui::Button::new(
                        RichText::new("⚙  Settings & Account")
                            .size(13.5)
                            .color(if active { Color32::WHITE } else { TEXT_SECONDARY }),
                    )
                    .fill(if active { ACCENT_ROSE_SOFT } else { BG_CARD })
                    .corner_radius(CornerRadius::same(9))
                    .min_size(Vec2::new(ui.available_width(), 36.0));
                    if ui.add(settings_btn).clicked() {
                        self.view = NavView::Settings;
                    }
                    ui.add_space(6.0);
                    let acct_label = match &self.session {
                        Some(s) => format!("● {}", s.name),
                        None => "○ Not signed in".to_string(),
                    };
                    let acct_color = if self.session.is_some() {
                        ACCENT_GREEN
                    } else {
                        TEXT_MUTED
                    };
                    ui.label(RichText::new(acct_label).size(11.5).color(acct_color));
                });
            });
    }

    fn draw_right_dock(&mut self, root_ui: &mut egui::Ui, ctx: &egui::Context) {
        if !self.dock_open {
            return;
        }
        egui::Panel::right("wavly_dock")
            .resizable(false)
            .exact_size(272.0)
            .frame(
                egui::Frame::new()
                    .fill(BG_SIDEBAR)
                    .inner_margin(Margin::symmetric(16, 16))
                    .stroke(Stroke::new(1.0_f32, BORDER_GLASS)),
            )
            .show_inside(root_ui, |ui| {
                ui.horizontal(|ui| {
                    let l_active = self.dock_tab == DockTab::Lyrics;
                    let q_active = self.dock_tab == DockTab::Queue;
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Lyrics")
                                    .size(13.0)
                                    .color(if l_active { Color32::WHITE } else { TEXT_SECONDARY }),
                            )
                            .fill(if l_active { ACCENT_ROSE_SOFT } else { BG_CARD })
                            .corner_radius(CornerRadius::same(8)),
                        )
                        .clicked()
                    {
                        self.dock_tab = DockTab::Lyrics;
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(format!("Up Next ({})", self.queue.len()))
                                    .size(13.0)
                                    .color(if q_active { Color32::WHITE } else { TEXT_SECONDARY }),
                            )
                            .fill(if q_active { ACCENT_ROSE_SOFT } else { BG_CARD })
                            .corner_radius(CornerRadius::same(8)),
                        )
                        .clicked()
                    {
                        self.dock_tab = DockTab::Queue;
                    }

                    if self.dock_tab == DockTab::Lyrics {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let tr_btn = egui::Button::new(
                                RichText::new("ID")
                                    .size(11.5)
                                    .color(if self.translate_id {
                                        Color32::WHITE
                                    } else {
                                        TEXT_SECONDARY
                                    }),
                            )
                            .fill(if self.translate_id {
                                ACCENT_ROSE
                            } else {
                                BG_CARD
                            })
                            .corner_radius(CornerRadius::same(7));
                            if ui
                                .add(tr_btn)
                                .on_hover_text("Translate lyrics to Indonesian")
                                .clicked()
                            {
                                self.translate_id = !self.translate_id;
                                if self.translate_id {
                                    self.trigger_translate_lyrics(ctx);
                                }
                            }
                        });
                    }
                });

                ui.add_space(14.0);

                if let Some(track) = self.current_track().cloned() {
                    let cover_w = ui.available_width().min(264.0);
                    self.draw_thumb(
                        ui,
                        track.thumbnail.as_deref(),
                        Vec2::splat(cover_w),
                        14.0,
                        ctx,
                    );
                    ui.add_space(10.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(&track.title)
                                .size(16.0)
                                .strong()
                                .color(TEXT_PRIMARY),
                        )
                        .truncate(),
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new(track.artist_text())
                                .size(13.0)
                                .color(TEXT_SECONDARY),
                        )
                        .truncate(),
                    );
                    ui.add_space(12.0);
                    ui.separator();
                    ui.add_space(8.0);
                }

                match self.dock_tab {
                    DockTab::Lyrics => {
                        if self.current_track().is_none() {
                            ui.label(
                                RichText::new("Play a track to see synced lyrics.")
                                    .size(13.0)
                                    .color(TEXT_MUTED),
                            );
                        } else if self.lyrics_loading {
                            ui.label(
                                RichText::new("Loading lyrics…")
                                    .size(13.0)
                                    .color(TEXT_MUTED),
                            );
                        } else if self.lyrics.is_empty() {
                            ui.label(
                                RichText::new("No lyrics available for this track.")
                                    .size(13.0)
                                    .color(TEXT_MUTED),
                            );
                        } else {
                            let pos = self.audio.position_sec();
                            let active_idx = self
                                .lyrics
                                .iter()
                                .rposition(|l| l.time_sec >= 0.0 && pos >= l.time_sec - 0.15);
                            let lines = self.lyrics.clone();
                            let show_tr = self.translate_id;
                            let mut seek_to: Option<f64> = None;

                            egui::ScrollArea::vertical().show(ui, |ui| {
                                for (i, line) in lines.iter().enumerate() {
                                    let is_active = active_idx == Some(i);
                                    let resp = ui.add(
                                        egui::Label::new(
                                            RichText::new(&line.text)
                                                .size(if is_active { 15.0 } else { 13.5 })
                                                .strong()
                                                .color(if is_active {
                                                    TEXT_PRIMARY
                                                } else {
                                                    TEXT_SECONDARY
                                                }),
                                        )
                                        .wrap()
                                        .sense(egui::Sense::click()),
                                    );
                                    if resp.clicked() && line.time_sec >= 0.0 {
                                        seek_to = Some(line.time_sec);
                                    }
                                    if show_tr {
                                        if let Some(tr) = &line.translated {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(tr)
                                                        .size(12.0)
                                                        .color(if is_active {
                                                            ACCENT_ROSE
                                                        } else {
                                                            TEXT_MUTED
                                                        }),
                                                )
                                                .wrap(),
                                            );
                                        }
                                    }
                                    ui.add_space(7.0);
                                }
                            });
                            if let Some(t) = seek_to {
                                self.audio.seek(t);
                            }
                        }
                    }
                    DockTab::Queue => {
                        let q_snap = self.queue.clone();
                        let cur_idx = self.queue_index;
                        let mut jump_to: Option<usize> = None;
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            if q_snap.is_empty() {
                                ui.label(
                                    RichText::new("Queue is empty.")
                                        .size(13.0)
                                        .color(TEXT_MUTED),
                                );
                            }
                            for (i, t) in q_snap.iter().enumerate() {
                                let is_cur = cur_idx == Some(i);
                                let resp = ui.add(
                                    egui::Button::new(
                                        RichText::new(format!("{} — {}", t.title, t.artist_text()))
                                            .size(12.5)
                                            .color(if is_cur { ACCENT_ROSE } else { TEXT_PRIMARY }),
                                    )
                                    .fill(if is_cur {
                                        ACCENT_ROSE_SOFT
                                    } else {
                                        Color32::TRANSPARENT
                                    })
                                    .corner_radius(CornerRadius::same(7))
                                    .min_size(Vec2::new(ui.available_width(), 30.0)),
                                );
                                if resp.clicked() {
                                    jump_to = Some(i);
                                }
                            }
                        });
                        if let Some(i) = jump_to {
                            self.queue_index = Some(i);
                            let t = self.queue[i].clone();
                            self.start_current_track(t, ctx, false);
                        }
                    }
                }
            });
    }

    fn draw_player_bar(&mut self, root_ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::Panel::bottom("wavly_player_bar")
            .exact_size(88.0)
            .frame(
                egui::Frame::new()
                    .fill(BG_CAPSULE)
                    .inner_margin(Margin::symmetric(18, 10))
                    .stroke(Stroke::new(1.0_f32, BORDER_GLASS)),
            )
            .show_inside(root_ui, |ui| {
                let status = self.audio.status();
                let is_playing = matches!(status, AudioStatus::Playing { .. });
                let is_loading = matches!(status, AudioStatus::Loading(_));
                let cur_track = self.current_track().cloned();
                let pos = self.seeking_pos.unwrap_or_else(|| self.audio.position_sec());
                let dur = self
                    .audio
                    .duration_sec()
                    .max(cur_track.as_ref().and_then(|t| t.duration_sec).unwrap_or(0.0));

                ui.columns(3, |cols| {
                    // Left: Track info + Heart
                    cols[0].horizontal_centered(|ui| {
                        if let Some(ref t) = cur_track {
                            self.draw_thumb(
                                ui,
                                t.thumbnail.as_deref(),
                                Vec2::splat(52.0),
                                9.0,
                                ctx,
                            );
                            ui.add_space(10.0);
                            ui.vertical(|ui| {
                                ui.add_space(6.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&t.title)
                                            .size(14.0)
                                            .strong()
                                            .color(TEXT_PRIMARY),
                                    )
                                    .truncate(),
                                );
                                if let AudioStatus::Error(ref err) = status {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(err).size(11.5).color(ACCENT_ROSE),
                                        )
                                        .truncate(),
                                    );
                                } else if is_loading {
                                    ui.label(
                                        RichText::new("Buffering native stream…")
                                            .size(12.0)
                                            .color(TEXT_MUTED),
                                    );
                                } else {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(t.artist_text())
                                                .size(12.0)
                                                .color(TEXT_SECONDARY),
                                        )
                                        .truncate(),
                                    );
                                }
                            });
                            let liked = self.is_liked(&t.video_id);
                            let heart = if liked {
                                RichText::new("♥").size(16.0).color(ACCENT_ROSE)
                            } else {
                                RichText::new("♡").size(16.0).color(TEXT_SECONDARY)
                            };
                            if ui.add(egui::Button::new(heart).frame(false)).clicked() {
                                self.toggle_like(t);
                            }
                        } else {
                            ui.label(
                                RichText::new("Ready to play · Pure Native Rust")
                                    .size(13.0)
                                    .color(TEXT_MUTED),
                            );
                        }
                    });

                    // Center: Transport buttons + Scrubber
                    cols[1].vertical_centered(|ui| {
                        ui.horizontal(|ui| {
                            let pad = ((ui.available_width() - 210.0) / 2.0).max(0.0);
                            ui.add_space(pad);

                            let shuf_col = if self.shuffle {
                                ACCENT_ROSE
                            } else {
                                TEXT_SECONDARY
                            };
                            if ui
                                .add(egui::Button::new(RichText::new("⇄").size(15.0).color(shuf_col)).frame(false))
                                .on_hover_text("Shuffle")
                                .clicked()
                            {
                                self.shuffle = !self.shuffle;
                            }
                            ui.add_space(8.0);
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("⏮").size(17.0).color(TEXT_PRIMARY))
                                        .frame(false),
                                )
                                .on_hover_text("Previous")
                                .clicked()
                            {
                                self.prev_track(ctx);
                            }
                            ui.add_space(8.0);
                            let pp_icon = if is_loading {
                                "…"
                            } else if is_playing {
                                "⏸"
                            } else {
                                "▶"
                            };
                            let pp_btn = egui::Button::new(
                                RichText::new(pp_icon).size(17.0).color(Color32::WHITE),
                            )
                            .fill(ACCENT_ROSE)
                            .corner_radius(CornerRadius::same(18))
                            .min_size(Vec2::splat(36.0));
                            if ui.add(pp_btn).clicked() {
                                self.toggle_play_pause(ctx);
                            }
                            ui.add_space(8.0);
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("⏭").size(17.0).color(TEXT_PRIMARY))
                                        .frame(false),
                                )
                                .on_hover_text("Next")
                                .clicked()
                            {
                                self.next_track(ctx);
                            }
                            ui.add_space(8.0);
                            let (rep_lbl, rep_col) = match self.repeat {
                                RepeatMode::Off => ("↻", TEXT_SECONDARY),
                                RepeatMode::All => ("↻", ACCENT_ROSE),
                                RepeatMode::One => ("↻¹", ACCENT_ROSE),
                            };
                            if ui
                                .add(egui::Button::new(RichText::new(rep_lbl).size(15.0).color(rep_col)).frame(false))
                                .on_hover_text("Repeat")
                                .clicked()
                            {
                                self.repeat = match self.repeat {
                                    RepeatMode::Off => RepeatMode::All,
                                    RepeatMode::All => RepeatMode::One,
                                    RepeatMode::One => RepeatMode::Off,
                                };
                            }
                        });

                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format_mm_ss(pos))
                                    .size(11.0)
                                    .color(TEXT_MUTED),
                            );
                            let max_d = dur.max(1.0);
                            let mut val = pos.clamp(0.0, max_d);
                            ui.spacing_mut().slider_width = (ui.available_width() - 48.0).max(80.0);
                            let resp = ui.add(
                                egui::Slider::new(&mut val, 0.0..=max_d)
                                    .show_value(false)
                                    .trailing_fill(true),
                            );
                            if resp.dragged() {
                                self.seeking_pos = Some(val);
                            } else if resp.drag_stopped() || resp.clicked() {
                                self.seeking_pos = None;
                                self.audio.seek(val);
                            }
                            ui.label(
                                RichText::new(format_mm_ss(dur))
                                    .size(11.0)
                                    .color(TEXT_MUTED),
                            );
                        });
                    });

                    // Right: Volume & Dock toggle
                    cols[2].with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let dock_btn = egui::Button::new(
                            RichText::new("▤")
                                .size(15.0)
                                .color(if self.dock_open { ACCENT_ROSE } else { TEXT_SECONDARY }),
                        )
                        .frame(false);
                        if ui
                            .add(dock_btn)
                            .on_hover_text("Toggle Lyrics & Queue dock")
                            .clicked()
                        {
                            self.dock_open = !self.dock_open;
                        }
                        ui.add_space(8.0);
                        let mut vol = if self.muted { 0.0 } else { self.audio.volume() };
                        ui.spacing_mut().slider_width = 92.0;
                        if ui
                            .add(
                                egui::Slider::new(&mut vol, 0.0..=1.0)
                                    .show_value(false)
                                    .trailing_fill(true),
                            )
                            .changed()
                        {
                            self.muted = vol <= 0.001;
                            if !self.muted {
                                self.saved_volume = vol;
                            }
                            self.audio.set_volume(vol);
                        }
                        let vol_icon = if self.muted || vol <= 0.01 { "🔇" } else { "🔊" };
                        if ui
                            .add(egui::Button::new(RichText::new(vol_icon).size(14.0).color(TEXT_SECONDARY)).frame(false))
                            .clicked()
                        {
                            if self.muted {
                                self.muted = false;
                                self.audio.set_volume(self.saved_volume.max(0.2));
                            } else {
                                self.muted = true;
                                self.audio.set_volume(0.0);
                            }
                        }
                    });
                });
            });
    }

    fn draw_topbar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            let search_w = (ui.available_width() - 220.0).clamp(220.0, 440.0);
            let resp = ui.add_sized(
                Vec2::new(search_w, 34.0),
                egui::TextEdit::singleline(&mut self.search_input)
                    .hint_text("Search songs, artists, albums… (Enter)")
                    .margin(Margin::symmetric(12, 7)),
            );
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.run_search(ctx);
            }
            if ui
                .add(
                    egui::Button::new(RichText::new("Search").size(13.0).color(Color32::WHITE))
                        .fill(BG_CARD_HOVER)
                        .corner_radius(CornerRadius::same(8))
                        .min_size(Vec2::new(68.0, 34.0)),
                )
                .clicked()
            {
                self.run_search(ctx);
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(ref sess) = self.session {
                    let chip = egui::Button::new(
                        RichText::new(format!("● {}", sess.name))
                            .size(12.5)
                            .color(TEXT_PRIMARY),
                    )
                    .fill(BG_CARD)
                    .stroke(Stroke::new(1.0_f32, BORDER_GLASS))
                    .corner_radius(CornerRadius::same(16))
                    .min_size(Vec2::new(0.0, 32.0));
                    if ui.add(chip).clicked() {
                        self.view = NavView::Settings;
                    }
                } else {
                    let btn = egui::Button::new(
                        RichText::new(if self.auth_busy {
                            "Signing in…"
                        } else {
                            "Sign in with Google"
                        })
                        .size(12.5)
                        .strong()
                        .color(Color32::WHITE),
                    )
                    .fill(ACCENT_ROSE)
                    .corner_radius(CornerRadius::same(16))
                    .min_size(Vec2::new(0.0, 32.0));
                    if ui.add_enabled(!self.auth_busy, btn).clicked() {
                        self.start_google_sign_in(ctx);
                    }
                }
            });
        });

        if let Some(ref new_ver) = self.update_banner.clone() {
            ui.add_space(8.0);
            egui::Frame::new()
                .fill(ACCENT_ROSE_SOFT)
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("Wavly v{new_ver} is available!"))
                                .size(13.0)
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Download Update").clicked() {
                                let _ = open::that("https://wavly-web.vercel.app/download");
                            }
                        });
                    });
                });
        }
    }

    fn draw_main_content(&mut self, root_ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG_CANVAS)
                    .inner_margin(Margin::symmetric(24, 18)),
            )
            .show_inside(root_ui, |ui| {
                self.draw_topbar(ui, ctx);
                ui.add_space(16.0);

                egui::ScrollArea::vertical().show(ui, |ui| match self.view.clone() {
                    NavView::Home => self.draw_home(ui, ctx),
                    NavView::Search => self.draw_search(ui, ctx),
                    NavView::Liked => self.draw_liked(ui, ctx),
                    NavView::History => self.draw_history(ui, ctx),
                    NavView::Playlist(id) => self.draw_playlist_detail(ui, &id, ctx),
                    NavView::Settings => self.draw_settings(ui, ctx),
                });
            });
    }

    fn draw_home(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Home").size(26.0).strong().color(TEXT_PRIMARY));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Refresh").clicked() {
                    self.load_home(ctx);
                }
            });
        });
        ui.add_space(12.0);

        if self.home_loading {
            ui.label(RichText::new("Loading your feed…").size(14.0).color(TEXT_MUTED));
            return;
        }
        if let Some(ref err) = self.home_error.clone() {
            ui.label(RichText::new(err).size(13.5).color(ACCENT_ROSE));
            if ui.button("Retry").clicked() {
                self.load_home(ctx);
            }
            return;
        }

        // Quick jump to Recently Played if user has listening history
        if !self.library.history.is_empty() {
            ui.label(
                RichText::new("Jump Back In")
                    .size(17.0)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.add_space(8.0);
            let recent: Vec<Track> = self.library.history.iter().take(6).cloned().collect();
            self.draw_card_row(ui, &recent, ctx);
            ui.add_space(18.0);
        }

        let shelves = self.home_shelves.clone();
        for shelf in shelves {
            ui.label(
                RichText::new(&shelf.title)
                    .size(17.0)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.add_space(8.0);
            self.draw_card_row(ui, &shelf.tracks, ctx);
            ui.add_space(20.0);
        }
    }

    fn draw_card_row(&mut self, ui: &mut egui::Ui, tracks: &[Track], ctx: &egui::Context) {
        let mut play_idx: Option<usize> = None;
        egui::ScrollArea::horizontal()
            .id_salt(tracks.first().map(|t| t.video_id.as_str()).unwrap_or("row"))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    for (idx, t) in tracks.iter().enumerate() {
                        let card = egui::Frame::new()
                            .fill(BG_CARD)
                            .corner_radius(CornerRadius::same(12))
                            .stroke(Stroke::new(1.0_f32, BORDER_GLASS))
                            .inner_margin(Margin::same(10));
                        card.show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(142.0);
                                if self
                                    .draw_thumb(
                                        ui,
                                        t.thumbnail.as_deref(),
                                        Vec2::splat(142.0),
                                        9.0,
                                        ctx,
                                    )
                                    .clicked()
                                {
                                    play_idx = Some(idx);
                                }
                                ui.add_space(8.0);
                                if ui
                                    .add(
                                        egui::Label::new(
                                            RichText::new(&t.title)
                                                .size(13.0)
                                                .strong()
                                                .color(TEXT_PRIMARY),
                                        )
                                        .truncate()
                                        .sense(egui::Sense::click()),
                                    )
                                    .clicked()
                                {
                                    play_idx = Some(idx);
                                }
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(t.artist_text())
                                            .size(11.5)
                                            .color(TEXT_SECONDARY),
                                    )
                                    .truncate(),
                                );
                            });
                        });
                    }
                });
            });
        if let Some(i) = play_idx {
            self.play_track_in_list(tracks, i, ctx);
        }
    }

    fn draw_search(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.label(
            RichText::new(if self.search_query.is_empty() {
                "Search".to_string()
            } else {
                format!("Results for \"{}\"", self.search_query)
            })
            .size(24.0)
            .strong()
            .color(TEXT_PRIMARY),
        );
        ui.add_space(12.0);

        if self.search_loading {
            ui.label(RichText::new("Searching catalog…").size(14.0).color(TEXT_MUTED));
            return;
        }
        if self.search_results.is_empty() {
            ui.label(
                RichText::new("Type a song or artist above and press Enter.")
                    .size(14.0)
                    .color(TEXT_MUTED),
            );
            return;
        }
        let list = self.search_results.clone();
        for i in 0..list.len() {
            self.draw_track_row(ui, &list, i, None, ctx);
        }
    }

    fn draw_liked(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("Liked Songs ({})", self.library.liked.len()))
                    .size(24.0)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            if !self.library.liked.is_empty() {
                ui.add_space(12.0);
                if ui
                    .add(
                        egui::Button::new(RichText::new("▶ Play All").color(Color32::WHITE))
                            .fill(ACCENT_ROSE)
                            .corner_radius(CornerRadius::same(16)),
                    )
                    .clicked()
                {
                    let all = self.library.liked.clone();
                    self.play_track_in_list(&all, 0, ctx);
                }
            }
        });
        ui.add_space(12.0);
        if self.library.liked.is_empty() {
            ui.label(
                RichText::new("Songs you like appear here and sync automatically to your Wavly account.")
                    .size(13.5)
                    .color(TEXT_MUTED),
            );
            return;
        }
        let list = self.library.liked.clone();
        for i in 0..list.len() {
            self.draw_track_row(ui, &list, i, None, ctx);
        }
    }

    fn draw_history(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("Recently Played ({})", self.library.history.len()))
                    .size(24.0)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !self.library.history.is_empty() && ui.small_button("Clear History").clicked() {
                    self.library.history.clear();
                    self.persist_library();
                }
            });
        });
        ui.add_space(12.0);
        if self.library.history.is_empty() {
            ui.label(
                RichText::new("Your listening history is saved permanently on this device and synced to Wavly Cloud.")
                    .size(13.5)
                    .color(TEXT_MUTED),
            );
            return;
        }
        let list = self.library.history.clone();
        for i in 0..list.len() {
            self.draw_track_row(ui, &list, i, None, ctx);
        }
    }

    fn draw_playlist_detail(&mut self, ui: &mut egui::Ui, pl_id: &str, ctx: &egui::Context) {
        let Some(pl) = self.library.playlists.iter().find(|p| p.id == pl_id).cloned() else {
            self.view = NavView::Home;
            return;
        };

        let cover = pl
            .cover_image
            .as_deref()
            .or_else(|| pl.tracks.first().and_then(|t| t.thumbnail.as_deref()));

        ui.horizontal(|ui| {
            self.draw_thumb(ui, cover, Vec2::splat(132.0), 14.0, ctx);
            ui.add_space(16.0);
            ui.vertical(|ui| {
                ui.label(RichText::new("PLAYLIST").size(11.0).strong().color(TEXT_MUTED));
                ui.label(RichText::new(&pl.name).size(26.0).strong().color(TEXT_PRIMARY));
                if let Some(ref desc) = pl.description {
                    if !desc.is_empty() {
                        ui.label(RichText::new(desc).size(13.0).color(TEXT_SECONDARY));
                    }
                }
                ui.label(
                    RichText::new(format!("{} tracks", pl.tracks.len()))
                        .size(12.5)
                        .color(TEXT_MUTED),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if !pl.tracks.is_empty()
                        && ui
                            .add(
                                egui::Button::new(RichText::new("▶ Play").color(Color32::WHITE))
                                    .fill(ACCENT_ROSE)
                                    .corner_radius(CornerRadius::same(16)),
                            )
                            .clicked()
                    {
                        self.play_track_in_list(&pl.tracks, 0, ctx);
                    }
                    if ui.button("Edit Playlist").clicked() {
                        self.playlist_modal = Some(PlaylistModalState {
                            editing_id: Some(pl.id.clone()),
                            name: pl.name.clone(),
                            description: pl.description.clone().unwrap_or_default(),
                            cover_image: pl.cover_image.clone(),
                            initial_track: None,
                        });
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Delete").color(ACCENT_ROSE))
                                .fill(BG_CARD),
                        )
                        .clicked()
                    {
                        self.confirm_delete_playlist = Some((pl.id.clone(), pl.name.clone()));
                    }
                });
            });
        });

        ui.add_space(18.0);
        if pl.tracks.is_empty() {
            ui.label(
                RichText::new("This playlist is empty. Click \"+\" on any song to add it here.")
                    .size(13.5)
                    .color(TEXT_MUTED),
            );
            return;
        }
        for i in 0..pl.tracks.len() {
            self.draw_track_row(ui, &pl.tracks, i, Some(&pl.id), ctx);
        }
    }

    fn draw_settings(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.label(RichText::new("Settings").size(26.0).strong().color(TEXT_PRIMARY));
        ui.add_space(16.0);

        // Wavly Google Cloud Sync Account Card
        egui::Frame::new()
            .fill(BG_CARD)
            .corner_radius(CornerRadius::same(14))
            .stroke(Stroke::new(1.0_f32, BORDER_GLASS))
            .inner_margin(Margin::same(18))
            .show(ui, |ui| {
                ui.label(
                    RichText::new("WAVLY ACCOUNT · GOOGLE CLOUD SYNC")
                        .size(11.0)
                        .strong()
                        .color(TEXT_MUTED),
                );
                ui.add_space(10.0);
                if let Some(sess) = self.session.clone() {
                    ui.horizontal(|ui| {
                        self.draw_thumb(
                            ui,
                            sess.avatar_url.as_deref(),
                            Vec2::splat(48.0),
                            24.0,
                            ctx,
                        );
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(&sess.name)
                                    .size(16.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new(&sess.email)
                                    .size(12.5)
                                    .color(TEXT_SECONDARY),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Sign out").clicked() {
                                storage::clear_session();
                                self.session = None;
                                self.sync_status = None;
                                self.notify("Signed out");
                            }
                            if ui.button("Sync Now").clicked() {
                                self.trigger_cloud_pull(ctx);
                            }
                        });
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("Sync across Android, Windows & Web")
                                    .size(15.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new(
                                    "Sign in via your browser's saved Google account to back up and sync playlists, liked songs, and history.",
                                )
                                .size(12.5)
                                .color(TEXT_SECONDARY),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let btn = egui::Button::new(
                                RichText::new(if self.auth_busy {
                                    "Waiting for browser…"
                                } else {
                                    "Sign in with Google"
                                })
                                .strong()
                                .color(Color32::WHITE),
                            )
                            .fill(ACCENT_ROSE)
                            .corner_radius(CornerRadius::same(16))
                            .min_size(Vec2::new(150.0, 36.0));
                            if ui.add_enabled(!self.auth_busy, btn).clicked() {
                                self.start_google_sign_in(ctx);
                            }
                        });
                    });
                }
                if let Some(ref st) = self.sync_status {
                    ui.add_space(8.0);
                    ui.label(RichText::new(st).size(12.0).color(ACCENT_GREEN));
                }
            });

        ui.add_space(14.0);

        // Engine & Performance Info Card
        egui::Frame::new()
            .fill(BG_CARD)
            .corner_radius(CornerRadius::same(14))
            .stroke(Stroke::new(1.0_f32, BORDER_GLASS))
            .inner_margin(Margin::same(18))
            .show(ui, |ui| {
                ui.label(
                    RichText::new("NATIVE RUST ENGINE")
                        .size(11.0)
                        .strong()
                        .color(TEXT_MUTED),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new(format!("Wavly Desktop v{APP_VERSION} — Pure Native Rust"))
                        .size(15.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.label(
                    RichText::new("Single-process native GPU UI + native Symphonia/Rodio audio · Zero WebView2 · Zero Electron")
                        .size(12.5)
                        .color(TEXT_SECONDARY),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new(format!(
                        "Library: {} liked · {} history · {} playlists (saved permanently in %APPDATA%\\Wavly\\library.json)",
                        self.library.liked.len(),
                        self.library.history.len(),
                        self.library.playlists.len()
                    ))
                    .size(12.0)
                    .color(TEXT_MUTED),
                );
                ui.add_space(10.0);
                if ui.button("Check for Updates").clicked() {
                    self.check_for_update(ctx);
                    self.notify("Checking latest Wavly release…");
                }
            });
    }

    fn draw_modals(&mut self, ctx: &egui::Context) {
        // Create / Edit Playlist modal (supports custom name, description, & cover image!)
        if let Some(mut modal) = self.playlist_modal.take() {
            let mut keep_open = true;
            let mut save_now = false;
            egui::Window::new(if modal.editing_id.is_some() {
                "Edit Playlist"
            } else {
                "New Playlist"
            })
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(360.0);
                ui.label(RichText::new("Playlist Name").size(12.5).color(TEXT_SECONDARY));
                ui.text_edit_singleline(&mut modal.name);
                ui.add_space(8.0);
                ui.label(RichText::new("Description (optional)").size(12.5).color(TEXT_SECONDARY));
                ui.text_edit_singleline(&mut modal.description);
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button("Choose Cover Image…").clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
                            .pick_file()
                        {
                            if let Ok(img) = image::open(&path) {
                                let resized = img.thumbnail(300, 300).to_rgb8();
                                let mut buf = std::io::Cursor::new(Vec::new());
                                if image::DynamicImage::ImageRgb8(resized)
                                    .write_to(&mut buf, image::ImageFormat::Jpeg)
                                    .is_ok()
                                {
                                    let b64 = base64::engine::general_purpose::STANDARD
                                        .encode(buf.into_inner());
                                    modal.cover_image = Some(format!("data:image/jpeg;base64,{b64}"));
                                }
                            }
                        }
                    }
                    if modal.cover_image.is_some() && ui.small_button("Remove Cover").clicked() {
                        modal.cover_image = None;
                    }
                });
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        keep_open = false;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let save_btn = egui::Button::new(
                            RichText::new("Save").strong().color(Color32::WHITE),
                        )
                        .fill(ACCENT_ROSE);
                        if ui.add_enabled(!modal.name.trim().is_empty(), save_btn).clicked() {
                            save_now = true;
                            keep_open = false;
                        }
                    });
                });
            });

            if save_now {
                let now = now_millis();
                let clean_name = modal.name.trim().to_string();
                let clean_desc = modal.description.trim().to_string();
                let desc_opt = if clean_desc.is_empty() {
                    None
                } else {
                    Some(clean_desc)
                };
                if let Some(edit_id) = modal.editing_id {
                    if let Some(pl) = self.library.playlists.iter_mut().find(|p| p.id == edit_id) {
                        pl.name = clean_name;
                        pl.description = desc_opt;
                        pl.cover_image = modal.cover_image;
                        pl.updated_at = Some(now);
                    }
                } else {
                    let id = format!("pl-{now:x}");
                    let pl = LocalPlaylist {
                        id: id.clone(),
                        name: clean_name,
                        description: desc_opt,
                        cover_image: modal.cover_image,
                        tracks: modal.initial_track.into_iter().collect(),
                        created_at: now,
                        updated_at: Some(now),
                    };
                    self.library.playlists.insert(0, pl);
                    self.view = NavView::Playlist(id);
                }
                self.persist_library();
            } else if keep_open {
                self.playlist_modal = Some(modal);
            }
        }

        // Confirm delete playlist dialog
        if let Some((del_id, del_name)) = self.confirm_delete_playlist.clone() {
            egui::Window::new("Delete Playlist?")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(format!("Delete \"{del_name}\"? This cannot be undone."));
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() {
                            self.confirm_delete_playlist = None;
                        }
                        if ui
                            .add(
                                egui::Button::new(RichText::new("Delete").color(Color32::WHITE))
                                    .fill(ACCENT_ROSE),
                            )
                            .clicked()
                        {
                            self.library.playlists.retain(|p| p.id != del_id);
                            self.persist_library();
                            if self.view == NavView::Playlist(del_id) {
                                self.view = NavView::Home;
                            }
                            self.confirm_delete_playlist = None;
                            self.notify(format!("Deleted \"{del_name}\""));
                        }
                    });
                });
        }

        // Add track to playlist picker
        if let Some(track) = self.add_to_playlist_track.clone() {
            egui::Window::new("Add to Playlist")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(300.0);
                    ui.label(
                        RichText::new(&track.title)
                            .size(13.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.add_space(8.0);
                    let pls: Vec<(String, String)> = self
                        .library
                        .playlists
                        .iter()
                        .map(|p| (p.id.clone(), p.name.clone()))
                        .collect();
                    for (pid, pname) in pls {
                        if ui.button(&pname).clicked() {
                            if let Some(pl) =
                                self.library.playlists.iter_mut().find(|p| p.id == pid)
                            {
                                if !pl.tracks.iter().any(|t| t.video_id == track.video_id) {
                                    pl.tracks.push(track.clone());
                                    pl.updated_at = Some(now_millis());
                                    self.persist_library();
                                    self.notify(format!("Added to \"{pname}\""));
                                } else {
                                    self.notify(format!("Already in \"{pname}\""));
                                }
                            }
                            self.add_to_playlist_track = None;
                        }
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("+ New Playlist").clicked() {
                            self.add_to_playlist_track = None;
                            self.playlist_modal = Some(PlaylistModalState {
                                editing_id: None,
                                name: String::new(),
                                description: String::new(),
                                cover_image: None,
                                initial_track: Some(track.clone()),
                            });
                        }
                        if ui.button("Close").clicked() {
                            self.add_to_playlist_track = None;
                        }
                    });
                });
        }

        // Spotify public playlist import modal
        if self.spotify_modal_open {
            egui::Window::new("Import Spotify Playlist")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(380.0);
                    ui.label(
                        RichText::new("Paste any public Spotify playlist URL:")
                            .size(13.0)
                            .color(TEXT_SECONDARY),
                    );
                    ui.add_space(6.0);
                    ui.add_sized(
                        Vec2::new(360.0, 32.0),
                        egui::TextEdit::singleline(&mut self.spotify_url_input)
                            .hint_text("https://open.spotify.com/playlist/..."),
                    );
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(!self.spotify_importing, egui::Button::new("Cancel"))
                            .clicked()
                        {
                            self.spotify_modal_open = false;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let btn = egui::Button::new(
                                RichText::new(if self.spotify_importing {
                                    "Importing…"
                                } else {
                                    "Import"
                                })
                                .color(Color32::WHITE),
                            )
                            .fill(ACCENT_ROSE);
                            if ui
                                .add_enabled(
                                    !self.spotify_importing
                                        && !self.spotify_url_input.trim().is_empty(),
                                    btn,
                                )
                                .clicked()
                            {
                                self.spotify_importing = true;
                                let http = self.http.clone();
                                let tx = self.bg_tx.clone();
                                let raw = self.spotify_url_input.clone();
                                let ctx = ctx.clone();
                                self.rt.spawn(async move {
                                    let res = spotify::import_spotify_playlist(&http, &raw).await;
                                    let _ = tx.send(BgEvent::SpotifyImported(res));
                                    ctx.request_repaint();
                                });
                            }
                        });
                    });
                });
        }

        // Toast overlay
        if let Some((ref msg, _)) = self.toast {
            egui::Area::new(egui::Id::new("wavly_toast"))
                .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -104.0))
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(BG_CARD_HOVER)
                        .stroke(Stroke::new(1.0_f32, BORDER_GLASS))
                        .corner_radius(CornerRadius::same(18))
                        .inner_margin(Margin::symmetric(16, 8))
                        .show(ui, |ui| {
                            ui.label(RichText::new(msg).size(12.5).color(TEXT_PRIMARY));
                        });
                });
        }
    }
}

impl WavlyApp {
    pub fn background_tick(&mut self, ctx: &egui::Context) {
        self.drain_events(ctx);
    }

    pub fn update(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.drain_events(&ctx);

        // Global keyboard shortcuts when no text box has focus.
        if !ctx.egui_wants_keyboard_input() {
            if ctx.input(|i| i.key_pressed(egui::Key::Space)) {
                self.toggle_play_pause(&ctx);
            }
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                let p = self.audio.position_sec();
                self.audio.seek(p + 5.0);
            }
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                let p = self.audio.position_sec();
                self.audio.seek((p - 5.0).max(0.0));
            }
        }

        self.draw_player_bar(ui, &ctx);
        self.draw_sidebar(ui, &ctx);
        self.draw_right_dock(ui, &ctx);
        self.draw_main_content(ui, &ctx);
        self.draw_modals(&ctx);

        // Ultra-low CPU scheduling: tick at ~4 Hz only when actively playing or loading; sleep at 0% CPU when idle!
        if self.audio.is_playing()
            || matches!(self.audio.status(), AudioStatus::Loading(_))
            || self.pending_cloud_push_at.is_some()
            || self.toast.is_some()
        {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    pub fn on_exit(&mut self) {
        self.audio.stop();
        storage::save_library(&self.library);
    }
}

fn parse_semver_tuple(v: &str) -> Option<(u32, u32, u32)> {
    let trimmed = v.trim().trim_start_matches('v').split('-').next()?;
    let mut parts = trimmed.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

fn is_newer_semver(candidate: &str, current: &str) -> bool {
    match (parse_semver_tuple(candidate), parse_semver_tuple(current)) {
        (Some(c), Some(cur)) => c > cur,
        _ => false,
    }
}

fn apply_obsidian_theme(ctx: &egui::Context) {
    #[cfg(windows)]
    {
        let mut fonts = egui::FontDefinitions::default();
        let win_dir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".to_string());
        let segoe_path = std::path::Path::new(&win_dir).join("Fonts\\segoeui.ttf");
        let sym_path = std::path::Path::new(&win_dir).join("Fonts\\seguisym.ttf");

        let mut loaded_any = false;
        if let Ok(bytes) = std::fs::read(&segoe_path) {
            fonts.font_data.insert(
                "segoe_ui".to_owned(),
                std::sync::Arc::new(egui::FontData::from_owned(bytes)),
            );
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "segoe_ui".to_owned());
            loaded_any = true;
        }
        if let Ok(bytes) = std::fs::read(&sym_path) {
            fonts.font_data.insert(
                "segoe_sym".to_owned(),
                std::sync::Arc::new(egui::FontData::from_owned(bytes)),
            );
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .push("segoe_sym".to_owned());
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .push("segoe_sym".to_owned());
            loaded_any = true;
        }
        if loaded_any {
            ctx.set_fonts(fonts);
        }
    }

    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG_CANVAS;
    visuals.window_fill = BG_CARD;
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER_GLASS);
    visuals.window_corner_radius = CornerRadius::same(14);
    visuals.extreme_bg_color = Color32::from_rgb(15, 15, 22);
    visuals.selection.bg_fill = ACCENT_ROSE;
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_ROSE);
    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.bg_fill = BG_CARD;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);
    visuals.widgets.hovered.bg_fill = BG_CARD_HOVER;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);
    visuals.widgets.active.bg_fill = ACCENT_ROSE;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    ctx.set_visuals(visuals);
}
