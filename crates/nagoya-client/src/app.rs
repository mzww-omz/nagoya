//! Windowed winit + wgpu application shell for the original Nagoya client.

use std::sync::Arc;
use std::time::{Duration, Instant};

use nagoya_client_render::gpu::GpuRenderer;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey, PhysicalKey};
use winit::window::{Window, WindowId};

use crate::settings::{load_settings, ClientPaths};
use crate::state::{ClientKey, ClientState, KeyMods, Screen};
use crate::ui;

const TARGET_INTERVAL: Duration = Duration::from_nanos(8_333_333); // ~120 Hz cap

/// Run the interactive client with the given managed paths.
pub fn run_gui(paths: ClientPaths) -> i32 {
    let event_loop = match EventLoop::new() {
        Ok(el) => el,
        Err(err) => {
            eprintln!("cannot initialize window/event loop: {err}");
            return 2;
        }
    };
    let mut app = NagoyaApp {
        initial_paths: paths,
        state: None,
        window: None,
        gpu: None,
        start: Instant::now(),
        last_present: Instant::now(),
        modifiers: KeyMods::default(),
        fatal_error: None,
    };
    if let Err(err) = event_loop.run_app(&mut app) {
        eprintln!("event loop error: {err}");
        return 2;
    }
    if app.fatal_error.is_some() {
        2
    } else {
        0
    }
}

struct NagoyaApp {
    initial_paths: ClientPaths,
    state: Option<ClientState>,
    window: Option<Arc<Window>>,
    gpu: Option<GpuRenderer>,
    start: Instant,
    last_present: Instant,
    modifiers: KeyMods,
    fatal_error: Option<String>,
}

impl NagoyaApp {
    fn now_ns(&self) -> i64 {
        self.start.elapsed().as_nanos().min(i64::MAX as u128) as i64
    }

    fn render_frame(&mut self) {
        let now_ns = self.now_ns();
        let Some(window) = self.window.clone() else {
            return;
        };
        let Some(state) = self.state.as_mut() else {
            return;
        };
        if state.exit_requested {
            state.persist_all();
            return;
        }
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        let scale = window.scale_factor() as f32;
        let ui_scale = state.settings.ui_scale.clamp(0.75, 2.0);
        let ppp = (scale * ui_scale).max(0.25);
        let logical_w = (size.width as f32 / ppp).max(320.0);
        let logical_h = (size.height as f32 / ppp).max(240.0);
        state.set_viewport(logical_w, logical_h);
        state.tick(now_ns);
        let commands = ui::render_ui(state, logical_w, logical_h, now_ns);
        let frame_start = Instant::now();
        let mut render_error: Option<String> = None;
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.set_logical_viewport(logical_w, logical_h, ppp);
            match gpu.render(&commands, &mut state.skin) {
                Ok(stats) => {
                    let elapsed = frame_start.elapsed();
                    state.record_frame(elapsed, TARGET_INTERVAL, Some(&stats), commands.len());
                }
                Err(nagoya_client_render::GpuError::Timeout)
                | Err(nagoya_client_render::GpuError::Occluded) => {}
                Err(nagoya_client_render::GpuError::Outdated)
                | Err(nagoya_client_render::GpuError::Lost) => {
                    gpu.resize(size.width, size.height);
                    gpu.set_logical_viewport(logical_w, logical_h, ppp);
                }
                Err(err) => {
                    render_error = Some(err.to_string());
                }
            }
        }
        if let Some(err) = render_error {
            state.status_message = format!("render error: {err}");
            state.status_is_error = true;
        }
        self.last_present = Instant::now();
    }

    fn map_key(screen: Screen, logical: &Key, physical: PhysicalKey) -> Option<ClientKey> {
        if screen == Screen::Gameplay {
            if let PhysicalKey::Code(code) = physical {
                use winit::keyboard::KeyCode;
                match code {
                    KeyCode::KeyZ => return Some(ClientKey::Z),
                    KeyCode::KeyX => return Some(ClientKey::X),
                    KeyCode::Space => return Some(ClientKey::Space),
                    _ => {}
                }
            }
        }
        match logical {
            Key::Named(NamedKey::ArrowUp) => Some(ClientKey::Up),
            Key::Named(NamedKey::ArrowDown) => Some(ClientKey::Down),
            Key::Named(NamedKey::ArrowLeft) => Some(ClientKey::Left),
            Key::Named(NamedKey::ArrowRight) => Some(ClientKey::Right),
            Key::Named(NamedKey::Enter) => Some(ClientKey::Enter),
            Key::Named(NamedKey::Escape) => Some(ClientKey::Escape),
            Key::Named(NamedKey::Backspace) => Some(ClientKey::Backspace),
            Key::Named(NamedKey::Space) => Some(ClientKey::Space),
            Key::Named(NamedKey::Tab) => Some(ClientKey::Tab),
            Key::Character(s) => s.chars().next().map(ClientKey::Char),
            _ => None,
        }
    }
}

impl ApplicationHandler for NagoyaApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            if let Some(window) = &self.window {
                window.request_redraw();
            }
            return;
        }
        let (settings_hint, _) = load_settings(&self.initial_paths.settings_file);
        let attrs = Window::default_attributes()
            .with_title("nagoya! — original rhythm client")
            .with_inner_size(LogicalSize::new(1280.0_f64, 760.0_f64))
            .with_min_inner_size(LogicalSize::new(900.0_f64, 600.0_f64))
            .with_resizable(true);
        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(err) => {
                eprintln!("cannot create window: {err}");
                self.fatal_error = Some(err.to_string());
                event_loop.exit();
                return;
            }
        };
        let gpu = match GpuRenderer::new(window.clone()) {
            Ok(g) => g,
            Err(err) => {
                eprintln!("GPU initialization failed: {err}");
                self.fatal_error = Some(err.to_string());
                event_loop.exit();
                return;
            }
        };
        let _ = settings_hint;
        let mut state = ClientState::new(self.initial_paths.clone(), true);
        state.set_adapter_label(gpu.adapter_label());
        let scale = window.scale_factor() as f32;
        let size = window.inner_size();
        let ppp = (scale * state.settings.ui_scale).max(0.25);
        let lw = (size.width as f32 / ppp).max(320.0);
        let lh = (size.height as f32 / ppp).max(240.0);
        state.set_viewport(lw, lh);
        self.gpu = Some(gpu);
        self.window = Some(window.clone());
        self.state = Some(state);
        self.start = Instant::now();
        self.last_present = Instant::now();
        window.request_redraw();
        event_loop.set_control_flow(ControlFlow::Poll);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let now_ns = self.now_ns();
        match event {
            WindowEvent::CloseRequested => {
                if let Some(state) = self.state.as_mut() {
                    state.persist_all();
                }
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.resize(size.width, size.height);
                }
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            WindowEvent::Focused(focused) => {
                if let Some(state) = self.state.as_mut() {
                    if focused {
                        state.on_focus_gained(now_ns);
                    } else {
                        state.on_focus_lost(now_ns);
                    }
                }
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            WindowEvent::DroppedFile(path) => {
                if let Some(state) = self.state.as_mut() {
                    state.on_dropped_file(path, now_ns);
                }
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                let s = modifiers.state();
                self.modifiers = KeyMods {
                    control: s.control_key(),
                    alt: s.alt_key(),
                    shift: s.shift_key(),
                    super_key: s.super_key(),
                };
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let screen = self.state.as_ref().map(|s| s.screen);
                let Some(screen) = screen else {
                    return;
                };
                let Some(key) = Self::map_key(screen, &event.logical_key, event.physical_key)
                else {
                    return;
                };
                let pressed = event.state == ElementState::Pressed;
                let handled = self
                    .state
                    .as_mut()
                    .map(|state| state.on_key(key, pressed, event.repeat, self.modifiers, now_ns))
                    .unwrap_or(false);
                if handled {
                    if let Some(window) = &self.window {
                        window.request_redraw();
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let Some(state) = self.state.as_mut() else {
                    return;
                };
                let scale = self
                    .window
                    .as_ref()
                    .map(|w| w.scale_factor() as f32)
                    .unwrap_or(1.0);
                let ppp = (scale * state.settings.ui_scale).max(0.25);
                let x = position.x as f32 / ppp;
                let y = position.y as f32 / ppp;
                state.pointer_moved(x, y, now_ns);
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            WindowEvent::MouseInput {
                state: button_state,
                button: MouseButton::Left,
                ..
            } => {
                let Some(state) = self.state.as_mut() else {
                    return;
                };
                let (x, y) = state.pointer;
                match button_state {
                    ElementState::Pressed => state.pointer_down(x, y, now_ns),
                    ElementState::Released => state.pointer_up(x, y, now_ns),
                }
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                // Mouse wheel scrolls the song list selection; deterministic
                // and coalesced to the current list.
                if let Some(state) = self.state.as_mut() {
                    if state.screen == Screen::SongSelect {
                        let lines = match delta {
                            winit::event::MouseScrollDelta::LineDelta(_, y) => y.round() as i32,
                            winit::event::MouseScrollDelta::PixelDelta(p) => {
                                (p.y / 40.0).round() as i32
                            }
                        };
                        if lines != 0 {
                            let key = if lines > 0 {
                                ClientKey::Up
                            } else {
                                ClientKey::Down
                            };
                            for _ in 0..lines.unsigned_abs().min(4) {
                                state.on_key(key.clone(), true, false, self.modifiers, now_ns);
                            }
                        }
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                self.render_frame();
                if let Some(state) = &self.state {
                    if state.exit_requested {
                        if let Some(state) = self.state.as_mut() {
                            state.persist_all();
                        }
                        event_loop.exit();
                    }
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(state) = &self.state {
            if state.exit_requested {
                event_loop.exit();
                return;
            }
        }
        if let Some(window) = &self.window {
            window.request_redraw();
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + TARGET_INTERVAL));
        let _ = &self.last_present;
    }
}
