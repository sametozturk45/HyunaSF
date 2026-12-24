//! Shows a map's terrain from the client packs, in a window with a free camera or (with `--screenshot`) as a PNG
//! file without opening any window.
//!
//! ```text
//! cargo run -p hyunasf-app --bin map_viewer -- metin2_map_a1
//! cargo run -p hyunasf-app --bin map_viewer -- metin2_map_a1 --screenshot /tmp/a1.png --camera 51200,64000,3000,0,-25
//! ```
//!
//! In the window `W`/`A`/`S`/`D` fly, `Q`/`E` sink and rise, `Shift` flies faster, dragging with the left mouse
//! button looks around, `Esc` closes.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use hyunasf_app::map_scene::MapScene;
use hyunasf_app::map_viewer_options::{MapViewerOptions, USAGE};
use hyunasf_app::screenshot::write_png;
use hyunasf_render::{FrameOutcome, GpuContext, SurfaceSize};
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

const WINDOW_TITLE: &str = "HyunaSF harita görüntüleyici";
/// Camera turn per pixel of mouse movement.
const ROTATION_RADIANS_PER_PIXEL: f32 = 0.004;
/// Flying speed in world units (centimetres) per second.
const FLY_SPEED: f32 = 3000.0;
const FAST_FLY_MULTIPLIER: f32 = 6.0;
/// Longest step one frame may simulate, so a stall does not throw the camera across the map.
const MAXIMUM_FRAME_SECONDS: f32 = 0.1;
/// Overlay scale of screenshots: one logical pixel is one pixel.
const SCREENSHOT_SCALE_FACTOR: f32 = 1.0;
/// How long the effects have played in a screenshot: three seconds, in steps as long as a frame.
const SCREENSHOT_EFFECT_STEPS: usize = 180;
const SCREENSHOT_EFFECT_STEP_SECONDS: f32 = 1.0 / 60.0;

/// +1 when only `positive` is held, -1 when only `negative` is, otherwise 0.
fn axis(held_keys: &HashSet<KeyCode>, positive: KeyCode, negative: KeyCode) -> f32 {
    f32::from(i8::from(held_keys.contains(&positive)) - i8::from(held_keys.contains(&negative)))
}

/// Everything that exists once the window is open.
struct WindowSession {
    window: Arc<Window>,
    context: GpuContext,
    scene: MapScene,
    held_keys: HashSet<KeyCode>,
    looking: bool,
    last_pointer_position: Option<PhysicalPosition<f64>>,
    last_frame_at: Instant,
}

impl WindowSession {
    fn open(event_loop: &ActiveEventLoop, options: &MapViewerOptions) -> Result<Self> {
        let window = Arc::new(event_loop.create_window(Window::default_attributes().with_title(WINDOW_TITLE).with_inner_size(PhysicalSize::new(options.size.0, options.size.1)))?);
        let size = window.inner_size();
        let context = pollster::block_on(GpuContext::new(window.clone(), SurfaceSize::new(size.width, size.height)))?;
        let scene = MapScene::open(&context, options)?;
        Ok(Self { window, context, scene, held_keys: HashSet::new(), looking: false, last_pointer_position: None, last_frame_at: Instant::now() })
    }

    fn resize(&mut self, width: u32, height: u32) {
        self.context.resize(SurfaceSize::new(width, height));
        self.scene.viewport_resized(&self.context);
        self.window.request_redraw();
    }

    fn key_changed(&mut self, key: KeyCode, pressed: bool) {
        if pressed {
            // Start timing from now, so the first step after a pause is not a jump.
            if self.held_keys.is_empty() {
                self.last_frame_at = Instant::now();
            }
            self.held_keys.insert(key);
        } else {
            self.held_keys.remove(&key);
        }
        self.window.request_redraw();
    }

    fn pointer_moved(&mut self, position: PhysicalPosition<f64>) {
        if let Some(last) = self.last_pointer_position.replace(position)
            && self.looking
        {
            // Dragging right looks right (yaw grows to the left); dragging down looks down.
            self.scene.camera.rotate(-(position.x - last.x) as f32 * ROTATION_RADIANS_PER_PIXEL, -(position.y - last.y) as f32 * ROTATION_RADIANS_PER_PIXEL);
            self.window.request_redraw();
        }
    }

    /// Plays the effects and moves the camera by the held keys for the time since the last frame. Returns whether
    /// anything moved.
    fn advance(&mut self) -> bool {
        let now = Instant::now();
        let seconds = (now - self.last_frame_at).as_secs_f32().min(MAXIMUM_FRAME_SECONDS);
        self.last_frame_at = now;
        let forward = axis(&self.held_keys, KeyCode::KeyW, KeyCode::KeyS);
        let right = axis(&self.held_keys, KeyCode::KeyD, KeyCode::KeyA);
        let up = axis(&self.held_keys, KeyCode::KeyE, KeyCode::KeyQ);
        let effects_play = self.scene.advance_effects(seconds);
        if forward == 0.0 && right == 0.0 && up == 0.0 {
            return effects_play;
        }
        let fast = self.held_keys.contains(&KeyCode::ShiftLeft) || self.held_keys.contains(&KeyCode::ShiftRight);
        let distance = FLY_SPEED * if fast { FAST_FLY_MULTIPLIER } else { 1.0 } * seconds;
        self.scene.fly(forward * distance, right * distance, up * distance);
        true
    }

    fn redraw(&mut self) -> Result<()> {
        let moving = self.advance();
        let outcome = self.scene.render(&mut self.context, self.window.scale_factor() as f32)?;
        // Keep drawing while flying or while an effect is in view; otherwise only when something changes. A skipped frame is tried again.
        if moving || outcome == FrameOutcome::Skipped {
            self.window.request_redraw();
        }
        Ok(())
    }
}

struct MapViewerApplication {
    options: MapViewerOptions,
    session: Option<WindowSession>,
    /// Why the viewer stopped, when it did not stop by the user's choice.
    failure: Option<anyhow::Error>,
}

impl ApplicationHandler for MapViewerApplication {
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
            WindowEvent::RedrawRequested => {
                if let Err(error) = session.redraw() {
                    self.failure = Some(error);
                    event_loop.exit();
                }
            }
            WindowEvent::CursorMoved { position, .. } => session.pointer_moved(position),
            WindowEvent::CursorLeft { .. } => session.last_pointer_position = None,
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => session.looking = state == ElementState::Pressed,
            WindowEvent::Focused(false) => session.held_keys.clear(),
            WindowEvent::KeyboardInput { event, .. } if !event.repeat => match event.physical_key {
                PhysicalKey::Code(KeyCode::Escape) => event_loop.exit(),
                PhysicalKey::Code(key) => session.key_changed(key, event.state == ElementState::Pressed),
                PhysicalKey::Unidentified(_) => {}
            },
            _ => {}
        }
    }
}

fn run_window(options: MapViewerOptions) -> Result<()> {
    let event_loop = EventLoop::new()?;
    let mut application = MapViewerApplication { options, session: None, failure: None };
    event_loop.run_app(&mut application)?;
    match application.failure {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

/// Draws one frame offscreen and writes it to `screenshot_path`. No window, no event loop.
fn write_screenshot(options: &MapViewerOptions, screenshot_path: &Path) -> Result<()> {
    let started = Instant::now();
    let mut context = pollster::block_on(GpuContext::new_offscreen(SurfaceSize::new(options.size.0, options.size.1)))?;
    let mut scene = MapScene::open(&context, options)?;
    // An effect that has just begun shows nothing yet.
    for _ in 0..SCREENSHOT_EFFECT_STEPS {
        scene.advance_effects(SCREENSHOT_EFFECT_STEP_SECONDS);
    }
    if scene.render(&mut context, SCREENSHOT_SCALE_FACTOR)? != FrameOutcome::Presented {
        bail!("kare çizilemedi");
    }
    let image = context.capture_image()?;
    write_png(&image, screenshot_path)?;
    println!("{} ({}x{}) yazıldı · {} · toplam {:.0} ms", screenshot_path.display(), image.width, image.height, scene.load_summary(), started.elapsed().as_secs_f64() * 1000.0);
    for problem in scene.problems() {
        println!("uyarı: {problem}");
    }
    Ok(())
}

fn main() -> Result<()> {
    let options = MapViewerOptions::parse(std::env::args().skip(1)).with_context(|| USAGE)?;
    match options.screenshot_path.clone() {
        Some(screenshot_path) => write_screenshot(&options, &screenshot_path),
        None => run_window(options),
    }
}
