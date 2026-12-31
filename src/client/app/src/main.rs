//! The game client: a window that logs in, lists the account's characters and plays one of them in the world.
//!
//! ```text
//! cargo run --release -p hyunasf-app                                      # login screen
//! cargo run --release -p hyunasf-app -- --login <hesap> --password <şifre> --slot 0
//! cargo run --release -p hyunasf-app -- --login <hesap> --password <şifre> --slot 0 --screenshot /tmp/game.png
//! ```
//!
//! The last form opens no window: it plays for a few seconds and writes one picture (automated checks). With `--screenshot`
//! but no account the picture is of the login screen.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use glam::Vec2;
use hyunasf_app::frame_pacer::FramePacer;
use hyunasf_app::game::game_client::{GameClient, Screen};
use hyunasf_app::game::game_options::{GameOptions, ScreenshotRun, USAGE};
use hyunasf_app::game::screens::inventory_screen::InventoryAction;
use hyunasf_app::screenshot::write_png;
use hyunasf_render::{FrameOutcome, GpuContext, SurfaceSize};
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::PhysicalKey;
#[cfg(target_os = "linux")]
use winit::platform::wayland::WindowAttributesExtWayland;
use winit::window::{CursorGrabMode, Window, WindowId};

const WINDOW_TITLE: &str = "HyunaSF";
/// The name window managers know the window by (the Wayland application id), so that their rules can pick it:
/// the desktop's rule makes the window floating instead of tiling it.
#[cfg(target_os = "linux")]
const WINDOW_APPLICATION_NAME: &str = "hyunasf-client";
/// Longest step one frame may simulate, so a stall does not throw the character across the map.
const MAXIMUM_FRAME_SECONDS: f32 = 0.1;
/// Wheel movement reported in pixels (touchpads) per notch of a wheel.
const SCROLL_PIXELS_PER_NOTCH: f32 = 40.0;
/// Step of the windowless run's loop.
const HEADLESS_FRAME: Duration = Duration::from_millis(16);
/// Frames between two scripted input steps: time for the server to answer what a step asked for.
const HEADLESS_FRAMES_PER_INPUT_STEP: u32 = 12;
/// How long the windowless run waits to get into the game before giving up.
const HEADLESS_LOGIN_TIMEOUT: Duration = Duration::from_secs(20);

/// How the window keeps the pointer in place while a mouse button turns the camera.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PointerHold {
    /// The window system itself holds it (Wayland).
    Locked,
    /// It is kept inside the window and put back whenever it moved (X11, which cannot lock it), as the old client does.
    PutBack,
    /// The window system does neither: the hidden pointer wanders, and comes back wherever it got to.
    Wandering,
}

/// Everything that exists once the window is open.
struct WindowSession {
    window: Arc<Window>,
    context: GpuContext,
    client: GameClient,
    last_frame_at: Instant,
    frame_pacer: FramePacer,
    /// How many of the scene's and of the interface's problems are in the log already.
    logged_problem_counts: [usize; 2],
    /// `None` while the pointer is free.
    pointer_hold: Option<PointerHold>,
    /// Whether the window shows the system's pointer.
    is_pointer_shown: bool,
}

impl WindowSession {
    fn open(event_loop: &ActiveEventLoop, options: &GameOptions) -> Result<Self> {
        let attributes = Window::default_attributes().with_title(WINDOW_TITLE).with_inner_size(PhysicalSize::new(options.size.0, options.size.1));
        #[cfg(target_os = "linux")]
        let attributes = attributes.with_name(WINDOW_APPLICATION_NAME, WINDOW_APPLICATION_NAME);
        let window = Arc::new(event_loop.create_window(attributes)?);
        let size = window.inner_size();
        let context = pollster::block_on(GpuContext::new(window.clone(), SurfaceSize::new(size.width, size.height)))?;
        // Which surface format the window got decides how colors reach the screen; worth a line in the log.
        eprintln!("ekran kartı: {}", context.adapter_description());
        let client = GameClient::open(&context, options)?;
        Ok(Self { window, context, client, last_frame_at: Instant::now(), frame_pacer: FramePacer::default(), logged_problem_counts: [0; 2], pointer_hold: None, is_pointer_shown: true })
    }

    fn resize(&mut self, width: u32, height: u32) {
        self.context.resize(SurfaceSize::new(width, height));
        self.client.viewport_resized(&self.context);
    }

    /// Hides and holds the pointer when a mouse button began to turn the camera, and frees it again when that is over.
    fn follow_pointer_hold(&mut self) {
        let is_wanted = self.client.camera_anchor().is_some();
        // The interface draws its own pointer at times (the pincers of the wardrobe); two of them would be one too many.
        let is_pointer_shown = !is_wanted && !self.client.draws_pointer();
        if is_pointer_shown != self.is_pointer_shown {
            self.is_pointer_shown = is_pointer_shown;
            self.window.set_cursor_visible(is_pointer_shown);
        }
        if is_wanted == self.pointer_hold.is_some() {
            return;
        }
        if is_wanted {
            self.pointer_hold = Some(if self.window.set_cursor_grab(CursorGrabMode::Locked).is_ok() {
                PointerHold::Locked
            } else if self.window.set_cursor_grab(CursorGrabMode::Confined).is_ok() {
                PointerHold::PutBack
            } else {
                PointerHold::Wandering
            });
        } else {
            self.pointer_hold = None;
            if let Err(error) = self.window.set_cursor_grab(CursorGrabMode::None) {
                eprintln!("uyarı: fare imleci serbest bırakılamadı: {error}");
            }
        }
    }

    /// The window system says where the pointer is.
    fn pointer_moved(&mut self, position: PhysicalPosition<f64>) {
        if self.pointer_hold == Some(PointerHold::PutBack)
            && let Some(anchor) = self.client.camera_anchor()
            && (Vec2::new(position.x as f32, position.y as f32) - anchor).length() >= 1.0
            && self.window.set_cursor_position(PhysicalPosition::new(anchor.x, anchor.y)).is_err()
        {
            self.pointer_hold = Some(PointerHold::Wandering);
        }
        self.client.pointer_moved(Some(Vec2::new(position.x as f32, position.y as f32)));
    }

    /// One frame: the world advances by the time since the last one, then it is drawn. The next frame
    /// follows by itself ([`GameApplication::about_to_wait`]).
    fn redraw(&mut self) -> Result<()> {
        let now = Instant::now();
        let elapsed_seconds = (now - self.last_frame_at).as_secs_f32().min(MAXIMUM_FRAME_SECONDS);
        self.last_frame_at = now;
        self.frame_pacer.frame_began(now, self.client.frame_rate_limit());
        self.client.update(&self.context, elapsed_seconds);
        self.client.render(&mut self.context, self.window.scale_factor() as f32)?;
        self.log_new_problems();
        Ok(())
    }

    /// Writes the problems noted since the last frame to the log: the screen shows only the newest one and how
    /// many there are.
    fn log_new_problems(&mut self) {
        // The interface's list starts anew with every theme, so its length can fall; nothing is skipped for it.
        for (problems, logged_count) in [self.client.scene().problems.as_slice(), self.client.interface_problems()].into_iter().zip(&mut self.logged_problem_counts) {
            for problem in problems.iter().skip((*logged_count).min(problems.len())) {
                eprintln!("uyarı: {problem}");
            }
            *logged_count = problems.len();
        }
    }
}

struct GameApplication {
    options: GameOptions,
    session: Option<WindowSession>,
    /// Why the game stopped, when it did not stop by the player's choice.
    failure: Option<anyhow::Error>,
}

impl ApplicationHandler for GameApplication {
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
            WindowEvent::RedrawRequested => {
                if let Err(error) = session.redraw() {
                    self.failure = Some(error);
                    event_loop.exit();
                }
            }
            WindowEvent::CursorMoved { position, .. } => session.pointer_moved(position),
            WindowEvent::CursorLeft { .. } => session.client.pointer_moved(None),
            WindowEvent::MouseInput { state, button, .. } => session.client.mouse_button_changed(button, state == ElementState::Pressed),
            WindowEvent::MouseWheel { delta, .. } => session.client.scrolled(match delta {
                MouseScrollDelta::LineDelta(_, lines) => lines,
                MouseScrollDelta::PixelDelta(pixels) => pixels.y as f32 / SCROLL_PIXELS_PER_NOTCH,
            }),
            WindowEvent::Focused(false) => session.client.focus_lost(),
            WindowEvent::KeyboardInput { event, .. } => {
                let pressed = event.state == ElementState::Pressed;
                // Held keys repeat: movement keys must not be "pressed" again, but text and backspace repeat.
                if let PhysicalKey::Code(key) = event.physical_key
                    && (!event.repeat || key == winit::keyboard::KeyCode::Backspace)
                {
                    session.client.key_changed(key, pressed);
                }
                if pressed && let Some(text) = &event.text {
                    session.client.text_typed(text);
                }
            }
            _ => {}
        }
        // A button, a lost focus or a message of the server may have begun or ended a turn of the camera.
        session.follow_pointer_hold();
    }

    /// Every event has been handled. The game always wants a next frame (the server's world keeps moving): at once, or
    /// when the player's frame rate limit lets it. Events that arrive during the wait are handled right away.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        if session.client.is_exit_requested() {
            event_loop.exit();
            return;
        }
        match session.frame_pacer.wait_until(Instant::now()) {
            Some(next_frame_at) => event_loop.set_control_flow(ControlFlow::WaitUntil(next_frame_at)),
            None => {
                event_loop.set_control_flow(ControlFlow::Wait);
                session.window.request_redraw();
            }
        }
    }

    /// The mouse itself moved: that turns the camera, for the pointer is held in place meanwhile.
    fn device_event(&mut self, _event_loop: &ActiveEventLoop, _device_id: DeviceId, event: DeviceEvent) {
        if let (Some(session), DeviceEvent::MouseMotion { delta: (right, down) }) = (self.session.as_mut(), event) {
            session.client.mouse_moved(Vec2::new(right as f32, down as f32));
        }
    }
}

fn run_window(options: GameOptions) -> Result<()> {
    let event_loop = EventLoop::new()?;
    let mut application = GameApplication { options, session: None, failure: None };
    event_loop.run_app(&mut application)?;
    match application.failure {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

/// Plays without a window: logs in, enters the game, stays for a while (walking when asked to), draws one frame
/// and writes it to the run's path.
fn run_screenshot(options: &GameOptions, run: &ScreenshotRun) -> Result<()> {
    let mut context = pollster::block_on(GpuContext::new_offscreen(SurfaceSize::new(options.size.0, options.size.1)))?;
    let mut client = GameClient::open(&context, options)?;

    let started = Instant::now();
    while *client.screen() != Screen::Playing {
        if *client.screen() == Screen::Login {
            // Back at the login screen: the attempt failed; draw it so the picture shows why.
            write_frame(&mut client, &mut context, &run.path)?;
            bail!("oyuna girilemedi (neden, yazılan görüntüde: {})", run.path.display());
        }
        if started.elapsed() > HEADLESS_LOGIN_TIMEOUT {
            bail!("oyuna giriş {} saniyede tamamlanmadı", HEADLESS_LOGIN_TIMEOUT.as_secs());
        }
        std::thread::sleep(HEADLESS_FRAME);
        client.update(&context, HEADLESS_FRAME.as_secs_f32());
    }
    let start_position = client.scene().player_position().context("oyundaki karakterin konumu yok")?;
    if let Some([offset_x, offset_y]) = run.walk_offset {
        client.walk_to(start_position + Vec2::new(offset_x, offset_y));
    }
    client.scrolled(run.zoom_notches);
    client.set_automatic_attack(run.attack);
    client.set_automatic_pickup(run.pickup);
    if run.open_inventory {
        client.toggle_inventory();
    }
    if run.open_character {
        client.toggle_character();
    }
    if let Some(chat_line) = &run.chat_line {
        client.say(chat_line.clone());
    }
    // A warp shows the loading screen for a moment; only the login screen means the session is over.
    let entered = Instant::now();
    let (mut item_to_use, mut item_to_drop, mut drop_answer, mut input_steps) = (run.use_item_cell, run.drop_item_cell, run.drop_answer, run.input_steps.clone());
    let mut skill_to_use = run.use_skill_vnum;
    while entered.elapsed().as_secs_f32() < run.seconds && *client.screen() != Screen::Login {
        // Half way through: the items have arrived by then, and the answer has time to arrive too.
        if entered.elapsed().as_secs_f32() >= run.seconds * 0.5
            && let Some(cell) = item_to_use.take()
        {
            client.act_on_inventory(InventoryAction::UseItem { cell });
        }
        if entered.elapsed().as_secs_f32() >= run.seconds * 0.5
            && let Some(vnum) = skill_to_use.take()
        {
            client.use_skill_on_nearest(vnum);
        }
        if entered.elapsed().as_secs_f32() >= run.seconds * 0.5
            && let Some(cell) = item_to_drop.take()
        {
            client.ask_to_drop_item(cell, None);
            println!("yere atma: hücre {cell} için soru {}", if client.is_item_drop_asked() { "açıldı" } else { "açılmadı (hücrede eşya yok ya da soru penceresi okunamadı)" });
        }
        // Later than the question, so that the frames in between show it.
        if entered.elapsed().as_secs_f32() >= run.seconds * 0.75
            && let Some(answer) = drop_answer.take()
        {
            client.answer_item_drop(answer);
        }
        // The user's own hands, one step at a time: every step sees the screens as the step before left them.
        if entered.elapsed().as_secs_f32() >= run.seconds * 0.5 && !input_steps.is_empty() {
            apply_input_steps(&mut client, &mut context, run)?;
            input_steps.clear();
        }
        std::thread::sleep(HEADLESS_FRAME);
        client.update(&context, HEADLESS_FRAME.as_secs_f32());
    }
    if let Some([x, y]) = run.pointer {
        // The parts get their places with the first frame; only then can the pointer be said to rest on one.
        write_frame(&mut client, &mut context, &run.path)?;
        client.pointer_moved(Some(Vec2::new(x, y)));
        client.update(&context, HEADLESS_FRAME.as_secs_f32());
    }
    if run.switch_theme {
        // The first frame prepares the starting theme's drawing; the picture must show none of it.
        write_frame(&mut client, &mut context, &run.path)?;
        client.switch_to_next_theme();
        client.update(&context, HEADLESS_FRAME.as_secs_f32());
    }
    write_frame(&mut client, &mut context, &run.path)?;
    let scene = client.scene();
    let end_position = scene.player_position().unwrap_or(start_position);
    println!("{} yazıldı · harita {} · başlangıç ({:.0}, {:.0}) · bitiş ({:.0}, {:.0}) · çevrede {} varlık · {} uyarı", run.path.display(), scene.map_name().unwrap_or("?"), start_position.x, start_position.y, end_position.x, end_position.y, scene.state.actor_count().saturating_sub(1), scene.problems.len());
    if let Some(facing) = scene.facing_summary() {
        println!("yön: {facing}");
    }
    println!("geçiş: {}", scene.fade_summary());
    println!("efekt: {}", scene.affect_effect_summary());
    println!("geçici efekt: {}", scene.passing_effect_summary());
    println!("uçan nesne: {}", scene.flying_object_summary());
    println!("hızlı erişim: {}", client.quick_slot_summary());
    println!("hedef tahtası: {}", client.target_board_summary());
    println!("ejderha taşları: {}", client.dragon_soul_summary());
    println!("dükkân: {}", client.shop_summary());
    println!("depo: {}", client.storage_summary());
    println!("sandık: {}", client.chest_summary());
    println!("gardırop: {}", client.wardrobe_summary());
    println!("takas: {}", client.trade_summary());
    println!("grup: {}", client.party_summary());
    println!("sohbet: {}", client.chat_summary());
    println!("fısıltı: {}", client.whisper_summary());
    println!("fare: {}", client.mouse_summary());
    println!("mini harita: {}", client.mini_map_summary());
    println!("büyük harita: {}", client.area_map_summary());
    println!("wiki: {}", client.wiki_summary());
    let combat = scene.combat_statistics;
    println!("dövüş: {} savurma · {} vuruş bildirildi · {} ok atıldı (en uzağı {} cm) · {} atış reddi · {} hasar sayısı (verilen) · {} hasar sayısı (alınan) · {} ölüm görüldü · can {} / {}{}", combat.swings_started, combat.hits_reported, combat.arrows_shot, combat.farthest_shot, combat.shots_refused, combat.damage_numbers_dealt, combat.damage_numbers_taken, combat.deaths_seen, scene.state.status.hit_points, scene.state.status.maximum_hit_points, if scene.is_player_dead() { " · karakter öldü" } else { "" });
    // Also when a skill was used another way than by `--use-skill` (the key of a quick slot, a click).
    let skills = scene.skill_statistics;
    if run.use_skill_vnum.is_some() || skills != Default::default() {
        let (vnum, rest_seconds) = run.use_skill_vnum.map_or_else(|| ("?".to_owned(), 0.0), |vnum| (vnum.to_string(), scene.skill_cooldown_seconds(vnum)));
        println!("beceri: {vnum} · {} kullanım başladı · {} yaklaşma bekliyor · {} reddedildi{} · {} kapatma · {} vuruş bildirildi · {} atış · bekleme {:.1} sn · SP {} / {}{}", skills.uses_started, skills.uses_reserved, skills.uses_refused, scene.last_skill_refusal.map(|refusal| format!(" ({refusal:?})")).unwrap_or_default(), skills.uses_switched_off, skills.hits_reported, skills.shots_fired, rest_seconds, scene.state.status.spell_points, scene.state.status.maximum_spell_points, if run.use_skill_vnum.is_some_and(|vnum| scene.is_skill_switched_on(vnum)) { " · açık" } else { "" });
    }
    // Also when an emotion was asked for by a typed command (`--say /clap`).
    let emotions = scene.emotion_statistics;
    if emotions != Default::default() || scene.player_emotions_shown() > 0 {
        println!("duygu: {} istendi · {} hedefsiz · {} izin verildi · karakter {} duygu gösterdi", emotions.emotions_asked, emotions.emotions_without_partner, emotions.allowances_given, scene.player_emotions_shown());
    }
    let quests = scene.state.quests().quests();
    if !quests.is_empty() {
        let listed: Vec<String> = quests.iter().map(|quest| format!("[{}] {}{}", quest.shown_category(), quest.title, if quest.counter_name.is_empty() { String::new() } else { format!(" ({}: {})", quest.counter_name, quest.counter_value) })).collect();
        println!("görevler: {} · {}", quests.len(), listed.join(" · "));
    }
    println!("görev konuşması: {} · {} NPC tıklaması", client.quest_talk_summary(), scene.actor_clicks_sent);
    let ground_items = scene.ground_item_statistics;
    let lying_now: Vec<String> = scene.state.ground_items().map(|item| format!("{}{}", scene.ground_item_name(item), if item.owner_name.is_empty() { String::new() } else { format!(" ({})", item.owner_name) })).collect();
    println!("eşya: {} yerde görüldü · {} alma isteği · {} yerden kalktı · şu an yerde {}{} · yang {}", ground_items.items_seen, ground_items.pickups_requested, ground_items.items_removed, lying_now.len(), if lying_now.is_empty() { String::new() } else { format!(": {}", lying_now.join(", ")) }, scene.state.status.gold);
    // The click on something lying on the ground has to find it (its box or its name).
    if let Some(item) = scene.state.ground_items().next() {
        match scene.ground_item_screen_position(&context, item.vid).map(|screen_position| (screen_position, scene.pick_ground_item(&context, screen_position))) {
            Some((screen_position, Some(picked))) => println!("eşya seçimi: vid {} ekranda ({:.0}, {:.0}); oraya tıklamak vid {picked} seçiyor", item.vid, screen_position.x, screen_position.y),
            Some((screen_position, None)) => println!("eşya seçimi: vid {} ekranda ({:.0}, {:.0}); oraya tıklamak hiçbir eşyayı seçmedi", item.vid, screen_position.x, screen_position.y),
            None => println!("eşya seçimi: vid {} görüş alanında değil", item.vid),
        }
    }
    // The click a player would make: the ray through the nearest opponent's place on the screen has to find an
    // actor (that one, or one standing in front of it).
    if let Some(nearest) = scene.nearest_opponent() {
        match scene.actor_screen_position(&context, nearest) {
            Some(screen_position) => match scene.pick_actor(&context, screen_position) {
                Some(picked) => println!("seçim: en yakın canavar (vid {nearest}) ekranda ({:.0}, {:.0}); oraya tıklamak vid {picked} seçiyor{}", screen_position.x, screen_position.y, if picked == nearest { "" } else { " (önünde duran başka bir varlık)" }),
                None => println!("seçim: en yakın canavarın (vid {nearest}) ekrandaki yerine tıklamak hiçbir varlığı seçmedi"),
            },
            None => println!("seçim: en yakın canavar (vid {nearest}) görüş alanında değil"),
        }
    }
    if let Some(summary) = scene.player_look_summary() {
        println!("karakter: {summary}");
    }
    let mut owned_items: Vec<_> = scene.state.owned_items().collect();
    owned_items.sort_by_key(|item| item.place);
    let described: Vec<String> = owned_items.iter().map(|item| format!("{}:{} = {} x{}", item.place.window, item.place.cell, item.vnum, item.properties.count)).collect();
    println!("envanter: {} eşya{}{}", described.len(), if described.is_empty() { "" } else { " · pencere:hücre = vnum xadet · " }, described.join(", "));
    let shown = |is_shown: bool| if is_shown { "açık" } else { "kapalı" };
    let special_inventory = client.shown_special_inventory_page().map_or("kapalı".to_owned(), |(category, page)| format!("açık ({category:?}, sayfa {})", page + 1));
    println!("arayüz: tema {} · envanter {} · özel envanter {special_inventory} · karakter penceresi {} · {} uyarı", client.theme_name(), shown(client.is_inventory_shown()), shown(client.is_character_shown()), client.interface_problems().len());
    println!("karakter: {}", client.scene().character_summary());
    for problem in scene.problems.iter().chain(client.interface_problems()) {
        println!("uyarı: {problem}");
    }
    Ok(())
}

/// Does the steps of `--input` one after the other: every step sees the screens as the step before left them.
fn apply_input_steps(client: &mut GameClient, context: &mut GpuContext, run: &ScreenshotRun) -> Result<()> {
    for step in &run.input_steps {
        write_frame(client, context, &run.path)?;
        step.apply(client, context);
        let frames_to_wait = (step.wait_seconds() / HEADLESS_FRAME.as_secs_f32()).ceil() as u32;
        for _ in 0..HEADLESS_FRAMES_PER_INPUT_STEP + frames_to_wait {
            std::thread::sleep(HEADLESS_FRAME);
            client.update(context, HEADLESS_FRAME.as_secs_f32());
        }
    }
    println!("girdi: {} adım uygulandı", run.input_steps.len());
    Ok(())
}

/// Shows the login screen without a window for the run's time, with the steps of `--input` done half way through, and
/// writes one frame to the run's path. The steps may well log in: the picture then shows what came after.
fn run_login_screenshot(options: &GameOptions, run: &ScreenshotRun) -> Result<()> {
    let mut context = pollster::block_on(GpuContext::new_offscreen(SurfaceSize::new(options.size.0, options.size.1)))?;
    let mut client = GameClient::open(&context, options)?;
    let wait_half = |client: &mut GameClient, context: &GpuContext| {
        let started = Instant::now();
        while started.elapsed().as_secs_f32() < run.seconds * 0.5 {
            std::thread::sleep(HEADLESS_FRAME);
            client.update(context, HEADLESS_FRAME.as_secs_f32());
        }
    };
    wait_half(&mut client, &context);
    apply_input_steps(&mut client, &mut context, run)?;
    wait_half(&mut client, &context);
    if run.switch_theme {
        write_frame(&mut client, &mut context, &run.path)?;
        client.switch_to_next_theme();
        client.update(&context, HEADLESS_FRAME.as_secs_f32());
    }
    write_frame(&mut client, &mut context, &run.path)?;
    println!("{} yazıldı · tema {}", run.path.display(), client.theme_name());
    println!("menü: {}", client.menu_summary());
    let place = match client.screen() {
        Screen::Login => "giriş ekranı".to_owned(),
        Screen::Connecting => "bağlanıyor".to_owned(),
        Screen::CharacterSelection => "karakter seçimi".to_owned(),
        Screen::Loading => "karakter yükleniyor".to_owned(),
        Screen::Playing => "oyun".to_owned(),
    };
    println!("ekran: {place}{}", if client.is_exit_requested() { " · çıkış istendi" } else { "" });
    for problem in client.scene().problems.iter().chain(client.interface_problems()) {
        println!("uyarı: {problem}");
    }
    Ok(())
}

fn write_frame(client: &mut GameClient, context: &mut GpuContext, path: &Path) -> Result<()> {
    if client.render(context, 1.0)? != FrameOutcome::Presented {
        bail!("kare çizilemedi");
    }
    write_png(&context.capture_image()?, path)
}

fn main() -> Result<()> {
    let options = GameOptions::parse(std::env::args().skip(1)).context(USAGE)?;
    match &options.screenshot {
        Some(run) if options.credentials.is_none() => run_login_screenshot(&options, run),
        Some(run) => run_screenshot(&options, run),
        None => run_window(options),
    }
}
