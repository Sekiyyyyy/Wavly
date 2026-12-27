#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod accounts;
#[cfg(windows)]
mod autostart;
mod browser;
mod chrome;
mod css;
mod debug_info;
mod equalizer;
mod frame;
mod importer;
mod i18n;
mod instance;
mod media;
mod mini;
mod model;
mod stage;
mod sung;
#[cfg(windows)]
mod taskbar;
mod theme;
mod together;
mod verse;
use rust_glass::winit::window::{Fullscreen, Window};
mod changes;
mod library;
mod lyric_sources;
mod menus;
mod native;
mod offline;
mod pages;
mod playback;
mod screen;
mod session;
mod share;
#[cfg(windows)]
mod setup;
mod shell;
#[cfg(test)]
mod shots;
mod tray;
mod ui_kit;
mod updater;
mod wave;
mod worker;

use i18n::{format_count, format_duration_long, tf, tr};
use model::*;
use rust_glass::{context::HostCommand, input::Key, prelude::*};
use wavly_core::{
    catalog::*,
    discord,
    downloads::{OfflineManifest, OfflinePlaylist},
    local_files, lyrics, stream,
    user_data::{self, local_ms, Preferences},
    ApiClient, AudioCache, CoreError,
};
use wavly_player::{Player, PlayerCommand, PlayerState, RepeatMode, EQ_BANDS, EQ_MAX_DB};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{atomic::{AtomicBool, Ordering}, mpsc, Arc},
    time::{Duration, Instant},
};
use ui_kit::*;
use worker::{DownloadOutcome, Event, Jobs};

struct Wavly {
    #[cfg(windows)]
    start_minimized: bool,
    window: Option<Arc<Window>>,
    desk: Option<Desk>,
    glow: Option<ImageId>,
    css: css::CssWatcher,
    /// See [`display_scale`]. `None` until there was a monitor to measure.
    display: Option<f32>,
    mini: mini::MiniWindow,
}
/// The smallest window the layout is made for, in points.
const MIN_SIZE: (f32, f32) = (760., 540.);
/// The interface at 100 %, compared to the points its layout is counted in.
const USUAL: f32 = 1.;
/// How much larger that is on a monitor with `points` along its short side. Monitors grow with
/// their resolution, but only about half as fast: 1.15 for QHD and 1.41 for 4K without scaling.
/// A Full HD laptop at 150 % has 720 points left, where the full size would crowd the page.
fn display_scale(points: f32) -> f32 {
    if points <= 0. { 1. } else { (points / 1080.).sqrt().clamp(0.9, 1.5) }
}
impl Wavly {
    /// Measures the monitor of the window. Returns whether that changes how large things are.
    fn measure_display(&mut self) -> bool {
        let Some(w) = &self.window else { return false };
        // Wayland tells which monitor a window is on once it is there, so the first look guesses.
        let guess = cfg!(target_os = "linux") && self.display.is_none();
        let monitor = w.current_monitor().or_else(|| guess.then(|| w.available_monitors().next())?);
        // On Windows winit panics when asked for the size of a monitor that was just unplugged.
        let Some(m) = monitor.filter(|m| !cfg!(windows) || m.refresh_rate_millihertz().is_some()) else { return false };
        let size = m.size();
        let display = display_scale(size.width.min(size.height) as f32 / w.scale_factor() as f32);
        self.display.replace(display) != Some(display)
    }
    fn sync_tray_visibility(&self) {
        tray::set_visible(self.window.as_ref().is_some_and(|w| {
            w.is_visible() != Some(false) && w.is_minimized() != Some(true)
        }));
    }
    fn pump_tray(&mut self, ctx: &mut Context) {
        let mut show = false;
        let mut hide = false;
        let mut quit = false;
        while let Some(command) = tray::next() {
            match command {
                tray::Command::Show => show = true,
                tray::Command::Hide => hide = true,
                tray::Command::Quit => quit = true,
                tray::Command::Toggle => {
                    if let Some(d) = self.desk.as_mut() {
                        d.toggle()
                    }
                }
                tray::Command::Next => {
                    if let Some(d) = self.desk.as_mut() {
                        d.skip(1)
                    }
                }
                #[cfg(windows)]
                tray::Command::Like => {
                    if let Some(d) = self.desk.as_mut() {
                        if let Some(t) = d.audio.now_playing.clone() {
                            d.like(ctx, &t)
                        }
                    }
                }
                tray::Command::Previous => {
                    if let Some(d) = self.desk.as_mut() {
                        d.skip(-1)
                    }
                }
            }
        }
        if quit {
            ctx.host_commands.push(HostCommand::Close);
        } else if show {
            ctx.show_window();
            tray::set_visible(true);
            if let Some(d) = self.desk.as_mut() {
                d.v.transition = Transition::Reveal;
                d.v.transition_at = -1.;
                d.v.entered = -1.;
                d.v.prev_route = None;
                d.v.prev_page = None;
                d.v.loading_done = None;
                d.v.loading_since = None;
            }
        } else if hide {
            self.to_tray(ctx)
        }
    }
    /// In the tray only the music goes on. Pictures come back with the window.
    fn to_tray(&mut self, ctx: &mut Context) {
        if let Some(d) = self.desk.as_mut() {
            d.art.clear(ctx)
        }
        ctx.hide_window();
        tray::set_visible(false)
    }
    /// Everything that is quick. The slow rest is in `closed`, once the window is gone.
    fn shutdown(&mut self) {
        if let Some(d) = self.desk.as_mut() {
            d.save();
            // The party goes on without this device. It would pause for everybody otherwise.
            let party = d.player.party().clone();
            if party.active() {
                let _ = tokio::runtime::Handle::current().block_on(async { tokio::time::timeout(Duration::from_millis(700), party.leave()).await });
            }
            d.player.stop();
            if let Some(r) = &d.presence {
                r.clear()
            }
            d.media = None;
        }
        tray::shutdown();
    }
}
impl App for Wavly {
    fn zoom(&self) -> f32 {
        USUAL
            * self.display.unwrap_or(1.)
            * self
                .desk
                .as_ref()
                .map_or(1., |d| zoom(d.extra.zoom))
    }
    fn decorations(&self) -> bool {
        // Windows uses the custom traffic-light title strip; other desktops
        // get their native window decorations for moving/closing the window.
        !cfg!(windows)
    }
    fn minimized_interval(&self) -> Option<Duration> {
        Some(Duration::from_millis(400))
    }
    fn minimized_update(&mut self) {
        self.sync_tray_visibility();
        if let Some(d) = &mut self.desk {
            d.audio = d.player.snapshot();
            d.windows(self.window.as_deref());
            d.sleep_poll(None);
            d.sync_discord();
            d.sync_tray();
            d.accounts_tick(false);
        }
    }
    fn frame_limit(&self) -> Option<Duration> {
        self.desk.as_ref().and_then(|d| {
            if d.extra.eco {
                Some(Duration::from_micros(33333))
            } else {
                d.extra.fps_limit.interval()
            }
        })
    }
    fn host_window(&mut self, w: Arc<Window>) {
        chrome::native_frame(&w, true);
        #[cfg(windows)]
        taskbar::install(&w);
        tray::init(w.clone());
        tray::set_visible(true);
        #[cfg(windows)]
        if self.start_minimized {
            chrome::show_minimized(&w);
        }
        self.css.set_window(w.clone());
        self.window = Some(w);
        self.measure_display();
    }
    fn window_dropped(&mut self) {
        self.window = None;
        self.css.clear_window();
        self.mini = mini::MiniWindow::default();
        tray::set_visible(false);
    }
    fn woken(&mut self, ctx: &mut Context) {
        self.pump_tray(ctx)
    }
    fn setup(&mut self, ctx: &mut Context) {
        tray::set_waker(ctx.waker());
        ctx.theme.dark = true;
                ctx.theme.body_size = 15.;
        ctx.theme.scroll_bars = false;
        Look::default().apply(ctx);
        ctx.quality = Quality::Reduced;
        self.css.poll();
        css::apply_to_context(ctx, ACCENT);
        self.glow = Some(glow(ctx));
        fonts(ctx);
        let mut desk = Desk::new(ApiClient::shared());
        desk.v.glow = self.glow;
        self.desk = Some(desk);
    }
    fn update(&mut self, ctx: &mut Context, info: &FrameInfo) {
        ctx.request_repaint_after(Duration::from_millis(400));
        if self.measure_display() {
            ctx.request_repaint()
        }
        self.sync_tray_visibility();
        self.css
            .set_enabled(self.desk.as_ref().is_some_and(|d| d.extra.custom_css));
        self.css.poll();
        css::apply_to_context(ctx, ACCENT);
        if let Some(w) = self.window.as_deref() {
            chrome::admit_shown(w);
            self.mini.observe(w);
        }
        let mut drew_mini = false;
        if let Some(d) = self.desk.as_mut() {
            d.tick(ctx);
            if self.mini.active() && !d.can_mini_player() {
                if let Some(w) = self.window.as_deref() { self.mini.exit(w); }
                d.v.mini_artwork.clear(ctx);
                d.v.mini_lyrics.clear();
            }
            if self.mini.active() {
                drew_mini = true;
                if let Some(action) = d.mini_ui(ctx, self.glow.unwrap(), self.mini.lyrics_open()) {
                    if action == mini::MiniAction::Restore {
                        if let Some(w) = self.window.as_deref() { self.mini.exit(w); }
                        d.v.mini_artwork.clear(ctx);
                        d.v.mini_lyrics.clear();
                        ctx.set_focus(None);
                        ctx.request_repaint();
                    } else if action == mini::MiniAction::Lyrics {
                        if let Some(w) = self.window.as_deref() { self.mini.toggle_lyrics(w); }
                        ctx.request_repaint();
                    } else {
                        d.mini_action(action);
                    }
                }
            } else {
                d.shell(ctx, self.glow.unwrap());
                if std::mem::take(&mut d.v.mini_requested) && d.can_mini_player() {
                    if let Some(w) = self.window.as_deref() {
                        if self.mini.enter(w) {
                            d.v.search_history_open = false;
                            d.v.editing = false;
                            ctx.set_focus(None);
                            ctx.request_repaint();
                        }
                    }
                }
            }
            d.windows(self.window.as_deref());
            d.copy_debug_info(ctx, self.window.as_deref(), info);
        }
        if !drew_mini {
            if let Some(w) = &self.window {
                chrome::controls(ctx, w)
            }
        }
        self.mini.finish_frame(ctx, drew_mini);
    }
    fn file_dropped(&mut self, _: &mut Context, p: &std::path::Path) {
        if let Some(d) = self.desk.as_mut() {
            if d.import_dropped(p) {
                // The window for it is open now.
            } else if p.is_dir() {
                d.add_folder(p.to_string_lossy().into_owned());
                d.go(Route::Files)
            }
        }
    }
    fn close_requested(&mut self, ctx: &mut Context) -> bool {
        if self.mini.active()
            && !tray::exiting()
            && self.desk.as_ref().is_none_or(|d| !d.updater.installed && !d.updater.restarting())
        {
            if let Some(w) = self.window.as_deref() { self.mini.exit(w); }
            if let Some(d) = self.desk.as_mut() {
                d.v.mini_artwork.clear(ctx);
                d.v.mini_lyrics.clear();
            }
            ctx.set_focus(None);
            ctx.request_repaint();
            return false;
        }
        let minimize = self.desk.as_ref().is_none_or(|d| {
            d.extra.close_behavior == CloseBehavior::MinimizeToTray
                && !d.updater.installed
                && !d.updater.restarting()
        });
        if tray::enabled() && !tray::exiting() && minimize {
            self.to_tray(ctx);
            return false;
        }
        self.shutdown();
        true
    }
}
fn run_app() -> Result<(), String> {
    #[cfg(windows)]
    if let Some(result) = setup::startup() {
        return result;
    }
    let handoff = std::env::args_os()
        .skip(1)
        .any(|arg| arg.to_str() == Some("--replace-instance"));
    #[cfg(windows)]
    let startup = autostart::Mode::from_arg(
        std::env::args_os()
            .nth(1)
            .as_deref()
            .and_then(std::ffi::OsStr::to_str),
    );
    #[cfg(windows)]
    let background = startup != autostart::Mode::Off;
    #[cfg(not(windows))]
    let background = false;
    let instance = match instance::acquire(handoff, background) {
        instance::Start::First(guard) => guard,
        instance::Start::Existing => return Ok(()),
    };
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let entered = rt.enter();
    let app = Wavly {
        #[cfg(windows)]
        start_minimized: startup == autostart::Mode::Minimized,
        window: None,
        desk: None,
        glow: None,
        css: css::CssWatcher::new(css::default_css_path()),
        display: None,
        mini: mini::MiniWindow::default(),
    };
    let result = run(
        Options {
            #[cfg(windows)]
            visible: !app.start_minimized,
            title: instance::TITLE.into(),
            app_id: "wavly-native".into(),
            icon: Some(chrome::app_icon()),
            size: (1340. * USUAL, 844. * USUAL),
            min_size: MIN_SIZE,
            ..Default::default()
        },
        app,
    );
    drop(entered);
    // Dropping the runtime would wait for a running file scan or an open folder dialog.
    rt.shutdown_timeout(Duration::from_millis(250));
    drop(instance);
    result
}

fn report_startup_error(error: &str) {
    let dir = user_data::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("startup-error.log"), format!("{error}\n"));
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
        let body: Vec<u16> = format!("{}\n\n{error}", tr("Wavly couldn’t start:"))
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let title: Vec<u16> = tr("Wavly").encode_utf16().chain(Some(0)).collect();
        unsafe {
            MessageBoxW(
                None,
                PCWSTR(body.as_ptr()),
                PCWSTR(title.as_ptr()),
                MB_OK | MB_ICONERROR,
            );
        }
    }
    #[cfg(not(windows))]
    eprintln!("Wavly couldn’t start: {error}");
}

#[test]
fn larger_monitors_get_a_larger_interface() {
    let at = |points: f32| (display_scale(points) * 100.).round() / 100.;
    assert_eq!([1080., 1440., 2160.].map(at), [1., 1.15, 1.41]);
    assert_eq!([720., 768.].map(at), [0.9, 0.9], "a laptop gets a smaller one, but not a tiny one");
    assert_eq!(at(0.), 1., "nothing is changed for one of unknown size");
    assert_eq!(at(8640.), 1.5);
}

/// Keeps what went wrong in `crash.log`: a released Wavly has no console, and Windows does not
/// count a panic as a crash. Without its symbols a trace is only addresses, which mean something
/// next to that of `main`.
fn log_crashes() {
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        use std::io::Write;
        let path = user_data::data_dir().join("crash.log");
        let _ = path.parent().map(std::fs::create_dir_all);
        let full = std::fs::metadata(&path).is_ok_and(|m| m.len() > 1 << 20);
        let file = std::fs::OpenOptions::new().create(true).write(true).append(!full).truncate(full).open(&path);
        if let Ok(mut file) = file {
            let (time, version) = (user_data::iso(user_data::now_ms()), env!("CARGO_PKG_VERSION"));
            let (thread, trace) = (std::thread::current(), std::backtrace::Backtrace::force_capture());
            let _ = writeln!(file, "{time} Wavly {version}, thread {}, main at {:p}\n{info}\n{trace:#}\n", thread.name().unwrap_or("without a name"), main as fn());
        }
        usual(info)
    }));
}

fn main() {
    log_crashes();
    native::tune_allocator();
    let _ = i18n::init_for_launch();
    if let Err(error) = run_app() {
        report_startup_error(&error);
    }
}

struct Desk {
    #[cfg(windows)]
    startup: Option<(Instant, autostart::Mode)>,
    #[cfg(windows)]
    setup_child: Option<std::process::Child>,
    media: Option<media::Media>,
    jobs: Jobs,
    rx: mpsc::Receiver<Event>,
    player: Player,
    audio: Arc<PlayerState>,
    prefs: Preferences,
    extra: Extras,
    downloads: OfflineManifest,
    download: Option<offline::ActiveDownload>,
    presence: Option<discord::DiscordPresence>,
    route: Route,
    pages: Pages,
    loading: HashMap<Route, u64>,
    errors: HashMap<Route, &'static str>,
    serial: u64,
    likes: HashSet<String>,
    pending: Option<changes::Undo>,
    art: Art,
    updater: updater::Updater,
    news: Option<updater::News>,
    v: View,
    look: Look,
}
