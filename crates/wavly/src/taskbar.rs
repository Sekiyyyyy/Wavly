//! Like, previous, play and next under the thumbnail of the window in the task bar.
//! Everything here runs on the thread of the window.
use crate::{i18n::tr, tray::{self, Command}};
use rust_glass::winit::{raw_window_handle::{HasWindowHandle, RawWindowHandle}, window::Window};
use std::cell::Cell;
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
    UI::{
        Shell::*,
        WindowsAndMessaging::{CreateIconFromResourceEx, RegisterWindowMessageW, HICON, LR_DEFAULTCOLOR, WM_COMMAND, WM_NCDESTROY},
    },
};

const FIRST: u32 = 1001;
const COMMANDS: [Command; 4] = [Command::Like, Command::Previous, Command::Toggle, Command::Next];
const SUBCLASS: usize = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    pub song: bool,
    pub playing: bool,
    pub liked: bool,
}

thread_local! {
    static STATE: Cell<State> = const { Cell::new(State { song: false, playing: false, liked: false }) };
    /// The window whose buttons are there. The task bar takes them once, and then only changes.
    static ADDED: Cell<isize> = const { Cell::new(0) };
    static CREATED: Cell<u32> = const { Cell::new(0) };
    static ICONS: [HICON; 6] = [
        &include_bytes!("../../../assets/thumbar/like.png")[..],
        include_bytes!("../../../assets/thumbar/liked.png"),
        include_bytes!("../../../assets/thumbar/prev.png"),
        include_bytes!("../../../assets/thumbar/play.png"),
        include_bytes!("../../../assets/thumbar/pause.png"),
        include_bytes!("../../../assets/thumbar/next.png"),
    ]
    .map(|png| unsafe { CreateIconFromResourceEx(png, true, 0x0003_0000, 24, 24, LR_DEFAULTCOLOR) }.unwrap_or_default());
}

fn handle(w: &Window) -> Option<HWND> {
    match w.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(raw) => Some(HWND(raw.hwnd.get() as _)),
        _ => None,
    }
}

pub fn install(w: &Window) {
    let Some(hwnd) = handle(w) else { return };
    unsafe {
        CREATED.set(RegisterWindowMessageW(windows::core::w!("TaskbarButtonCreated")));
        let _ = SetWindowSubclass(hwnd, Some(watch), SUBCLASS, 0);
    }
}

pub fn update(w: &Window, state: State) {
    if STATE.replace(state) != state {
        if let Some(hwnd) = handle(w).filter(|h| ADDED.get() == h.0 as isize) {
            show(hwnd)
        }
    }
}

fn show(hwnd: HWND) {
    let State { song, playing, liked } = STATE.get();
    let button = |n: usize, icon: usize, tip: &str| {
        let mut b = THUMBBUTTON {
            dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
            iId: FIRST + n as u32,
            hIcon: ICONS.with(|i| i[icon]),
            dwFlags: if song { THBF_ENABLED } else { THBF_DISABLED },
            ..Default::default()
        };
        // The last one stays 0 and ends the text.
        for (to, c) in b.szTip[..259].iter_mut().zip(tip.encode_utf16()) {
            *to = c
        }
        b
    };
    let buttons = [
        button(0, liked as usize, if liked { tr("Remove from Liked Songs") } else { tr("Add to Liked Songs") }),
        button(1, 2, tr("Previous")),
        button(2, 3 + playing as usize, if playing { tr("Pause") } else { tr("Play") }),
        button(3, 5, tr("Next")),
    ];
    unsafe {
        let Ok(bar) = CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER) else { return };
        if bar.HrInit().is_err() {
            return;
        }
        if ADDED.get() != hwnd.0 as isize {
            if bar.ThumbBarAddButtons(hwnd, &buttons).is_ok() {
                ADDED.set(hwnd.0 as isize)
            }
        } else {
            let _ = bar.ThumbBarUpdateButtons(hwnd, &buttons);
        }
    }
}

unsafe extern "system" fn watch(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, id: usize, _: usize) -> LRESULT {
    if msg == WM_NCDESTROY {
        ADDED.set(0);
        let _ = RemoveWindowSubclass(hwnd, Some(watch), id);
    } else if msg != 0 && msg == CREATED.get() {
        // Also sent when Explorer starts again, and has forgotten the buttons.
        ADDED.set(0);
        show(hwnd)
    } else if msg == WM_COMMAND && (wp.0 >> 16) as u32 & 0xffff == THBN_CLICKED {
        if let Some(command) = (wp.0 as u32 & 0xffff).checked_sub(FIRST).and_then(|n| COMMANDS.get(n as usize)) {
            tray::send(*command);
            return LRESULT(0);
        }
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}
