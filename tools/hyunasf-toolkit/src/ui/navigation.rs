//! The bar at the top (menu button, seal, back and forward, search, settings) and the menu on the left with one entry per
//! page in four groups. The menu button expands the menu to icons with names or collapses it to the icons alone.

use eframe::egui::{self, Align2, Rect, Sense, Vec2};

use super::icons::{self, Icon};
use super::ornaments;
use super::theme::{self, Palette, spacing, text_size};
use super::widgets::{self, Interaction};

/// The pages of the application, in navigation order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    Home,
    Server,
    Players,
    Logs,
    Items,
    Mobs,
    Quests,
    Checks,
    Advanced,
}

/// Overview | managing the game | the game's data | tools.
const GROUPS: [&[Page]; 4] = [&[Page::Home], &[Page::Server, Page::Players, Page::Logs], &[Page::Items, Page::Mobs, Page::Quests, Page::Checks], &[Page::Advanced]];

impl Page {
    pub fn all() -> impl Iterator<Item = Page> {
        GROUPS.iter().flat_map(|group| group.iter().copied())
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Home => "Ana sayfa",
            Self::Server => "Sunucu",
            Self::Players => "Oyuncular",
            Self::Logs => "Günlükler",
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
            Self::Server => Icon::Server,
            Self::Players => Icon::Players,
            Self::Logs => Icon::Logs,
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
            Self::Server => "server",
            Self::Players => "players",
            Self::Logs => "logs",
            Self::Items => "items",
            Self::Mobs => "mobs",
            Self::Quests => "quests",
            Self::Checks => "checks",
            Self::Advanced => "advanced",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::all().find(|page| page.key() == key)
    }
}

pub enum NavigationAction {
    Open(Page),
    Back,
    Forward,
    OpenSearch,
    OpenSettings,
    /// Expand the menu, or collapse it to its icons.
    ToggleMenu,
}

/// Height of the bar.
pub const HEIGHT: f32 = 60.0;
/// Width of the menu with the icons alone, and with the names.
const COLLAPSED_WIDTH: f32 = 60.0;
const EXPANDED_WIDTH: f32 = 208.0;
/// From this window width on the menu starts expanded, until the user decides.
const EXPANDED_MINIMUM_WINDOW_WIDTH: f32 = 1100.0;
const ENTRY_HEIGHT: f32 = 40.0;
const ICON_SIDE: f32 = 18.0;
/// Empty space between two groups.
const GROUP_GAP: f32 = 10.0;

/// Whether the menu shows the names: the user's choice, or what suits the window as long as there is none.
pub fn is_menu_expanded(choice: Option<bool>, window_width: f32) -> bool {
    choice.unwrap_or(window_width >= EXPANDED_MINIMUM_WINDOW_WIDTH)
}

/// Width of the menu on its way between collapsed (0) and expanded (1).
pub fn menu_width(expansion: f32) -> f32 {
    egui::lerp(COLLAPSED_WIDTH..=EXPANDED_WIDTH, expansion)
}

/// One page's entry; returns true when clicked. The icon stays in its place while the menu changes its width.
fn menu_entry(ui: &mut egui::Ui, page: Page, selected: bool, expansion: f32) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ENTRY_HEIGHT), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, page.label()));
    let interaction = Interaction::of(ui, &response);
    let selection = ui.ctx().animate_bool_with_time(response.id.with("selected"), selected, 0.15);
    let color = widgets::paint_menu_entry(ui, rect, &interaction, selection);
    let icon_center = egui::pos2(rect.left() + COLLAPSED_WIDTH / 2.0, rect.center().y);
    icons::paint(ui.painter(), Rect::from_center_size(icon_center, Vec2::splat(ICON_SIDE)), page.icon(), color);
    if expansion > 0.0 {
        ui.painter().with_clip_rect(rect.intersect(ui.clip_rect())).text(egui::pos2(rect.left() + COLLAPSED_WIDTH - 4.0, rect.center().y), Align2::LEFT_CENTER, page.label(), theme::medium(text_size::BODY), color.gamma_multiply(expansion));
    }
    let response = interaction.finish(response);
    let response = if expansion < 1.0 { response.on_hover_text(page.label()) } else { response };
    response.clicked()
}

/// The menu on the left; returns the page that was clicked.
pub fn show_menu(ui: &mut egui::Ui, current: Page, expansion: f32) -> Option<Page> {
    let mut clicked = None;
    egui::ScrollArea::vertical().id_salt("navigation_menu").auto_shrink(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add_space(spacing::MEDIUM);
        for (position, group) in GROUPS.iter().enumerate() {
            if position > 0 {
                ui.add_space(GROUP_GAP);
            }
            for page in *group {
                if menu_entry(ui, *page, *page == current, expansion) {
                    clicked = Some(*page);
                }
            }
        }
    });
    clicked
}

/// What the history allows right now.
#[derive(Debug, Clone, Copy, Default)]
pub struct HistoryState {
    pub can_go_back: bool,
    pub can_go_forward: bool,
}

pub fn show_bar(ui: &mut egui::Ui, menu_expanded: bool, version: &str, history: HistoryState) -> Option<NavigationAction> {
    let palette = Palette::of(ui);
    let mut action = None;
    let bar = ui.max_rect();

    // The menu button stands above the menu's icons.
    let menu_button = Rect::from_center_size(egui::pos2(bar.left() + COLLAPSED_WIDTH / 2.0, bar.center().y), Vec2::splat(34.0));
    let tooltip = if menu_expanded { "Menüyü daralt (Ctrl+B)" } else { "Menüyü genişlet (Ctrl+B)" };
    if ui.scope_builder(egui::UiBuilder::new().max_rect(menu_button), |ui| widgets::icon_button(ui, Icon::Menu, tooltip).clicked()).inner {
        action = Some(NavigationAction::ToggleMenu);
    }

    // Brand.
    let seal = Rect::from_center_size(egui::pos2(bar.left() + COLLAPSED_WIDTH + 22.0, bar.center().y), Vec2::splat(44.0));
    ui.painter().add(ornaments::seal(ui.ctx(), seal));
    let left = seal.right() + spacing::SMALL;
    ui.painter().text(egui::pos2(left, bar.center().y - 9.0), Align2::LEFT_CENTER, "HyunaSF", theme::semibold(16.0), palette.text_bright);
    ui.painter().text(egui::pos2(left, bar.center().y + 10.0), Align2::LEFT_CENTER, format!("ToolKit {version}"), theme::regular(text_size::TINY), palette.accent);

    let right_area = Rect::from_min_max(egui::pos2(left, bar.top()), egui::pos2(bar.right() - spacing::LARGE, bar.bottom()));
    ui.scope_builder(egui::UiBuilder::new().max_rect(right_area).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
        ui.spacing_mut().item_spacing.x = spacing::TINY;
        if widgets::icon_button(ui, Icon::Settings, "Ayarlar").clicked() {
            action = Some(NavigationAction::OpenSettings);
        }
        if widgets::icon_button(ui, Icon::Search, "Eşya, canavar, görev ve oyuncularda ara (Ctrl+K)").clicked() {
            action = Some(NavigationAction::OpenSearch);
        }
        ui.add_enabled_ui(history.can_go_forward, |ui| {
            if widgets::icon_button(ui, Icon::Forward, "İleri (Alt+→)").clicked() {
                action = Some(NavigationAction::Forward);
            }
        });
        ui.add_enabled_ui(history.can_go_back, |ui| {
            if widgets::icon_button(ui, Icon::Back, "Geri (Alt+←)").clicked() {
                action = Some(NavigationAction::Back);
            }
        });
    });
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_keys_round_trip() {
        for page in Page::all() {
            assert_eq!(Page::from_key(page.key()), Some(page));
            assert!(!page.label().is_empty());
        }
        assert_eq!(Page::from_key("nothing"), None);
    }

    #[test]
    fn the_menu_follows_the_window_until_the_user_decides() {
        assert!(is_menu_expanded(None, 1480.0));
        assert!(!is_menu_expanded(None, 900.0));
        assert!(is_menu_expanded(Some(true), 900.0));
        assert!(!is_menu_expanded(Some(false), 1480.0));
    }

    #[test]
    fn the_menu_grows_from_the_icons_to_the_names() {
        assert_eq!(menu_width(0.0), COLLAPSED_WIDTH);
        assert_eq!(menu_width(1.0), EXPANDED_WIDTH);
    }
}
