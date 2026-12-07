//! Shows one Granny model from the client packs, in a window or (with `--screenshot`) as a PNG file without
//! opening any window.
//!
//! ```text
//! cargo run -p hyunasf-app --bin model_viewer -- "d:/ymir work/zone/b/obj/general_obj_watermill_01.gr2"
//! cargo run -p hyunasf-app --bin model_viewer -- "d:/ymir work/npc/blacksmith/blacksmith.gr2" --screenshot /tmp/blacksmith.png --size 800x800 --camera 25,15
//! cargo run -p hyunasf-app --bin model_viewer -- "d:/ymir work/pc/warrior/warrior_novice.gr2" --animation "d:/ymir work/pc/warrior/general/run.gr2" --time 0.2 --screenshot /tmp/run.png
//! ```
//!
//! With `--animation` the window plays the animation in real time (looping unless `--once`); a screenshot shows the
//! pose at `--time` seconds. `--part` adds a model on the same skeleton (hair), `--attach <bone>=<path>` hangs one
//! on a bone (a weapon).
//!
//! In the window the left mouse button turns the camera, the right or middle button slides it, the wheel zooms;
//! `C` toggles alpha cutout, `R` resets the view, `Esc` closes. The pack folder comes from `HYUNASF_PACK_DIR`
//! (default: the reference client inside the repository), the font from `HYUNASF_FONT` (see `font_discovery`).

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use hyunasf_app::model_scene::ModelScene;
use hyunasf_app::screenshot::write_png;
use hyunasf_app::viewer_options::{USAGE, ViewerOptions};
use hyunasf_render::{FrameOutcome, GpuContext, SurfaceSize};
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

const WINDOW_TITLE: &str = "HyunaSF model görüntüleyici";
/// Camera turn per pixel of mouse movement.
const ROTATION_RADIANS_PER_PIXEL: f32 = 0.006;
/// Wheel "pixels" (touchpads) that count as one zoom step.
const SCROLL_PIXELS_PER_ZOOM_STEP: f32 = 40.0;
/// Longest animation step of one frame: a window that was hidden for a while does not jump ahead.
const MAXIMUM_ANIMATION_STEP_SECONDS: f32 = 0.1;
/// Overlay scale of screenshots: one logical pixel is one pixel.
const SCREENSHOT_SCALE_FACTOR: f32 = 1.0;

/// Which mouse buttons are held, and where the pointer last was.
#[derive(Default)]
struct PointerState {
    rotating: bool,
    panning: bool,
    last_position: Option<PhysicalPosition<f64>>,
}

/// Everything that exists once the window is open.
struct WindowSession {
    window: Arc<Window>,
    context: GpuContext,
    scene: ModelScene,
    pointer: PointerState,
    /// When the previous frame was drawn, to advance the animation by real time.
    last_frame_time: Option<Instant>,
}

impl WindowSession {
    fn open(event_loop: &ActiveEventLoop, options: &ViewerOptions) -> Result<Self> {
        let window = Arc::new(event_loop.create_window(Window::default_attributes().with_title(WINDOW_TITLE).with_inner_size(PhysicalSize::new(options.size.0, options.size.1)))?);
        let size = window.inner_size();
        let context = pollster::block_on(GpuContext::new(window.clone(), SurfaceSize::new(size.width, size.height)))?;
        let scene = ModelScene::open(&context, options)?;
        Ok(Self { window, context, scene, pointer: PointerState::default(), last_frame_time: None })
    }

    fn resize(&mut self, width: u32, height: u32) {
        self.context.resize(SurfaceSize::new(width, height));
        self.scene.viewport_resized(&self.context);
        self.window.request_redraw();
    }

    fn pointer_moved(&mut self, position: PhysicalPosition<f64>) {
        if let Some(last) = self.pointer.last_position.replace(position) {
            let (delta_x, delta_y) = ((position.x - last.x) as f32, (position.y - last.y) as f32);
            if self.pointer.rotating {
                // Dragging right turns the model with the hand (the camera goes the other way); dragging down looks
                // from higher up.
                self.scene.orbit.rotate(-delta_x * ROTATION_RADIANS_PER_PIXEL, delta_y * ROTATION_RADIANS_PER_PIXEL);
            }
            if self.pointer.panning {
                // One surface height of movement slides the view by what the camera sees at the target's distance.
                let visible_fraction = 2.0 * (self.scene.projection().vertical_field_of_view_radians * 0.5).tan() / self.context.size().height as f32;
                self.scene.orbit.pan(-delta_x * visible_fraction, delta_y * visible_fraction);
            }
            if self.pointer.rotating || self.pointer.panning {
                self.window.request_redraw();
            }
        }
    }

    fn scrolled(&mut self, delta: MouseScrollDelta) {
        let steps = match delta {
            MouseScrollDelta::LineDelta(_, lines) => lines,
            MouseScrollDelta::PixelDelta(pixels) => pixels.y as f32 / SCROLL_PIXELS_PER_ZOOM_STEP,
        };
        self.scene.orbit.zoom(steps);
        self.window.request_redraw();
    }

    fn redraw(&mut self) {
        let now = Instant::now();
        if let Some(last_frame_time) = self.last_frame_time.replace(now) {
            self.scene.advance(now.duration_since(last_frame_time).as_secs_f32().min(MAXIMUM_ANIMATION_STEP_SECONDS));
        }
        // The surface may not have been ready (just resized or reconfigured): try again. A playing animation
        // needs the next frame in any case.
        if self.scene.render(&mut self.context, self.window.scale_factor() as f32) == FrameOutcome::Skipped || self.scene.is_animating() {
            self.window.request_redraw();
        } else {
            // Nothing moves until the next input; the pause must not count as animation time.
            self.last_frame_time = None;
        }
    }
}

struct ModelViewerApplication {
    options: ViewerOptions,
    session: Option<WindowSession>,
    /// Why the viewer stopped, when it did not stop by the user's choice.
    failure: Option<anyhow::Error>,
}

impl ApplicationHandler for ModelViewerApplication {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.session.is_some() {
            return;
        }
        match WindowSession::open(event_loop, &self.options) {
            Ok(session) => {
                session.window.request_redraw();
                self.session = Some(session);
            }
            Err(error) => {
                self.failure = Some(error);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _window_id: WindowId, event: WindowEvent) {
        let Some(session) = self.session.as_mut() else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => session.resize(size.width, size.height),
            WindowEvent::ScaleFactorChanged { .. } => session.window.request_redraw(),
            WindowEvent::RedrawRequested => session.redraw(),
            WindowEvent::CursorMoved { position, .. } => session.pointer_moved(position),
            WindowEvent::CursorLeft { .. } => session.pointer.last_position = None,
            WindowEvent::MouseInput { state, button, .. } => {
                let pressed = state == ElementState::Pressed;
                match button {
                    MouseButton::Left => session.pointer.rotating = pressed,
                    MouseButton::Right | MouseButton::Middle => session.pointer.panning = pressed,
                    _ => {}
                }
            }
            WindowEvent::MouseWheel { delta, .. } => session.scrolled(delta),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && !event.repeat => match event.logical_key.as_ref() {
                Key::Named(NamedKey::Escape) => event_loop.exit(),
                Key::Character("c" | "C") => {
                    session.scene.toggle_alpha_cutout();
                    session.window.request_redraw();
                }
                Key::Character("r" | "R") => {
                    session.scene.reset_view();
                    session.window.request_redraw();
                }
                _ => {}
            },
            _ => {}
        }
    }
}

fn run_window(options: ViewerOptions) -> Result<()> {
    let event_loop = EventLoop::new()?;
    let mut application = ModelViewerApplication { options, session: None, failure: None };
    event_loop.run_app(&mut application)?;
    match application.failure {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

/// Draws one frame offscreen and writes it to `screenshot_path`. No window, no event loop.
fn write_screenshot(options: &ViewerOptions, screenshot_path: &Path) -> Result<()> {
    let mut context = pollster::block_on(GpuContext::new_offscreen(SurfaceSize::new(options.size.0, options.size.1)))?;
    let mut scene = ModelScene::open(&context, options)?;
    if scene.render(&mut context, SCREENSHOT_SCALE_FACTOR) != FrameOutcome::Presented {
        bail!("kare çizilemedi");
    }
    let image = context.capture_image()?;
    write_png(&image, screenshot_path)?;
    println!("{} ({}x{}) yazıldı", screenshot_path.display(), image.width, image.height);
    Ok(())
}

fn main() -> Result<()> {
    let options = ViewerOptions::parse(std::env::args().skip(1)).with_context(|| USAGE)?;
    match options.screenshot_path.clone() {
        Some(screenshot_path) => write_screenshot(&options, &screenshot_path),
        None => run_window(options),
    }
}
