//! A screen without a window for the tests of the drawing code: frames with made-up mouse and keyboard input.

use std::cell::Cell;

use eframe::egui;

use super::theme;

pub struct TestScreen {
    context: egui::Context,
    time: Cell<f64>,
}

impl TestScreen {
    pub fn new() -> Self {
        let context = egui::Context::default();
        theme::install_fonts(&context);
        theme::apply(&context, true);
        Self { context, time: Cell::new(0.0) }
    }

    /// Draws one frame, a second after the one before.
    pub fn frame(&self, events: Vec<egui::Event>, draw: impl FnMut(&mut egui::Ui)) {
        self.time.set(self.time.get() + 1.0);
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0))), time: Some(self.time.get()), events, ..Default::default() };
        // Nothing is shown, so the textures have nowhere to go.
        self.context.run_ui(input, draw).textures_delta.clear();
    }

    pub fn click(position: egui::Pos2) -> Vec<egui::Event> {
        let button = |pressed| egui::Event::PointerButton { pos: position, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        vec![egui::Event::PointerMoved(position), button(true), button(false)]
    }

    pub fn press(key: egui::Key) -> Vec<egui::Event> {
        [true, false].map(|pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE }).to_vec()
    }
}
