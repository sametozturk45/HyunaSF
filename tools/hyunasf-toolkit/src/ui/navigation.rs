//! The icon led navigation on the left: one entry per page, settings and the collapse toggle at the bottom.

use eframe::egui::{self, Align2, CornerRadius, Rect, Sense, Vec2};

use super::icons::{self, Icon};
use super::theme::{self, CONTROL_RADIUS, Palette, spacing, text_size};
use super::widgets::{self, Interaction, lerp_color};

/// The pages of the application, in navigation order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    Home,
    Items,
    Mobs,
    Quests,
    Checks,
    Advanced,
}

impl Page {
    pub const ALL: [Page; 6] = [Self::Home, Self::Items, Self::Mobs, Self::Quests, Self::Checks, Self::Advanced];

    pub fn label(self) -> &'static str {
        match self {
            Self::Home => "Ana sayfa",
            Self::Items => "Eşyalar",
            Self::Mobs => "Canavarlar",
            Self::Quests => "Görevler",
            Self::Checks => "Denetimler",
            Self::Advanced => "Gelişmiş",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::Home => Icon::Home,
            Self::Items => Icon::Items,
            Self::Mobs => Icon::Mobs,
            Self::Quests => Icon::Quests,
            Self::Checks => Icon::Checks,
            Self::Advanced => Icon::Advanced,
        }
    }

    /// Stable name for the settings file and the start page variable.
    pub fn key(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Items => "items",
            Self::Mobs => "mobs",
            Self::Quests => "quests",
            Self::Checks => "checks",
            Self::Advanced => "advanced",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|page| page.key() == key)
    }
}

pub enum NavigationAction {
    Open(Page),
    Back,
    Forward,
    OpenSearch,
    OpenSettings,
    ToggleCollapsed,
}

pub const EXPANDED_WIDTH: f32 = 236.0;
pub const COLLAPSED_WIDTH: f32 = 72.0;

/// One navigation row; returns true when clicked.
fn entry(ui: &mut egui::Ui, icon: Icon, label: &str, selected: bool, collapsed: bool) -> bool {
    let palette = Palette::of(ui);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 44.0), Sense::click());
    let interaction = Interaction::of(ui, &response);
    let hover = interaction.hover;
    let selection = ui.ctx().animate_bool_with_time(response.id.with("selected"), selected, 0.15);
    let fill = lerp_color(interaction.blend(palette.sidebar, palette.surface_raised, palette.surface_pressed), palette.accent_soft, selection * (1.0 - interaction.press * 0.5));
    ui.painter().rect_filled(interaction.pressed_rect(rect), CornerRadius::same(CONTROL_RADIUS + 2), fill);
    if selection > 0.0 && !collapsed {
        let marker = Rect::from_min_max(egui::pos2(rect.left(), rect.center().y - 9.0 * selection), egui::pos2(rect.left() + 3.0, rect.center().y + 9.0 * selection));
        ui.painter().rect_filled(marker, CornerRadius::same(2), palette.accent);
    }
    interaction.paint_focus_ring(ui, rect.shrink(2.0), CONTROL_RADIUS);
    let content_color = lerp_color(lerp_color(palette.text_muted, palette.text, hover), if palette.dark { palette.text } else { palette.accent }, selection);
    let icon_color = lerp_color(content_color, palette.accent, selection);
    let icon_center = if collapsed { rect.center() } else { egui::pos2(rect.left() + 24.0, rect.center().y) };
    icons::paint(ui.painter(), Rect::from_center_size(icon_center, Vec2::splat(20.0)), icon, icon_color);
    if !collapsed {
        ui.painter().text(egui::pos2(rect.left() + 48.0, rect.center().y), Align2::LEFT_CENTER, label, theme::medium(text_size::BODY), content_color);
    }
    let response = if collapsed { response.on_hover_text(label) } else { response };
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// What the history allows right now.
#[derive(Debug, Clone, Copy, Default)]
pub struct HistoryState {
    pub can_go_back: bool,
    pub can_go_forward: bool,
}

pub fn show(ui: &mut egui::Ui, current: Page, collapsed: bool, version: &str, history: HistoryState) -> Option<NavigationAction> {
    let palette = Palette::of(ui);
    let mut action = None;
    ui.spacing_mut().item_spacing.y = spacing::TINY;
    ui.add_space(spacing::HUGE);

    // Brand.
    let (brand_rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), Sense::hover());
    let mark_center = if collapsed { brand_rect.center() } else { egui::pos2(brand_rect.left() + 24.0, brand_rect.center().y) };
    let mark = Rect::from_center_size(mark_center, Vec2::splat(34.0));
    ui.painter().rect_filled(mark, CornerRadius::same(10), palette.accent);
    ui.painter().text(mark.center(), Align2::CENTER_CENTER, "H", theme::semibold(18.0), palette.on_accent);
    if !collapsed {
        ui.painter().text(egui::pos2(brand_rect.left() + 52.0, brand_rect.center().y - 9.0), Align2::LEFT_CENTER, "HyunaSF", theme::semibold(16.0), palette.text);
        ui.painter().text(egui::pos2(brand_rect.left() + 52.0, brand_rect.center().y + 10.0), Align2::LEFT_CENTER, format!("ToolKit {version}"), theme::regular(text_size::TINY), palette.text_faint);
    }
    ui.add_space(spacing::LARGE);

    // Back, forward and the global search.
    if collapsed {
        if entry(ui, Icon::Search, "Her yerde ara (Ctrl+K)", false, true) {
            action = Some(NavigationAction::OpenSearch);
        }
    } else {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = spacing::TINY;
            ui.add_enabled_ui(history.can_go_back, |ui| {
                if widgets::icon_button(ui, Icon::Back, "Geri (Alt+←)").clicked() {
                    action = Some(NavigationAction::Back);
                }
            });
            ui.add_enabled_ui(history.can_go_forward, |ui| {
                if widgets::icon_button(ui, Icon::Forward, "İleri (Alt+→)").clicked() {
                    action = Some(NavigationAction::Forward);
                }
            });
            if widgets::ghost_button(ui, Some(Icon::Search), "Ara   Ctrl+K").on_hover_text("Eşya, canavar ve görevlerde ara").clicked() {
                action = Some(NavigationAction::OpenSearch);
            }
        });
    }
    ui.add_space(spacing::MEDIUM);

    for page in Page::ALL {
        if page == Page::Advanced {
            ui.add_space(spacing::MEDIUM);
            let (line, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), Sense::hover());
            ui.painter().rect_filled(line, 0.0, palette.border);
            ui.add_space(spacing::MEDIUM);
        }
        if entry(ui, page.icon(), page.label(), page == current, collapsed) {
            action = Some(NavigationAction::Open(page));
        }
    }

    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
        ui.spacing_mut().item_spacing.y = spacing::TINY;
        ui.add_space(spacing::LARGE);
        let (toggle_icon, toggle_label) = if collapsed { (Icon::ChevronRight, "Menüyü genişlet") } else { (Icon::ChevronLeft, "Menüyü daralt") };
        if entry(ui, toggle_icon, toggle_label, false, collapsed) {
            action = Some(NavigationAction::ToggleCollapsed);
        }
        if entry(ui, Icon::Settings, "Ayarlar", false, collapsed) {
            action = Some(NavigationAction::OpenSettings);
        }
    });
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_keys_round_trip() {
        for page in Page::ALL {
            assert_eq!(Page::from_key(page.key()), Some(page));
            assert!(!page.label().is_empty());
        }
        assert_eq!(Page::from_key("nothing"), None);
    }
}
