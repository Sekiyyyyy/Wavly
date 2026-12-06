use crate::storage::PlayerStatePayload;
use tauri::WebviewWindow;

#[cfg(windows)]
mod win_impl {
    use super::*;
    use std::ffi::c_void;
    use std::sync::{Mutex, OnceLock};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{
        DefSubclassProc, ITaskbarList3, SetWindowSubclass, TaskbarList, THBF_DISABLED, THBF_ENABLED,
        THBN_CLICKED, THB_FLAGS, THB_ICON, THB_TOOLTIP, THUMBBUTTON,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateIconFromResourceEx, RegisterWindowMessageW, HICON, LR_DEFAULTCOLOR, WM_COMMAND,
    };

    const BTN_LIKE: u32 = 1001;
    const BTN_PREV: u32 = 1002;
    const BTN_PLAY_PAUSE: u32 = 1003;
    const BTN_NEXT: u32 = 1004;
    const SUBCLASS_ID: usize = 0x5741_564C; // "WAVL"

    const ICON_LIKE_PNG: &[u8] = include_bytes!("../icons/thumbar/like.png");
    const ICON_LIKED_PNG: &[u8] = include_bytes!("../icons/thumbar/liked.png");
    const ICON_PREV_PNG: &[u8] = include_bytes!("../icons/thumbar/prev.png");
    const ICON_PLAY_PNG: &[u8] = include_bytes!("../icons/thumbar/play.png");
    const ICON_PAUSE_PNG: &[u8] = include_bytes!("../icons/thumbar/pause.png");
    const ICON_NEXT_PNG: &[u8] = include_bytes!("../icons/thumbar/next.png");

    struct ThumbarIcons {
        like: usize,
        liked: usize,
        prev: usize,
        play: usize,
        pause: usize,
        next: usize,
    }

    static ICONS: OnceLock<ThumbarIcons> = OnceLock::new();
    static MAIN_WINDOW: OnceLock<Mutex<Option<WebviewWindow>>> = OnceLock::new();
    static ADDED_BUTTONS: OnceLock<Mutex<bool>> = OnceLock::new();
    static LAST_STATE_KEY: OnceLock<Mutex<String>> = OnceLock::new();
    static LAST_FLAGS: OnceLock<Mutex<(bool, bool, bool)>> = OnceLock::new();
    static WM_TASKBAR_CREATED: OnceLock<u32> = OnceLock::new();

    fn taskbar_created_msg() -> u32 {
        *WM_TASKBAR_CREATED.get_or_init(|| {
            let wide: Vec<u16> = "TaskbarButtonCreated\0".encode_utf16().collect();
            unsafe { RegisterWindowMessageW(PCWSTR::from_raw(wide.as_ptr())) }
        })
    }

    fn apply_thumbar_on_ui_thread(hwnd: HWND, has_track: bool, playing: bool, liked: bool) {
        let buttons = build_buttons(has_track, playing, liked);
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let Ok(taskbar): Result<ITaskbarList3, _> =
                CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)
            else {
                return;
            };
            if taskbar.HrInit().is_err() {
                return;
            }
            let added_cell = ADDED_BUTTONS.get_or_init(|| Mutex::new(false));
            let mut added = added_cell.lock().unwrap();
            if !*added {
                if taskbar.ThumbBarAddButtons(hwnd, &buttons).is_ok() {
                    *added = true;
                }
            } else if taskbar.ThumbBarUpdateButtons(hwnd, &buttons).is_err() {
                // Retry AddButtons if Explorer restarted and dropped the thumbnail toolbar.
                if taskbar.ThumbBarAddButtons(hwnd, &buttons).is_ok() {
                    *added = true;
                }
            }
        }
    }

    fn load_hicon(png: &[u8]) -> usize {
        unsafe {
            CreateIconFromResourceEx(png, true, 0x0003_0000, 24, 24, LR_DEFAULTCOLOR)
                .map(|h| h.0 as usize)
                .unwrap_or(0)
        }
    }

    fn icons() -> &'static ThumbarIcons {
        ICONS.get_or_init(|| ThumbarIcons {
            like: load_hicon(ICON_LIKE_PNG),
            liked: load_hicon(ICON_LIKED_PNG),
            prev: load_hicon(ICON_PREV_PNG),
            play: load_hicon(ICON_PLAY_PNG),
            pause: load_hicon(ICON_PAUSE_PNG),
            next: load_hicon(ICON_NEXT_PNG),
        })
    }

    fn copy_tooltip(text: &str) -> [u16; 260] {
        let mut buf = [0u16; 260];
        for (i, ch) in text.encode_utf16().take(259).enumerate() {
            buf[i] = ch;
        }
        buf
    }

    fn build_buttons(has_track: bool, playing: bool, liked: bool) -> [THUMBBUTTON; 4] {
        let ic = icons();
        let flags = if has_track { THBF_ENABLED } else { THBF_DISABLED };
        let mask = THB_ICON | THB_TOOLTIP | THB_FLAGS;

        let make = |id: u32, icon_raw: usize, tip: &str| THUMBBUTTON {
            dwMask: mask,
            iId: id,
            iBitmap: 0,
            hIcon: HICON(icon_raw as *mut c_void),
            szTip: copy_tooltip(tip),
            dwFlags: flags,
        };

        [
            make(
                BTN_LIKE,
                if liked { ic.liked } else { ic.like },
                if liked { "Remove from Liked Songs" } else { "Add to Liked Songs" },
            ),
            make(BTN_PREV, ic.prev, "Previous"),
            make(
                BTN_PLAY_PAUSE,
                if playing { ic.pause } else { ic.play },
                if playing { "Pause" } else { "Play" },
            ),
            make(BTN_NEXT, ic.next, "Next"),
        ]
    }

    unsafe extern "system" fn subclass_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _uid: usize,
        _ref_data: usize,
    ) -> LRESULT {
        let tb_msg = taskbar_created_msg();
        if tb_msg != 0 && msg == tb_msg {
            let added_cell = ADDED_BUTTONS.get_or_init(|| Mutex::new(false));
            if let Ok(mut added) = added_cell.lock() {
                *added = false;
            }
            let (has_track, playing, liked) = LAST_FLAGS
                .get()
                .and_then(|m| m.lock().ok())
                .map(|g| *g)
                .unwrap_or((false, false, false));
            apply_thumbar_on_ui_thread(hwnd, has_track, playing, liked);
        } else if msg == WM_COMMAND {
            let hi = ((wparam.0 >> 16) & 0xFFFF) as u32;
            let lo = (wparam.0 & 0xFFFF) as u32;
            if hi == THBN_CLICKED {
                let cmd = match lo {
                    BTN_LIKE => Some("toggle-like"),
                    BTN_PREV => Some("previous"),
                    BTN_PLAY_PAUSE => Some("play-pause"),
                    BTN_NEXT => Some("next"),
                    _ => None,
                };
                if let Some(cmd) = cmd {
                    if let Some(lock) = MAIN_WINDOW.get() {
                        if let Ok(guard) = lock.lock() {
                            if let Some(win) = guard.as_ref() {
                                let _ = win.eval(&format!(
                                    "window.__wavlyDesktopMediaCommand && window.__wavlyDesktopMediaCommand('{cmd}');"
                                ));
                            }
                        }
                    }
                    return LRESULT(0);
                }
            }
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }

    pub fn install(win: &WebviewWindow) {
        let _ = taskbar_created_msg();
        let cell = MAIN_WINDOW.get_or_init(|| Mutex::new(None));
        if let Ok(mut g) = cell.lock() {
            *g = Some(win.clone());
        }
        let Ok(hwnd_raw) = win.hwnd() else {
            return;
        };
        let hwnd = HWND(hwnd_raw.0);
        unsafe {
            let _ = SetWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID, 0);
        }
        update(
            win,
            &PlayerStatePayload {
                has_track: false,
                playing: false,
                liked: false,
                title: String::new(),
                artist: String::new(),
            },
        );
    }

    pub fn update(win: &WebviewWindow, state: &PlayerStatePayload) {
        let next_title = if state.has_track && !state.title.is_empty() {
            if state.artist.is_empty() {
                format!("{} · Wavly", state.title)
            } else {
                format!("{} — {} · Wavly", state.title, state.artist)
            }
        } else {
            "Wavly — Music, effortlessly fluid.".to_string()
        };
        let _ = win.set_title(&next_title);

        let flags_cell = LAST_FLAGS.get_or_init(|| Mutex::new((false, false, false)));
        if let Ok(mut f) = flags_cell.lock() {
            *f = (state.has_track, state.playing, state.liked);
        }

        let key = format!(
            "{}|{}|{}",
            if state.has_track { 1 } else { 0 },
            if state.playing { 1 } else { 0 },
            if state.liked { 1 } else { 0 }
        );
        let already_added = ADDED_BUTTONS
            .get()
            .and_then(|m| m.lock().ok())
            .map(|g| *g)
            .unwrap_or(false);
        let last_cell = LAST_STATE_KEY.get_or_init(|| Mutex::new(String::new()));
        if let Ok(mut last) = last_cell.lock() {
            if already_added && *last == key {
                return;
            }
            *last = key;
        }

        let Ok(hwnd_raw) = win.hwnd() else {
            return;
        };
        let hwnd_ptr = hwnd_raw.0 as isize;
        let has_track = state.has_track;
        let playing = state.playing;
        let liked = state.liked;

        let _ = win.run_on_main_thread(move || {
            let hwnd = HWND(hwnd_ptr as *mut c_void);
            apply_thumbar_on_ui_thread(hwnd, has_track, playing, liked);
        });
    }
}

pub fn install_taskbar_controls(win: &WebviewWindow) {
    #[cfg(windows)]
    win_impl::install(win);
    #[cfg(not(windows))]
    let _ = win;
}

pub fn update_taskbar_controls(win: &WebviewWindow, state: &PlayerStatePayload) {
    #[cfg(windows)]
    win_impl::update(win, state);
    #[cfg(not(windows))]
    {
        let _ = (win, state);
    }
}
