mod accounts;
mod memory;
mod proxy;
mod storage;
mod taskbar;

use crate::accounts::SpotifyCache;
use crate::proxy::ServerState;
use crate::storage::load_accounts_from_disk;
use rand::Rng;
use std::collections::HashMap;
use std::sync::atomic::AtomicU16;
use std::sync::{Arc, RwLock};
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use url::Url;

const BRIDGE_JS_TEMPLATE: &str = include_str!("bridge.js");

/// Shared WebView2 browser flags applied identically to the main window AND every
/// secondary auth/sync WebView2 window. Microsoft Edge WebView2 requires every
/// window sharing the app's user-data directory to pass the exact same
/// `AdditionalBrowserArguments`, otherwise creation fails with `HRESULT(0x8007139F)`.
///
/// Tuned for BOTH low RAM and ultra-low CPU (~0.5-2.5% while playing) with ZERO rendering glitches:
/// - `--disable-skia-graphite` + `SkiaGraphite` disabled + `--use-angle=d3d11` avoids the Edge/Chromium
///   Skia Graphite + AMD Radeon driver collision that causes 400+ MB GPU-process RAM spikes & missing tiles
/// - Full native GPU compositing (classic Ganesh D3D11) stays ON so glass `backdrop-filter` & Full-Screen
///   WebGL waves stay 100% sharp at ~1-2% CPU
/// - `AudioServiceOutOfProcess` disabled avoids spawning a separate audio utility process
/// - `--renderer-process-limit=1 --disable-site-isolation-trials` keeps renderer to a single process
/// - Edge bloat features (SmartScreen, Telemetry, Sync, Extensions, Translate, BackForwardCache) off
/// - `--js-flags="--max-old-space-size=96"` keeps V8 heap lean without GC stutter
#[cfg(windows)]
pub const WEBVIEW_BROWSER_ARGS: &str =
    "--disable-skia-graphite \
     --use-angle=d3d11 \
     --renderer-process-limit=1 \
     --disable-site-isolation-trials \
     --disable-features=SkiaGraphite,UseSkiaGraphite,ElasticOverscroll,OverscrollHistoryNavigation,msWebOOUI,msPdfOOUI,msSmartScreenProtection,AutofillServerCommunication,MediaRouter,SpareRendererForSitePerProcess,Translate,BackForwardCache,OptimizationHints,SitePerProcess,IsolateOrigins,AudioServiceOutOfProcess,InterestFeedContentSuggestions \
     --disable-background-timer-throttling \
     --disable-component-update \
     --disable-extensions \
     --disable-sync \
     --disable-background-networking \
     --disable-default-apps \
     --disable-domain-reliability \
     --disable-client-side-phishing-detection \
     --no-first-run \
     --metrics-recording-only \
     --disk-cache-size=20971520 \
     --media-cache-size=20971520 \
     --js-flags=\"--max-old-space-size=96\"";

fn random_hex_token() -> String {
    let mut bytes = [0u8; 24];
    rand::thread_rng().fill(&mut bytes);
    hex::encode(bytes)
}

pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.unminimize();
                let _ = win.show();
                let _ = win.set_focus();
            }
        }))
        .setup(|app| {
            let handle = app.handle().clone();
            let accounts_store = Arc::new(RwLock::new(load_accounts_from_disk()));
            let spotify_cache = Arc::new(RwLock::new(SpotifyCache::default()));
            let internal_token = random_hex_token();

            let http = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::limited(5))
                .timeout(std::time::Duration::from_secs(30))
                .pool_max_idle_per_host(8)
                .build()
                .expect("failed to build reqwest client");

            let server_state = Arc::new(ServerState {
                app: handle.clone(),
                http,
                accounts: accounts_store,
                spotify_cache,
                internal_token: internal_token.clone(),
                bound_port: AtomicU16::new(0),
                spotify_channels: Arc::new(RwLock::new(HashMap::new())),
            });

            let port = tauri::async_runtime::block_on(proxy::start_embedded_server(
                server_state.clone(),
            ))?;

            let version = app.package_info().version.to_string();
            let bridge_js = BRIDGE_JS_TEMPLATE
                .replace("__WAVLY_VERSION__", &version)
                .replace("__WAVLY_TOKEN__", &internal_token);
            let start_url: Url = format!("http://127.0.0.1:{port}/home").parse()?;

            let mut win_builder =
                WebviewWindowBuilder::new(app, "main", WebviewUrl::External(start_url))
                    .title("Wavly — Music, effortlessly fluid.")
                    .inner_size(1340.0, 860.0)
                    .min_inner_size(900.0, 600.0)
                    .center()
                    .background_color(tauri::window::Color(9, 9, 13, 255))
                    .initialization_script(&bridge_js);

            #[cfg(windows)]
            {
                win_builder = win_builder.additional_browser_args(WEBVIEW_BROWSER_ARGS);
            }

            let main_win = win_builder.build()?;
            taskbar::install_taskbar_controls(&main_win);
            memory::apply_webview_settings(&main_win);
            memory::set_webview_memory_low(&main_win, false);

            let is_focused = Arc::new(std::sync::atomic::AtomicBool::new(true));
            let focus_flag = is_focused.clone();
            let trim_win = main_win.clone();
            main_win.on_window_event(move |event| match event {
                WindowEvent::Focused(focused) => {
                    focus_flag.store(*focused, std::sync::atomic::Ordering::Relaxed);
                    if *focused {
                        // Immediately restore NORMAL memory target when visible so HiDPI/WebGL never blurs or glitches.
                        memory::set_webview_memory_low(&trim_win, false);
                    } else {
                        // Switch to LOW memory target & gently trim cold pages only when unfocused/minimized.
                        memory::set_webview_memory_low(&trim_win, true);
                        let check_focus = focus_flag.clone();
                        std::thread::spawn(move || {
                            std::thread::sleep(std::time::Duration::from_millis(1500));
                            if !check_focus.load(std::sync::atomic::Ordering::Relaxed) {
                                memory::trim_process_tree();
                            }
                        });
                    }
                }
                _ => {}
            });

            // Gentle periodic working-set trim ONLY while unfocused/backgrounded so active UI never glitches.
            let periodic_focus = is_focused;
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_secs(60));
                if !periodic_focus.load(std::sync::atomic::Ordering::Relaxed) {
                    memory::trim_process_tree();
                }
            });
            Ok(())
        });

    builder
        .run(tauri::generate_context!())
        .expect("error while running Wavly Desktop");
}
