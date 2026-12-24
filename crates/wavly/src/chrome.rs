use super::*;

#[cfg(windows)]
use rust_glass::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
#[cfg(windows)]
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    UI::{
        HiDpi::GetDpiForWindow,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

#[cfg(windows)]
#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: isize,
        attr: u32,
        value: *const core::ffi::c_void,
        size: u32,
    ) -> i32;
}

#[cfg(windows)]
pub fn show_minimized(w: &Window) {
    if let Ok(handle) = w.window_handle() {
        if let RawWindowHandle::Win32(raw) = handle.as_raw() {
            unsafe {
                let _ = ShowWindow(HWND(raw.hwnd.get() as _), SW_SHOWMINNOACTIVE);
            }
            return;
        }
    }
    w.set_visible(true);
    w.set_minimized(true);
}

/// Another start of Wavly brings the window back from the tray, and Windows restores one that began
/// minimized. winit hears of neither. It would hide the window again with the next thing it is asked
/// to do, which is what "minimize" and "maximize" did.
pub fn admit_shown(w: &Window) {
    if w.is_visible() == Some(true) && w.is_minimized() != Some(true) {
        w.set_visible(true)
    }
}

/// Zoom of the interface in percent. The title strip grows with it, and the hit test below
/// learns it from here.
#[cfg(windows)]
static ZOOM: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(100);

// Native non-client hit tests run before press/move events can be batched
// by the frame limiter. No Rust pointers are retained by the window.
#[cfg(windows)]
pub fn native_frame(w: &Window, enabled: bool) {
    if let Ok(handle) = w.window_handle() {
        if let RawWindowHandle::Win32(raw) = handle.as_raw() {
            let hwnd = HWND(raw.hwnd.get() as _);
            unsafe {
                if enabled {
                    let _ = SetWindowSubclass(hwnd, Some(test_frame), 1, 0);
                    // Windows 11 DWM rounds the borderless window corners.
                    let corner: i32 = 2; // DWMWCP_ROUND
                    let _ = DwmSetWindowAttribute(
                        hwnd.0 as isize,
                        33, // DWMWA_WINDOW_CORNER_PREFERENCE
                        (&corner as *const i32).cast(),
                        std::mem::size_of::<i32>() as u32,
                    );
                } else {
                    let _ = RemoveWindowSubclass(hwnd, Some(test_frame), 1);
                }
            }
        }
    }
}

#[cfg(not(windows))]
pub fn native_frame(_w: &Window, _enabled: bool) {}

#[cfg(windows)]
unsafe extern "system" fn test_frame(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        let _ = RemoveWindowSubclass(hwnd, Some(test_frame), id);
    }
    if msg == WM_NCHITTEST {
        let mut r = RECT::default();
        if GetWindowRect(hwnd, &mut r).is_ok() {
            let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.;
            let x = (lp.0 as i16 as i32 - r.left) as f32 / scale;
            let y = ((lp.0 >> 16) as i16 as i32 - r.top) as f32 / scale;
            let w = (r.right - r.left) as f32 / scale;
            let h = (r.bottom - r.top) as f32 / scale;
            if !IsZoomed(hwnd).as_bool() {
                let edge = match (x < 7., x > w - 7., y < 7., y > h - 7.) {
                    (true, _, true, _) => Some(HTTOPLEFT),
                    (true, _, _, true) => Some(HTBOTTOMLEFT),
                    (_, true, true, _) => Some(HTTOPRIGHT),
                    (_, true, _, true) => Some(HTBOTTOMRIGHT),
                    (true, _, _, _) => Some(HTLEFT),
                    (_, true, _, _) => Some(HTRIGHT),
                    (_, _, true, _) => Some(HTTOP),
                    (_, _, _, true) => Some(HTBOTTOM),
                    _ => None,
                };
                if let Some(code) = edge {
                    return LRESULT(code as isize);
                }
            }
            let zoom = ZOOM.load(std::sync::atomic::Ordering::Relaxed) as f32 / 100.;
            if y < 32. * zoom && x < w - 106. * zoom {
                return LRESULT(HTCAPTION as isize);
            }
        }
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

#[cfg(windows)]
pub fn controls(ctx: &mut Context, w: &Window) {
    let zoom = ctx.pixels_per_point / w.scale_factor() as f32;
    ZOOM.store((zoom * 100.).round() as u32, std::sync::atomic::Ordering::Relaxed);
    if w.fullscreen().is_some() {
        return;
    }
    let a = ctx.screen;
    let id = Id::new("chrome");
    let layer = ctx.layer(id, Order::Popup);
    let mut ui = Ui::new(ctx, layer, id, sub(a, 0., 0., a.width(), 34.));
    for (n, (label, i)) in [("Minimize window", Icon::Minus), ("Maximize window", Icon::Expand), ("Close window", Icon::Close)].into_iter().enumerate() {
        let b = rect(a.right() - 105. + n as f32 * 33., 3., 32., 28.);
        let (r, t) = hit(&mut ui, label, b, tr(label));
        let d = press(&mut ui, &r);
        let mut p = ui.painter();
        // Red under the pointer, as in every other window.
        p.fill(b.shrink(d), 8., if n == 2 { Color::hex(0xd92c3a).fade(t) } else { Color::white(0.08 * t) });
        let c = muted_color().lerp(if n == 2 { Color::hex(0xffdfe5) } else { text_color() }, t);
        p.icon(b.center(), if n == 1 { 12. } else { 14. }, i, c);
        if r.clicked() {
            match n {
                0 => w.set_minimized(true),
                1 => w.set_maximized(!w.is_maximized()),
                _ => ui.ctx.host_commands.push(rust_glass::context::HostCommand::Close),
            }
        }
    }
}

#[cfg(not(windows))]
pub fn controls(_ctx: &mut Context, _w: &Window) {}

/// Lets the window cover the whole screen, or gives it its old place back.
pub fn cover_screen(w: &Window, on: bool, was_maximized: &mut bool) {
    native_frame(w, !on);
    // Windows keeps a maximized window above the taskbar, also in full screen.
    if on {
        *was_maximized = w.is_maximized();
        w.set_maximized(false)
    }
    w.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
    if !on && std::mem::take(was_maximized) {
        w.set_maximized(true)
    }
}

/// The logo of Wavly for the taskbar and the tray.
pub fn app_icon() -> rust_glass::WindowIcon {
    let logo = image::load_from_memory(include_bytes!("../../../assets/wavly-64.png")).expect("the icon is an image");
    let rgba = logo.into_rgba8().into_raw();
    rust_glass::WindowIcon {
        width: 64,
        height: 64,
        rgba,
    }
}

#[cfg(windows)]
#[test]
#[ignore = "opens a window for a moment"]
fn a_window_that_another_start_showed_stays() {
    use rust_glass::winit::{event_loop::EventLoop, platform::windows::EventLoopBuilderExtWindows};
    let events = EventLoop::builder().with_any_thread(true).build().unwrap();
    let look = Window::default_attributes().with_title("Wavly window test").with_decorations(false).with_active(false).with_visible(false);
    #[allow(deprecated)]
    let w = events.create_window(look).unwrap();
    let RawWindowHandle::Win32(raw) = w.window_handle().unwrap().as_raw() else { unreachable!() };
    let hwnd = HWND(raw.hwnd.get() as _);
    let show = || unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
    };
    show();
    w.set_maximized(true);
    assert_eq!(w.is_visible(), Some(false), "winit does what this is about");
    for maximize in [true, false] {
        w.set_maximized(false);
        show();
        admit_shown(&w);
        if maximize { w.set_maximized(true) } else { w.set_minimized(true) }
        assert_eq!(w.is_visible(), Some(true));
        assert_eq!((w.is_maximized(), w.is_minimized()), (maximize, Some(!maximize)));
        w.set_minimized(false);
        // To the tray, for the next round.
        w.set_visible(false);
    }
}

#[cfg(windows)]
#[test]
#[ignore = "covers the screen for a moment"]
fn a_maximized_window_covers_the_taskbar_and_finds_back() {
    use rust_glass::winit::{event_loop::EventLoop, platform::windows::EventLoopBuilderExtWindows};
    let events = EventLoop::builder().with_any_thread(true).build().unwrap();
    let look = Window::default_attributes().with_title("Wavly full screen test").with_decorations(false).with_active(false);
    #[allow(deprecated)]
    let w = events.create_window(look).unwrap();
    native_frame(&w, true);
    w.set_maximized(true);
    let before = w.inner_size();
    let mut was_maximized = false;
    for _ in 0..2 {
        cover_screen(&w, true, &mut was_maximized);
        assert_eq!(w.inner_size(), w.current_monitor().unwrap().size(), "all of the screen, the taskbar too");
        cover_screen(&w, false, &mut was_maximized);
        assert!(w.is_maximized());
        assert_eq!(w.inner_size(), before, "and back above the taskbar");
    }
}
