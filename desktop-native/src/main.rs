#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod innertube;
mod lyrics;
mod models;
mod spotify;
mod storage;
mod supabase;
mod taskbar;
mod ui;

use egui::ViewportCommand;
use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy, OwnedDisplayHandle};
use winit::window::{Icon, Theme, Window, WindowId};

const APP_ICON_PNG: &[u8] = include_bytes!("../icons/icon.png");

#[derive(Debug, Clone, Copy)]
enum UserEvent {
    Wake,
}

fn load_winit_icon() -> Option<Icon> {
    let img = image::load_from_memory(APP_ICON_PNG).ok()?.thumbnail(64, 64).into_rgba8();
    let (w, h) = img.dimensions();
    Icon::from_rgba(img.into_raw(), w, h).ok()
}

#[cfg(windows)]
fn apply_dark_titlebar(hwnd_raw: isize) {
    use std::ffi::c_void;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
    let enabled: i32 = 1;
    unsafe {
        let _ = DwmSetWindowAttribute(
            HWND(hwnd_raw as *mut c_void),
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&enabled as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        );
    }
}

struct RunningState {
    window: Rc<Window>,
    surface: softbuffer::Surface<OwnedDisplayHandle, Rc<Window>>,
    egui_ctx: egui::Context,
    egui_winit: egui_winit::State,
    renderer: EguiSoftwareRender,
    app: ui::WavlyApp,
    next_repaint: Option<Instant>,
    surface_size: (u32, u32),
}

struct WavlyHost {
    proxy: EventLoopProxy<UserEvent>,
    softbuffer_ctx: softbuffer::Context<OwnedDisplayHandle>,
    running: Option<RunningState>,
}

impl WavlyHost {
    fn new(
        proxy: EventLoopProxy<UserEvent>,
        softbuffer_ctx: softbuffer::Context<OwnedDisplayHandle>,
    ) -> Self {
        Self {
            proxy,
            softbuffer_ctx,
            running: None,
        }
    }

    fn init_window(&mut self, elwt: &ActiveEventLoop) {
        let mut attrs = Window::default_attributes()
            .with_title("Wavly — Music, effortlessly fluid.")
            .with_inner_size(LogicalSize::new(1120.0_f64, 680.0_f64))
            .with_min_inner_size(LogicalSize::new(820.0_f64, 520.0_f64))
            .with_theme(Some(Theme::Dark));
        if let Some(icon) = load_winit_icon() {
            attrs = attrs.with_window_icon(Some(icon));
        }

        let window = Rc::new(elwt.create_window(attrs).expect("create Wavly window"));
        let surface = softbuffer::Surface::new(&self.softbuffer_ctx, window.clone())
            .expect("create softbuffer surface");

        let hwnd = window.window_handle().ok().and_then(|wh| match wh.as_raw() {
            RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
            _ => None,
        });

        #[cfg(windows)]
        if let Some(h) = hwnd {
            apply_dark_titlebar(h);
        }

        let egui_ctx = egui::Context::default();
        let proxy = self.proxy.clone();
        egui_ctx.set_request_repaint_callback(move |info| {
            if info.delay.is_zero() {
                let _ = proxy.send_event(UserEvent::Wake);
            }
        });

        let egui_winit = egui_winit::State::new(
            egui_ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            Some(Theme::Dark),
            None,
        );

        let app = ui::WavlyApp::new(egui_ctx.clone(), hwnd);
        let renderer = EguiSoftwareRender::new(ColorFieldOrder::Bgra)
            .with_allow_raster_opt(true)
            .with_convert_tris_to_rects(true)
            .with_caching(true);

        window.request_redraw();
        self.running = Some(RunningState {
            window,
            surface,
            egui_ctx,
            egui_winit,
            renderer,
            app,
            next_repaint: Some(Instant::now() + Duration::from_millis(50)),
            surface_size: (0, 0),
        });
    }
}

impl ApplicationHandler<UserEvent> for WavlyHost {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_none() {
            self.init_window(event_loop);
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: UserEvent) {
        if let (UserEvent::Wake, Some(st)) = (event, self.running.as_mut()) {
            st.window.request_redraw();
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(st) = self.running.as_mut() else {
            return;
        };
        if st.window.id() != window_id {
            return;
        }

        match event {
            WindowEvent::CloseRequested => {
                st.app.on_exit();
                event_loop.exit();
                return;
            }
            WindowEvent::RedrawRequested => {
                let size = st.window.inner_size();
                if size.width == 0 || size.height == 0 {
                    // Minimized: keep audio/sync alive with zero framebuffer work!
                    st.app.background_tick(&st.egui_ctx);
                    st.next_repaint = Some(Instant::now() + Duration::from_millis(500));
                    return;
                }

                if st.surface_size != (size.width, size.height) {
                    if let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) {
                        let _ = st.surface.resize(w, h);
                        st.surface_size = (size.width, size.height);
                    }
                }

                let raw_input = st.egui_winit.take_egui_input(&st.window);
                let full_output = st.egui_ctx.run_ui(raw_input, |ui| {
                    st.app.update(ui);
                });

                st.egui_winit
                    .handle_platform_output(&st.window, full_output.platform_output);

                let mut should_close = false;
                if let Some(vp) = full_output.viewport_output.get(&egui::ViewportId::ROOT) {
                    for cmd in &vp.commands {
                        match cmd {
                            ViewportCommand::Title(title) => st.window.set_title(title),
                            ViewportCommand::Close => should_close = true,
                            ViewportCommand::Minimized(m) => st.window.set_minimized(*m),
                            ViewportCommand::Maximized(m) => st.window.set_maximized(*m),
                            ViewportCommand::Focus => st.window.focus_window(),
                            _ => {}
                        }
                    }
                    if vp.repaint_delay.is_zero() {
                        st.window.request_redraw();
                        st.next_repaint = None;
                    } else if vp.repaint_delay < Duration::from_secs(3600) {
                        st.next_repaint = Some(Instant::now() + vp.repaint_delay);
                    } else {
                        st.next_repaint = None;
                    }
                }

                if should_close {
                    st.app.on_exit();
                    event_loop.exit();
                    return;
                }

                let clipped = st
                    .egui_ctx
                    .tessellate(full_output.shapes, full_output.pixels_per_point);

                if let Ok(mut buffer) = st.surface.buffer_mut() {
                    // Obsidian canvas clear color (#09090D in 0x00RRGGBB).
                    buffer.fill(0x0009_090D);
                    let mut buf_ref = BufferMutRef::new(
                        bytemuck::cast_slice_mut(&mut buffer),
                        size.width as usize,
                        size.height as usize,
                    );
                    st.renderer.render(
                        &mut buf_ref,
                        &clipped,
                        &full_output.textures_delta,
                        full_output.pixels_per_point,
                    );
                    let _ = buffer.present();
                }
            }
            other => {
                let resp = st.egui_winit.on_window_event(&st.window, &other);
                if resp.repaint {
                    st.window.request_redraw();
                }
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(st) = self.running.as_mut() else {
            event_loop.set_control_flow(ControlFlow::Wait);
            return;
        };

        if let Some(when) = st.next_repaint {
            let now = Instant::now();
            if now >= when {
                st.next_repaint = None;
                st.window.request_redraw();
                event_loop.set_control_flow(ControlFlow::Poll);
            } else {
                event_loop.set_control_flow(ControlFlow::WaitUntil(when));
            }
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }
}

fn main() {
    let event_loop = EventLoop::<UserEvent>::with_user_event()
        .build()
        .expect("create event loop");
    let proxy = event_loop.create_proxy();
    let softbuffer_ctx =
        softbuffer::Context::new(event_loop.owned_display_handle()).expect("create softbuffer ctx");

    let mut host = WavlyHost::new(proxy, softbuffer_ctx);
    let _ = event_loop.run_app(&mut host);
}
