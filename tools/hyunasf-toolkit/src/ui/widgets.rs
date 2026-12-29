//! The building blocks every page is made of: stone cards, badges, filter chips, statistic tiles, buttons, the search
//! field, loading skeletons and empty states. They only draw; colours and distances come from [`super::theme`].

use eframe::egui::{self, Align2, Color32, CornerRadius, Rect, Response, RichText, Sense, Stroke, StrokeKind, Vec2};
use eframe::epaint::Shape;

use super::icons::{self, Icon};
use super::ornaments;
use super::theme::{self, ButtonColors, Gradient, Palette, spacing, text_size};

/// The meaning a badge or a status mark carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Accent,
    Success,
    Warning,
    Danger,
}

impl Tone {
    pub fn color(self, palette: &Palette) -> Color32 {
        match self {
            Self::Neutral => palette.text_muted,
            Self::Accent => palette.accent,
            Self::Success => palette.success,
            Self::Warning => palette.warning,
            Self::Danger => palette.danger,
        }
    }
}

/// Draws `add_contents` on a stone window with bronze corners, as the game draws its windows. The stone is painted
/// under the content once its size is known.
pub fn stone_panel<R>(ui: &mut egui::Ui, margin: egui::Margin, add_contents: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<R> {
    let palette = Palette::of(ui);
    let background = ui.painter().add(Shape::Noop);
    let response = egui::Frame::new().inner_margin(margin).show(ui, add_contents);
    let rect = response.response.rect;
    let shapes = vec![ornaments::stone_window(&palette, rect, 18), ornaments::corners(ui.ctx(), rect, 1.0)];
    ui.painter().set(background, Shape::Vec(shapes));
    response
}

/// A card that takes the whole available width.
pub fn card<R>(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    stone_panel(ui, egui::Margin::same(20), |ui| {
        ui.set_width(ui.available_width());
        add_contents(ui)
    })
    .inner
}

/// A sunken area (`.well` of the theme): behind icons, lists inside a card, inputs.
pub fn paint_well(ui: &egui::Ui, rect: Rect) {
    let palette = Palette::of(ui);
    ui.painter().rect(rect, CornerRadius::ZERO, palette.well, Stroke::new(1.0, palette.well_border), StrokeKind::Inside);
}

/// A round medallion with a bronze rim, tinted with `color`: behind status marks and mob emblems.
pub fn paint_medallion(ui: &egui::Ui, center: egui::Pos2, radius: f32, color: Color32) {
    let palette = Palette::of(ui);
    ui.painter().circle(center, radius, palette.tint(color), Stroke::new(1.5, palette.ornament));
    ui.painter().circle_stroke(center, radius - 2.5, Stroke::new(1.0, palette.well));
}

fn lerp_gradient(from: Gradient, to: Gradient, amount: f32) -> Gradient {
    Gradient { top: lerp_color(from.top, to.top, amount), bottom: lerp_color(from.bottom, to.bottom, amount) }
}

/// The animated interaction state of a clickable area. Every hand drawn control derives its colours from this one
/// type, so hover, pressed, keyboard focus and disabled look the same everywhere.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Interaction {
    /// 0 = not under the pointer, 1 = hovered (animated).
    pub hover: f32,
    /// 0 = released, 1 = held down (animated).
    pub press: f32,
    /// The control has the keyboard focus (Tab); Enter / Space activate it.
    pub focused: bool,
    pub enabled: bool,
}

impl Interaction {
    pub fn of(ui: &egui::Ui, response: &Response) -> Self {
        let enabled = ui.is_enabled();
        let hover = ui.ctx().animate_bool_with_time(response.id.with("hover"), enabled && (response.hovered() || response.has_focus()), 0.1);
        let press = ui.ctx().animate_bool_with_time(response.id.with("press"), enabled && response.is_pointer_button_down_on(), 0.05);
        Self { hover, press, focused: enabled && response.has_focus(), enabled }
    }

    /// Blends `rest` to `hovered` to `pressed` by the state.
    pub fn blend(&self, rest: Color32, hovered: Color32, pressed: Color32) -> Color32 {
        lerp_color(lerp_color(rest, hovered, self.hover), pressed, self.press)
    }

    /// The fill of a quiet control that rests on `rest`.
    pub fn quiet_fill(&self, palette: &Palette, rest: Color32) -> Color32 {
        self.blend(rest, palette.surface_hover, palette.surface_pressed)
    }

    /// The border of a quiet control: thin line at rest, bronze when hovered or pressed.
    pub fn quiet_border(&self, palette: &Palette) -> Color32 {
        lerp_color(palette.border, palette.accent, (self.hover * 0.7 + self.press * 0.3).min(1.0))
    }

    /// The colour run of a button.
    pub fn button_gradient(&self, colors: &ButtonColors) -> Gradient {
        lerp_gradient(lerp_gradient(colors.rest, colors.hovered, self.hover), colors.pressed, self.press)
    }

    /// Paints a button's body: `.chip` / `.primary` of the theme, faded when disabled.
    pub fn paint_button(&self, ui: &egui::Ui, rect: Rect, colors: &ButtonColors) {
        let strength = if self.enabled { 1.0 } else { 0.45 };
        let run = self.button_gradient(colors);
        let run = Gradient { top: run.top.gamma_multiply(strength), bottom: run.bottom.gamma_multiply(strength) };
        ui.painter().add(ornaments::gradient(rect, run));
        ui.painter().rect_stroke(rect, CornerRadius::ZERO, Stroke::new(1.0, lerp_color(colors.border, colors.border_hovered, self.hover.max(self.press)).gamma_multiply(strength)), StrokeKind::Inside);
    }

    /// The rectangle to paint in: a pressed control sinks in by a pixel.
    pub fn pressed_rect(&self, rect: Rect) -> Rect {
        rect.shrink(self.press)
    }

    /// Draws the keyboard focus outline around `rect`.
    pub fn paint_focus_ring(&self, ui: &egui::Ui, rect: Rect) {
        if self.focused {
            let palette = Palette::of(ui);
            ui.painter().rect_stroke(rect.expand(2.0), CornerRadius::ZERO, Stroke::new(theme::FOCUS_RING_WIDTH, palette.accent), StrokeKind::Outside);
        }
    }

    /// Gives the response the pointer cursor of a clickable control (not when disabled).
    pub fn finish(&self, response: Response) -> Response {
        if self.enabled { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response.on_hover_cursor(egui::CursorIcon::NotAllowed) }
    }
}

/// Paints the background of a hand drawn clickable card (galleries, tiles) with its interaction states.
pub fn paint_card_background(ui: &egui::Ui, rect: Rect, response: &Response) {
    paint_selectable_card_background(ui, rect, response, false);
}

/// [`paint_card_background`] for a card that can be the selected one (keyboard cursor of a gallery). The bronze corners
/// appear under the pointer; the selected card reddens.
pub fn paint_selectable_card_background(ui: &egui::Ui, rect: Rect, response: &Response, selected: bool) {
    let palette = Palette::of(ui);
    let interaction = Interaction::of(ui, response);
    let run = interaction.button_gradient(&ButtonColors { rest: palette.stone, ..palette.chip });
    let run = if selected { lerp_gradient(run, Gradient { top: palette.selected, bottom: palette.stone.bottom }, 0.8) } else { run };
    ui.painter().add(ornaments::gradient(rect, run));
    let border = if selected { palette.ember } else { interaction.quiet_border(&palette) };
    ui.painter().rect_stroke(rect, CornerRadius::ZERO, Stroke::new(1.0, border), StrokeKind::Inside);
    if interaction.hover > 0.0 || selected {
        ui.painter().add(ornaments::corners(ui.ctx(), rect, if selected { 1.0 } else { interaction.hover }));
    }
    interaction.paint_focus_ring(ui, rect);
}

pub fn lerp_color(from: Color32, to: Color32, amount: f32) -> Color32 {
    let amount = amount.clamp(0.0, 1.0);
    let channel = |from: u8, to: u8| (f32::from(from) + (f32::from(to) - f32::from(from)) * amount).round() as u8;
    Color32::from_rgba_premultiplied(channel(from.r(), to.r()), channel(from.g(), to.g()), channel(from.b(), to.b()), channel(from.a(), to.a()))
}

/// Title and subtitle at the top of a page.
pub fn page_header(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    let palette = Palette::of(ui);
    ui.label(RichText::new(title).font(theme::semibold(text_size::PAGE_TITLE)).color(palette.text_bright));
    if !subtitle.is_empty() {
        ui.label(RichText::new(subtitle).font(theme::regular(text_size::BODY)).color(palette.text_muted));
    }
    divider(ui);
    ui.add_space(spacing::SMALL);
}

/// The line with a gem that parts a title from what follows.
pub fn divider(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 11.0), Sense::hover());
    ui.painter().add(ornaments::divider(ui.ctx(), rect));
}

pub fn section_title(ui: &mut egui::Ui, title: &str) {
    let palette = Palette::of(ui);
    ui.label(RichText::new(title).font(theme::semibold(text_size::SECTION_TITLE)).color(palette.accent));
}

/// Size a badge with `text` takes.
fn badge_size(ui: &egui::Ui, text: &str) -> (std::sync::Arc<egui::Galley>, Vec2) {
    let galley = ui.painter().layout_no_wrap(text.to_string(), theme::medium(text_size::TINY), Color32::PLACEHOLDER);
    let size = egui::vec2(galley.size().x + 16.0, 22.0);
    (galley, size)
}

/// Paints a badge at `left_center` and returns its width (for hand laid out cards).
pub fn paint_badge(ui: &egui::Ui, left_center: egui::Pos2, text: &str, tone: Tone) -> f32 {
    let palette = Palette::of(ui);
    let (galley, size) = badge_size(ui, text);
    let rect = Rect::from_min_size(egui::pos2(left_center.x, left_center.y - size.y / 2.0), size);
    let color = tone.color(&palette);
    let fill = if tone == Tone::Neutral { palette.surface_raised } else { palette.tint(color) };
    ui.painter().rect(rect, CornerRadius::ZERO, fill, Stroke::new(1.0, lerp_color(fill, color, 0.35)), StrokeKind::Inside);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
    size.x
}

/// A small tag with a short label.
pub fn badge(ui: &mut egui::Ui, text: &str, tone: Tone) -> Response {
    let (_, size) = badge_size(ui, text);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    paint_badge(ui, rect.left_center(), text, tone);
    response
}

/// The blood red button for the main action of a view.
pub fn primary_button(ui: &mut egui::Ui, icon: Option<Icon>, text: &str) -> Response {
    let palette = Palette::of(ui);
    let galley = ui.painter().layout_no_wrap(text.to_string(), theme::medium(text_size::BODY), Color32::PLACEHOLDER);
    let icon_width = if icon.is_some() { 26.0 } else { 0.0 };
    let size = egui::vec2(galley.size().x + 36.0 + icon_width, 40.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let interaction = Interaction::of(ui, &response);
    let text_color = if interaction.enabled { palette.on_primary } else { palette.text_faint };
    interaction.paint_button(ui, rect, if interaction.enabled { &palette.primary } else { &palette.chip });
    let mut text_left = rect.left() + 18.0;
    if let Some(icon) = icon {
        icons::paint(ui.painter(), Rect::from_center_size(egui::pos2(text_left + 9.0, rect.center().y), Vec2::splat(18.0)), icon, text_color);
        text_left += icon_width;
    }
    ui.painter().galley(egui::pos2(text_left, rect.center().y - galley.size().y / 2.0), galley, text_color);
    interaction.paint_focus_ring(ui, rect);
    interaction.finish(response)
}

/// A quiet button with an optional icon (back, secondary actions).
pub fn ghost_button(ui: &mut egui::Ui, icon: Option<Icon>, text: &str) -> Response {
    let palette = Palette::of(ui);
    let galley = ui.painter().layout_no_wrap(text.to_string(), theme::medium(text_size::BODY), Color32::PLACEHOLDER);
    let icon_width = if icon.is_some() { 24.0 } else { 0.0 };
    let size = egui::vec2(galley.size().x + 28.0 + icon_width, 36.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let interaction = Interaction::of(ui, &response);
    let text_color = if interaction.enabled { lerp_color(palette.text, palette.text_bright, interaction.hover) } else { palette.text_faint };
    let icon_color = if interaction.enabled { lerp_color(palette.text_muted, palette.accent, interaction.hover) } else { palette.text_faint };
    interaction.paint_button(ui, rect, &palette.chip);
    let mut text_left = rect.left() + 14.0;
    if let Some(icon) = icon {
        icons::paint(ui.painter(), Rect::from_center_size(egui::pos2(text_left + 8.0, rect.center().y), Vec2::splat(16.0)), icon, icon_color);
        text_left += icon_width;
    }
    ui.painter().galley(egui::pos2(text_left, rect.center().y - galley.size().y / 2.0), galley, text_color);
    interaction.paint_focus_ring(ui, rect);
    interaction.finish(response)
}

/// A square button that shows only an icon (close, copy, back / forward). `tooltip` says what it does, because the
/// icon alone does not.
pub fn icon_button(ui: &mut egui::Ui, icon: Icon, tooltip: &str) -> Response {
    let palette = Palette::of(ui);
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
    let interaction = Interaction::of(ui, &response);
    let rest = Color32::TRANSPARENT;
    let fill = if interaction.hover > 0.0 || interaction.press > 0.0 { interaction.blend(palette.surface_raised.gamma_multiply(interaction.hover.max(0.01)), palette.surface_hover, palette.surface_pressed) } else { rest };
    ui.painter().rect(interaction.pressed_rect(rect), CornerRadius::ZERO, fill, Stroke::new(1.0, lerp_color(Color32::TRANSPARENT, palette.accent, interaction.hover * 0.7)), StrokeKind::Inside);
    let icon_color = if interaction.enabled { lerp_color(palette.text_muted, palette.text, interaction.hover) } else { palette.text_faint };
    icons::paint(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(16.0 - interaction.press)), icon, icon_color);
    interaction.paint_focus_ring(ui, rect);
    interaction.finish(response).on_hover_text(tooltip)
}

/// Text that opens something when clicked: accent coloured, underlined under the pointer.
pub fn link(ui: &mut egui::Ui, text: &str) -> Response {
    link_with_font(ui, text, theme::medium(text_size::BODY))
}

pub fn link_with_font(ui: &mut egui::Ui, text: &str, font: egui::FontId) -> Response {
    let palette = Palette::of(ui);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, Color32::PLACEHOLDER);
    let (rect, response) = ui.allocate_exact_size(galley.size() + egui::vec2(0.0, 2.0), Sense::click());
    let interaction = Interaction::of(ui, &response);
    let color = interaction.blend(palette.accent, lerp_color(palette.accent, palette.text, 0.35), lerp_color(palette.accent, palette.text, 0.6));
    ui.painter().galley(rect.min, galley, color);
    if interaction.hover > 0.0 {
        ui.painter().hline(rect.x_range(), rect.bottom() - 1.0, Stroke::new(1.0, color.gamma_multiply(interaction.hover)));
    }
    interaction.paint_focus_ring(ui, rect.expand2(egui::vec2(3.0, 1.0)));
    interaction.finish(response)
}

/// Paints a tab's body (`.tab` of the theme): bronze glow under the pointer, blood red with an ember line when selected.
/// Returns the colour of its label.
pub fn paint_tab(ui: &egui::Ui, rect: Rect, interaction: &Interaction, selection: f32) -> Color32 {
    let palette = Palette::of(ui);
    let clear = Color32::TRANSPARENT;
    let glow = |color: Color32, amount: f32| ornaments::gradient(rect, Gradient { top: clear, bottom: color.gamma_multiply(amount) });
    if interaction.hover > 0.0 {
        ui.painter().add(glow(palette.ornament, 0.16 * interaction.hover * (1.0 - selection)));
    }
    if interaction.press > 0.0 || selection > 0.0 {
        ui.painter().add(glow(palette.primary.rest.top, (0.55 * selection).max(0.35 * interaction.press)));
    }
    let line = lerp_color(lerp_color(palette.border, palette.ornament, interaction.hover), palette.ember, selection);
    let height = 1.0 + selection;
    ui.painter().rect_filled(Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - height), rect.max), 0.0, line);
    interaction.paint_focus_ring(ui, rect.shrink(3.0));
    lerp_color(lerp_color(palette.text_muted, palette.text, interaction.hover), palette.text_bright, selection)
}

/// Paints an entry of the vertical menu: [`paint_tab`]'s colours with the ember line at the left edge. Returns the colour
/// of its icon and label.
pub fn paint_menu_entry(ui: &egui::Ui, rect: Rect, interaction: &Interaction, selection: f32) -> Color32 {
    let palette = Palette::of(ui);
    ui.painter().rect_filled(rect, 0.0, palette.ornament.gamma_multiply(0.12 * interaction.hover * (1.0 - selection)));
    ui.painter().rect_filled(rect, 0.0, palette.primary.rest.top.gamma_multiply((0.45 * selection).max(0.35 * interaction.press)));
    ui.painter().rect_filled(Rect::from_min_size(rect.min, egui::vec2(3.0, rect.height())), 0.0, palette.ember.gamma_multiply(selection));
    interaction.paint_focus_ring(ui, rect.shrink(3.0));
    lerp_color(lerp_color(palette.text_muted, palette.text, interaction.hover), palette.text_bright, selection)
}

/// A row of tabs with an underline under the selected one; returns true when the selection changed.
pub fn tab_bar(ui: &mut egui::Ui, labels: &[&str], selected: &mut usize) -> bool {
    let palette = Palette::of(ui);
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (position, label) in labels.iter().enumerate() {
            let is_selected = *selected == position;
            let galley = ui.painter().layout_no_wrap((*label).to_string(), theme::medium(text_size::BODY), Color32::PLACEHOLDER);
            let (rect, response) = ui.allocate_exact_size(egui::vec2(galley.size().x + 28.0, 38.0), Sense::click());
            let interaction = Interaction::of(ui, &response);
            let selection = ui.ctx().animate_bool_with_time(response.id.with("selected"), is_selected, 0.12);
            let text_color = paint_tab(ui, rect, &interaction, selection);
            ui.painter().galley(rect.center() - galley.size() / 2.0, galley, text_color);
            if interaction.finish(response).clicked() && !is_selected {
                *selected = position;
                changed = true;
            }
        }
    });
    let (line, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(line.translate(egui::vec2(0.0, -ui.spacing().item_spacing.y)), 0.0, palette.border);
    changed
}

/// A drop down list in the application's look; `add_choices` fills the opened list with [`dropdown_choice`]s.
pub fn dropdown(ui: &mut egui::Ui, id_salt: impl egui::AsIdSalt, selected_text: &str, width: f32, add_choices: impl FnOnce(&mut egui::Ui)) -> Response {
    let response = egui::ComboBox::from_id_salt(id_salt).selected_text(RichText::new(selected_text).font(theme::medium(text_size::SMALL))).width(width).height(360.0).show_ui(ui, add_choices).response;
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A [`dropdown`] with a search field at its top. `choices` gives the values and their labels for what was typed; `Enter`
/// takes the first one. Returns the value that was chosen.
pub fn search_dropdown<Value: Copy + PartialEq>(ui: &mut egui::Ui, id_salt: impl egui::AsIdSalt, selected_text: &str, width: f32, hint: &str, current: Option<Value>, choices: impl FnOnce(&str) -> Vec<(Value, String)>) -> Option<Value> {
    let id_salt = egui::IdSalt::new(id_salt);
    let text_id = ui.make_persistent_id(id_salt).with("searched_text");
    let mut chosen = None;
    let opened = egui::ComboBox::from_id_salt(id_salt)
        .selected_text(RichText::new(selected_text).font(theme::medium(text_size::SMALL)))
        .width(width)
        .height(420.0)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            // Kept only while the list is open, so it opens with an empty field.
            let known_text = ui.data(|data| data.get_temp::<String>(text_id));
            let has_just_opened = known_text.is_none();
            let mut text = known_text.unwrap_or_default();
            let field = search_field(ui, &mut text, hint, ui.available_width().max(width));
            if has_just_opened {
                field.request_focus();
            }
            let choices = choices(&text);
            if field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                chosen = choices.first().map(|(value, _)| *value);
            }
            ui.add_space(spacing::TINY);
            if choices.is_empty() {
                ui.label(RichText::new("Eşleşen yok.").color(Palette::of(ui).text_muted));
            }
            egui::ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
                for (value, label) in &choices {
                    if dropdown_choice(ui, label, current == Some(*value)) {
                        chosen = Some(*value);
                    }
                }
            });
            ui.data_mut(|data| data.insert_temp(text_id, text));
            if chosen.is_some() {
                ui.close();
            }
        });
    if opened.inner.is_none() || chosen.is_some() {
        ui.data_mut(|data| data.remove::<String>(text_id));
    }
    opened.response.on_hover_cursor(egui::CursorIcon::PointingHand);
    chosen
}

/// One row of an opened [`dropdown`]; returns true when it was chosen.
pub fn dropdown_choice(ui: &mut egui::Ui, text: &str, selected: bool) -> bool {
    ui.selectable_label(selected, text).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The three looks of a checkbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckState {
    Off,
    On,
    /// Some of the options below it are chosen.
    Mixed,
}

/// A checkbox row: box, label and an optional result count at the right edge. The whole row is clickable.
pub fn checkbox(ui: &mut egui::Ui, state: CheckState, label: &str, count: Option<usize>) -> Response {
    let palette = Palette::of(ui);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), Sense::click());
    let interaction = Interaction::of(ui, &response);
    if interaction.hover > 0.0 {
        ui.painter().rect_filled(rect, CornerRadius::ZERO, interaction.blend(Color32::TRANSPARENT, palette.surface_raised, palette.surface_pressed));
    }
    let check_box = Rect::from_center_size(egui::pos2(rect.left() + 15.0, rect.center().y), Vec2::splat(18.0 - interaction.press));
    let checked = ui.ctx().animate_bool_with_time(response.id.with("checked"), state != CheckState::Off, 0.1);
    let fill = lerp_color(interaction.blend(palette.well, palette.surface_hover, palette.surface_pressed), palette.primary.rest.top, checked);
    let border = lerp_color(lerp_color(palette.border, palette.accent, interaction.hover), palette.primary.border, checked);
    ui.painter().rect(check_box, CornerRadius::ZERO, fill, Stroke::new(1.0, border), StrokeKind::Inside);
    match state {
        CheckState::On => icons::paint(ui.painter(), check_box.shrink(3.0), Icon::Check, palette.on_primary),
        CheckState::Mixed => {
            ui.painter().hline(check_box.shrink(4.5).x_range(), check_box.center().y, Stroke::new(2.0, palette.on_primary));
        }
        CheckState::Off => {}
    }
    let count_galley = count.map(|count| ui.painter().layout_no_wrap(crate::catalog::labels::grouped_number(count as i64), theme::regular(text_size::TINY), palette.text_faint));
    let count_width = count_galley.as_ref().map_or(0.0, |galley| galley.size().x + 10.0);
    let label_color = if interaction.enabled { lerp_color(palette.text_muted, palette.text, interaction.hover.max(checked)) } else { palette.text_faint };
    let label_galley = clipped_text(ui, label, theme::regular(text_size::SMALL), label_color, rect.width() - 36.0 - count_width - 4.0, 1);
    ui.painter().galley(egui::pos2(rect.left() + 32.0, rect.center().y - label_galley.size().y / 2.0), label_galley, label_color);
    if let Some(count_galley) = count_galley {
        ui.painter().galley(egui::pos2(rect.right() - count_galley.size().x - 6.0, rect.center().y - count_galley.size().y / 2.0), count_galley, palette.text_faint);
    }
    interaction.paint_focus_ring(ui, rect.shrink(1.0));
    interaction.finish(response)
}

/// A segmented control: one of `labels` is chosen. Returns true when the choice changed.
pub fn segmented(ui: &mut egui::Ui, labels: &[&str], selected: &mut usize) -> bool {
    let palette = Palette::of(ui);
    let width = ui.available_width().min(labels.len() as f32 * 110.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 32.0), Sense::hover());
    paint_well(ui, rect);
    let segment_width = rect.width() / labels.len() as f32;
    let mut changed = false;
    for (position, label) in labels.iter().enumerate() {
        let segment = Rect::from_min_size(egui::pos2(rect.left() + segment_width * position as f32, rect.top()), egui::vec2(segment_width, rect.height())).shrink(3.0);
        let response = ui.interact(segment, ui.scope_id().with(("segment", rect.min.x as i32, rect.min.y as i32, position)), Sense::click());
        let interaction = Interaction::of(ui, &response);
        let is_selected = *selected == position;
        let selection = ui.ctx().animate_bool_with_time(response.id.with("selected"), is_selected, 0.1);
        if interaction.hover > 0.0 {
            ui.painter().rect_filled(segment, CornerRadius::ZERO, interaction.blend(Color32::TRANSPARENT, palette.surface_hover, palette.surface_pressed));
        }
        if selection > 0.0 {
            let run = palette.primary.rest;
            ui.painter().add(ornaments::gradient(segment, Gradient { top: run.top.gamma_multiply(selection), bottom: run.bottom.gamma_multiply(selection) }));
            ui.painter().rect_stroke(segment, CornerRadius::ZERO, Stroke::new(1.0, palette.primary.border.gamma_multiply(selection)), StrokeKind::Inside);
        }
        let text_color = lerp_color(lerp_color(palette.text_muted, palette.text, interaction.hover), palette.on_primary, selection);
        ui.painter().text(segment.center(), Align2::CENTER_CENTER, *label, theme::medium(text_size::SMALL), text_color);
        interaction.paint_focus_ring(ui, segment);
        if interaction.finish(response).clicked() && !is_selected {
            *selected = position;
            changed = true;
        }
    }
    changed
}

/// How a [`range_slider`] spreads its values over the track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliderScale {
    Linear,
    /// Small values get most of the track (prices: most items are cheap, a few cost millions).
    Cubic,
}

impl SliderScale {
    /// Position (0 ..= 1) of `value` between `low` and `high`.
    pub fn fraction(self, value: i64, low: i64, high: i64) -> f32 {
        if high <= low {
            return 0.0;
        }
        let linear = ((value - low) as f64 / (high - low) as f64).clamp(0.0, 1.0);
        match self {
            Self::Linear => linear as f32,
            Self::Cubic => linear.cbrt() as f32,
        }
    }

    /// The value at `fraction` (0 ..= 1), rounded to a readable number for the cubic scale.
    pub fn value(self, fraction: f32, low: i64, high: i64) -> i64 {
        let fraction = f64::from(fraction.clamp(0.0, 1.0));
        let linear = match self {
            Self::Linear => fraction,
            Self::Cubic => fraction.powi(3),
        };
        let value = low as f64 + linear * (high - low) as f64;
        let rounded = match self {
            Self::Linear => value.round(),
            Self::Cubic => {
                // Two significant digits: 12.345 -> 12.000.
                let magnitude = 10f64.powf((value.abs().max(1.0)).log10().floor() - 1.0).max(1.0);
                (value / magnitude).round() * magnitude
            }
        };
        (rounded as i64).clamp(low, high)
    }
}

/// A range slider with two thumbs on one track and exact number inputs below. `value` stays inside `bounds` with
/// `low <= high`. Thumbs can be dragged, the track clicked (the nearer thumb jumps there) and a focused thumb moved
/// with the arrow keys. Returns true when the range changed.
pub fn range_slider(ui: &mut egui::Ui, id_salt: impl egui::AsIdSalt, bounds: (i64, i64), value: &mut (i64, i64), scale: SliderScale, format: impl Fn(i64) -> String) -> bool {
    let palette = Palette::of(ui);
    let id = ui.scope_id().with(id_salt);
    let before = *value;
    let (minimum, maximum) = bounds;
    let width = ui.available_width();
    let thumb_radius = 9.0;
    let (rect, track_response) = ui.allocate_exact_size(egui::vec2(width, 30.0), Sense::click());
    let track = Rect::from_min_max(egui::pos2(rect.left() + thumb_radius, rect.center().y - 2.5), egui::pos2(rect.right() - thumb_radius, rect.center().y + 2.5));
    let position_of = |amount: i64| track.left() + track.width() * scale.fraction(amount, minimum, maximum);
    let value_at = |x: f32| scale.value((x - track.left()) / track.width(), minimum, maximum);
    let keyboard_step = ((maximum - minimum) / 100).max(1);

    let thumb = |ui: &mut egui::Ui, is_low: bool, value: &mut (i64, i64)| -> (Rect, Interaction) {
        let amount = if is_low { value.0 } else { value.1 };
        let center = egui::pos2(position_of(amount), rect.center().y);
        let response = ui.interact(Rect::from_center_size(center, Vec2::splat(thumb_radius * 2.0 + 6.0)), id.with(is_low), Sense::click_and_drag());
        let mut amount = amount;
        if response.dragged()
            && let Some(pointer) = response.interact_pointer_pos()
        {
            amount = value_at(pointer.x);
            response.request_focus();
        }
        if response.has_focus() {
            let (left, right) = ui.input(|input| (input.key_pressed(egui::Key::ArrowLeft) || input.key_pressed(egui::Key::ArrowDown), input.key_pressed(egui::Key::ArrowRight) || input.key_pressed(egui::Key::ArrowUp)));
            if left {
                amount = (amount - keyboard_step.max(amount / 20)).max(minimum);
            }
            if right {
                amount = (amount + keyboard_step.max(amount / 20)).min(maximum);
            }
        }
        if is_low {
            value.0 = amount.clamp(minimum, value.1);
        } else {
            value.1 = amount.clamp(value.0, maximum);
        }
        let interaction = Interaction::of(ui, &response);
        let dragging = response.dragged();
        response.on_hover_cursor(if dragging { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
        (Rect::from_center_size(center, Vec2::splat(thumb_radius * 2.0)), Interaction { press: if dragging { 1.0 } else { interaction.press }, ..interaction })
    };
    // The high thumb is asked first so that, where the thumbs overlap at the low end, the high one can be pulled away.
    let overlapping_at_minimum = value.0 == value.1 && value.0 == minimum;
    let (first_is_low, second_is_low) = if overlapping_at_minimum { (true, false) } else { (false, true) };
    let first = thumb(ui, first_is_low, value);
    let second = thumb(ui, second_is_low, value);

    if track_response.clicked()
        && let Some(pointer) = track_response.interact_pointer_pos()
    {
        let clicked_value = value_at(pointer.x);
        if (clicked_value - value.0).abs() <= (clicked_value - value.1).abs() { value.0 = clicked_value.min(value.1) } else { value.1 = clicked_value.max(value.0) }
    }

    paint_well(ui, track);
    let filled = Rect::from_min_max(egui::pos2(position_of(value.0), track.top()), egui::pos2(position_of(value.1), track.bottom()));
    ui.painter().rect_filled(filled, CornerRadius::ZERO, palette.primary.rest.top);
    for (thumb_rect, interaction) in [first, second] {
        // The thumb is a gem: a square standing on its corner.
        let center = egui::pos2(thumb_rect.center().x, rect.center().y);
        let gem = |radius: f32, fill: Color32, stroke: Stroke| Shape::convex_polygon(vec![center - egui::vec2(0.0, radius), center + egui::vec2(radius, 0.0), center + egui::vec2(0.0, radius), center - egui::vec2(radius, 0.0)], fill, stroke);
        if interaction.hover > 0.0 || interaction.press > 0.0 {
            ui.painter().add(gem(thumb_radius + 5.0 * interaction.hover.max(interaction.press), palette.accent.gamma_multiply(0.18), Stroke::NONE));
        }
        ui.painter().add(gem(thumb_radius - interaction.press, palette.primary.rest.top, Stroke::new(1.5, lerp_color(palette.ornament, palette.accent, interaction.hover))));
        if interaction.focused {
            ui.painter().add(gem(thumb_radius + 3.0, Color32::TRANSPARENT, Stroke::new(theme::FOCUS_RING_WIDTH, palette.accent)));
        }
    }

    // Exact values: two number inputs. A number input grows with its text (`add_sized` only sets a minimum), so the
    // widest value is measured first: side by side when both fit, otherwise one input per row ("2.500.000 Yang" does
    // not fit twice into the panel).
    const DASH_WIDTH: f32 = 24.0;
    let speed = ((maximum - minimum) as f64 / 300.0).max(1.0);
    let (mut low, mut high) = *value;
    let format: &dyn Fn(i64) -> String = &format;
    let font = egui::TextStyle::Button.resolve(ui.style());
    let widest_text = ui.fonts_mut(|fonts| fonts.layout_no_wrap(format(maximum), font, palette.text)).size().x;
    let needed_field_width = widest_text + ui.spacing().button_padding.x * 2.0 + spacing::MEDIUM;
    let half_width = (width - DASH_WIDTH) / 2.0;
    if needed_field_width <= half_width {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = spacing::TINY;
            ui.add_sized([half_width - spacing::TINY, 26.0], range_number_input(&mut low, minimum..=value.1, speed, format)).on_hover_text("En az: yazmak için tıkla, değiştirmek için sürükle");
            ui.label(RichText::new("–").color(palette.text_faint));
            ui.add_sized([half_width - spacing::TINY, 26.0], range_number_input(&mut high, value.0..=maximum, speed, format)).on_hover_text("En çok: yazmak için tıkla, değiştirmek için sürükle");
        });
    } else {
        let label_width = 52.0;
        for (label, amount, is_low) in [("En az", &mut low, true), ("En çok", &mut high, false)] {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = spacing::TINY;
                ui.allocate_ui_with_layout(egui::vec2(label_width, 26.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.label(RichText::new(label).font(theme::regular(text_size::SMALL)).color(palette.text_muted));
                });
                let range = if is_low { minimum..=value.1 } else { value.0..=maximum };
                ui.add_sized([width - label_width - spacing::TINY, 26.0], range_number_input(amount, range, speed, format)).on_hover_text("Yazmak için tıkla, değiştirmek için sürükle");
            });
        }
    }
    *value = (low.clamp(minimum, maximum), high.clamp(low, maximum));
    *value != before
}

/// One exact-value input of [`range_slider`]: typed digits only, dragging changes the value by `speed`.
fn range_number_input<'value>(amount: &'value mut i64, range: std::ops::RangeInclusive<i64>, speed: f64, format: &'value dyn Fn(i64) -> String) -> egui::DragValue<'value> {
    egui::DragValue::new(amount)
        .range(range)
        .speed(speed)
        .custom_formatter(move |number, _| format(number as i64))
        .custom_parser(|text| text.chars().filter(|character| character.is_ascii_digit()).collect::<String>().parse::<f64>().ok())
}

/// A titled, collapsible section of a filter panel. `active` marks the title when a filter of the section is set.
pub fn filter_section(ui: &mut egui::Ui, id_salt: &str, title: &str, active: bool, default_open: bool, add_contents: impl FnOnce(&mut egui::Ui)) {
    let palette = Palette::of(ui);
    let id = ui.scope_id().with(("filter_section", id_salt));
    let mut open = ui.data(|data| data.get_temp::<bool>(id)).unwrap_or(default_open);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 34.0), Sense::click());
    let interaction = Interaction::of(ui, &response);
    if interaction.hover > 0.0 {
        ui.painter().rect_filled(rect, CornerRadius::ZERO, interaction.blend(Color32::TRANSPARENT, palette.surface_raised, palette.surface_pressed));
    }
    let title_end = ui.painter().text(egui::pos2(rect.left() + 6.0, rect.center().y), Align2::LEFT_CENTER, title, theme::semibold(text_size::SMALL + 1.0), palette.text).right();
    if active {
        ui.painter().add(ornaments::gem(ui.ctx(), egui::pos2(title_end + 11.0, rect.center().y)));
    }
    let openness = ui.ctx().animate_bool_with_time(id.with("open"), open, 0.12);
    let chevron = Rect::from_center_size(egui::pos2(rect.right() - 14.0, rect.center().y), Vec2::splat(13.0));
    icons::paint(ui.painter(), chevron, if openness > 0.5 { Icon::ChevronDown } else { Icon::ChevronRight }, lerp_color(palette.text_faint, palette.text, interaction.hover));
    interaction.paint_focus_ring(ui, rect.shrink(1.0));
    if interaction.finish(response).clicked() {
        open = !open;
        ui.data_mut(|data| data.insert_temp(id, open));
    }
    if open {
        ui.add_space(2.0);
        egui::Frame::new().inner_margin(egui::Margin { left: 4, right: 2, top: 0, bottom: 0 }).show(ui, add_contents);
    }
    ui.add_space(spacing::SMALL);
    let (line, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(line, 0.0, palette.border);
    ui.add_space(spacing::TINY);
}

/// A modal window: dimmed backdrop, title bar with a close button, then `add_contents`. Returns false when the user
/// asked to close it (close button, `Esc`, or a click on the backdrop).
pub fn modal(ctx: &egui::Context, id_salt: &str, title: &str, size: Vec2, add_contents: impl FnOnce(&mut egui::Ui)) -> bool {
    let palette = Palette::for_mode(ctx.theme() == egui::Theme::Dark);
    let mut close_clicked = false;
    let response = egui::Modal::new(egui::Id::unique(id_salt)).backdrop_color(palette.backdrop).frame(egui::Frame::NONE).show(ctx, |ui| {
        let panel = stone_panel(ui, egui::Margin::same(spacing::HUGE as i8), |ui| {
            ui.set_width(size.x);
            ui.set_height(size.y);
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).font(theme::semibold(text_size::SECTION_TITLE)).color(palette.text_bright));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close_clicked = icon_button(ui, Icon::Cross, "Kapat (Esc)").clicked();
                });
            });
            divider(ui);
            add_contents(ui);
        });
        ui.painter().add(ornaments::crest(ui.ctx(), panel.response.rect.center_top()));
    });
    !(close_clicked || response.should_close())
}

/// Placeholder text in the same font as the field's own text. A placeholder without a font falls back to the default
/// (smaller) one and then sits higher than the typed text would.
pub fn placeholder(ui: &egui::Ui, text: &str, font: egui::FontId) -> RichText {
    RichText::new(text).font(font).color(Palette::of(ui).text_faint)
}

/// The search field with a magnifier; returns the text edit's response.
pub fn search_field(ui: &mut egui::Ui, text: &mut String, hint: &str, width: f32) -> Response {
    let palette = Palette::of(ui);
    let height = 40.0;
    let (rect, field_response) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
    let hover = ui.ctx().animate_bool_with_time(field_response.id.with("hover"), ui.rect_contains_pointer(rect), 0.1);
    ui.painter().rect(rect, CornerRadius::ZERO, palette.well, Stroke::new(1.0, lerp_color(palette.border, palette.accent, hover * 0.6)), StrokeKind::Inside);
    icons::paint(ui.painter(), Rect::from_center_size(egui::pos2(rect.left() + 22.0, rect.center().y), Vec2::splat(17.0)), Icon::Search, palette.text_faint);
    let inner = Rect::from_min_max(egui::pos2(rect.left() + 42.0, rect.top() + 4.0), egui::pos2(rect.right() - 40.0, rect.bottom() - 4.0));
    let mut response = ui
        .scope_builder(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
            let font = theme::regular(text_size::BODY);
            ui.add(
                egui::TextEdit::singleline(text)
                    .hint_text(placeholder(ui, hint, font.clone()))
                    .frame(egui::Frame::NONE)
                    .desired_width(inner.width())
                    .align(egui::Align2::LEFT_CENTER)
                    .font(font),
            )
        })
        .inner;
    ui.advance_cursor_after_rect(rect);
    if response.has_focus() {
        ui.painter().rect_stroke(rect, CornerRadius::ZERO, Stroke::new(theme::FOCUS_RING_WIDTH, palette.accent), StrokeKind::Inside);
    }
    if !text.is_empty() {
        let clear = Rect::from_center_size(egui::pos2(rect.right() - 22.0, rect.center().y), Vec2::splat(26.0));
        let clear_response = ui.interact(clear, response.id.with("clear"), Sense::click());
        let interaction = Interaction::of(ui, &clear_response);
        icons::paint(ui.painter(), Rect::from_center_size(clear.center(), Vec2::splat(10.0)), Icon::Cross, lerp_color(palette.text_muted, palette.text, interaction.hover));
        if interaction.finish(clear_response).on_hover_text("Aramayı temizle").clicked() {
            text.clear();
            response.request_focus();
            response.mark_changed();
        }
    }
    response
}

/// A big number with a label above and a caption below, inside a card of fixed height.
pub fn stat_tile(ui: &mut egui::Ui, width: f32, label: &str, value: &str, caption: &str, tone: Tone) -> Response {
    let palette = Palette::of(ui);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 132.0), Sense::click());
    paint_card_background(ui, rect, &response);
    let painter = ui.painter();
    let left = rect.left() + 22.0;
    painter.text(egui::pos2(left, rect.top() + 20.0), Align2::LEFT_TOP, label, theme::medium(text_size::SMALL), palette.text_muted);
    let value_color = if tone == Tone::Neutral { palette.text_bright } else { tone.color(&palette) };
    painter.text(egui::pos2(left, rect.top() + 44.0), Align2::LEFT_TOP, value, theme::semibold(text_size::STAT), value_color);
    painter.text(egui::pos2(left, rect.bottom() - 20.0), Align2::LEFT_BOTTOM, caption, theme::regular(text_size::SMALL), palette.text_faint);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A pulsing placeholder for content that is still loading.
pub fn skeleton(ui: &mut egui::Ui, size: Vec2) {
    let palette = Palette::of(ui);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    paint_skeleton(ui, rect, &palette);
}

pub fn paint_skeleton(ui: &egui::Ui, rect: Rect, palette: &Palette) {
    let time = ui.input(|input| input.time);
    let pulse = ((time * 2.4).sin() * 0.5 + 0.5) as f32;
    ui.painter().rect_filled(rect, CornerRadius::ZERO, lerp_color(palette.surface, palette.surface_raised, 0.4 + 0.6 * pulse));
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
}

/// A grid of skeleton cards shown while a gallery's data loads.
pub fn skeleton_grid(ui: &mut egui::Ui, card_height: f32) {
    let width = ui.available_width();
    let columns = ((width / 260.0).floor() as usize).max(1);
    let card_width = (width - spacing::LARGE * (columns as f32 - 1.0)) / columns as f32;
    for _ in 0..3 {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = spacing::LARGE;
            for _ in 0..columns {
                skeleton(ui, egui::vec2(card_width, card_height));
            }
        });
        ui.add_space(spacing::SMALL);
    }
}

/// A centred message for "nothing here" situations.
pub fn empty_state(ui: &mut egui::Ui, title: &str, hint: &str) {
    let palette = Palette::of(ui);
    ui.add_space(spacing::GIANT * 2.0);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(title).font(theme::semibold(text_size::SECTION_TITLE)).color(palette.text));
        ui.add_space(spacing::TINY);
        ui.label(RichText::new(hint).color(palette.text_muted));
    });
}

/// A calm one line message inside a card (data that could not be loaded, nothing to show).
pub fn notice(ui: &mut egui::Ui, tone: Tone, text: &str) {
    let palette = Palette::of(ui);
    let color = tone.color(&palette);
    egui::Frame::new().fill(if tone == Tone::Neutral { palette.well } else { palette.tint(color) }).stroke(Stroke::new(1.0, if tone == Tone::Neutral { palette.well_border } else { lerp_color(palette.surface, color, 0.45) })).inner_margin(egui::Margin::symmetric(12, 9)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(text).font(theme::regular(text_size::SMALL)).color(if tone == Tone::Neutral { palette.text_muted } else { color }));
    });
}

/// Labelled values laid out in as many columns as fit (the "friendly stats" of a detail page).
pub fn fact_grid(ui: &mut egui::Ui, facts: &[(String, String)]) {
    let palette = Palette::of(ui);
    let width = ui.available_width();
    let columns = ((width / 220.0).floor() as usize).clamp(1, 4);
    let cell_width = (width - spacing::LARGE * (columns as f32 - 1.0)) / columns as f32;
    for row in facts.chunks(columns) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = spacing::LARGE;
            for (label, value) in row {
                ui.allocate_ui_with_layout(egui::vec2(cell_width, 46.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(cell_width);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(RichText::new(label).font(theme::regular(text_size::SMALL)).color(palette.text_muted));
                    ui.label(RichText::new(value).font(theme::medium(text_size::BODY)).color(palette.text));
                });
            }
        });
        ui.add_space(spacing::SMALL);
    }
}

/// A horizontal progress bar.
pub fn progress_bar(ui: &mut egui::Ui, fraction: f32, tone: Tone) {
    let palette = Palette::of(ui);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 10.0), Sense::hover());
    paint_well(ui, rect);
    let filled = Rect::from_min_max(rect.min, egui::pos2(rect.left() + rect.width() * fraction.clamp(0.0, 1.0), rect.bottom()));
    if filled.width() > 1.0 {
        ui.painter().rect_filled(filled.shrink(1.0), CornerRadius::ZERO, if tone == Tone::Accent { palette.primary.rest.top } else { tone.color(&palette) });
    }
}

/// Text cut to at most `rows` lines with an ellipsis, for hand laid out cards.
pub fn clipped_text(ui: &egui::Ui, text: &str, font: egui::FontId, color: Color32, width: f32, rows: usize) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(text.to_string(), font, color, width);
    job.wrap.max_rows = rows;
    job.wrap.break_anywhere = false;
    job.wrap.overflow_character = Some('…');
    ui.painter().layout_job(job)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::test_input::TestScreen;

    const NAMES: [&str; 3] = ["Hyuna", "Devriye", "Nemo"];

    /// One frame with the list; returns what was chosen and where the closed list is.
    fn frame(screen: &TestScreen, events: Vec<egui::Event>) -> (Option<usize>, egui::Rect) {
        let mut result = (None, egui::Rect::NOTHING);
        screen.frame(events, |ui| {
            let chosen = search_dropdown(ui, "characters", "Karakter seç", 300.0, "Ara…", None, |text| NAMES.iter().enumerate().filter(|(_, name)| name.to_lowercase().contains(text)).map(|(index, name)| (index, (*name).to_string())).collect());
            result = (chosen, ui.min_rect());
        });
        result
    }

    #[test]
    fn typing_narrows_the_list_and_enter_takes_the_first() {
        let screen = TestScreen::new();
        let place = frame(&screen, Vec::new()).1.center();
        frame(&screen, TestScreen::click(place));
        frame(&screen, Vec::new());
        assert_eq!(frame(&screen, vec![egui::Event::Text("nem".to_string())]).0, None);
        assert_eq!(frame(&screen, TestScreen::press(egui::Key::Enter)).0, Some(2));
        // Closed: typing no longer reaches it, and it opens with an empty field.
        assert_eq!(frame(&screen, vec![egui::Event::Text("x".to_string())]).0, None);
        frame(&screen, TestScreen::click(place));
        frame(&screen, Vec::new());
        assert_eq!(frame(&screen, TestScreen::press(egui::Key::Enter)).0, Some(0));
    }

    #[test]
    fn a_row_can_be_clicked() {
        let screen = TestScreen::new();
        let closed = frame(&screen, Vec::new()).1;
        frame(&screen, TestScreen::click(closed.center()));
        frame(&screen, Vec::new());
        // Below the search field; which row it is depends on the row height only.
        let chosen = frame(&screen, TestScreen::click(closed.center() + Vec2::new(0.0, 95.0))).0;
        assert!(chosen.is_some());
    }
}
