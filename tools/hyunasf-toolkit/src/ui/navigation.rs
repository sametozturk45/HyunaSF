//! The bar at the top: the seal, back and forward, one tab per page in three groups, the search and the settings. Tabs
//! give up their icons and then their words as the window gets narrower; the open page always keeps its name.

use eframe::egui::{self, Align2, Color32, Rect, Sense, Vec2};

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
}

/// Height of the bar.
pub const HEIGHT: f32 = 60.0;
const TAB_HEIGHT: f32 = 40.0;
const ICON_SIDE: f32 = 17.0;
/// Space a group's gem takes.
const GROUP_GAP: f32 = 21.0;

/// How much a tab shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Detail {
    IconAndLabel,
    Label,
    /// The open page still shows its label.
    Icon,
}

/// Width of a tab whose label is `label_width` wide.
fn tab_width(detail: Detail, open: bool, label_width: f32) -> f32 {
    match detail {
        Detail::IconAndLabel => label_width + ICON_SIDE + 31.0,
        Detail::Label => label_width + 24.0,
        Detail::Icon if open => label_width + ICON_SIDE + 31.0,
        Detail::Icon => ICON_SIDE + 22.0,
    }
}

/// The most detailed look whose tabs fit into `available`.
fn detail_that_fits(available: f32, label_widths: &[(Page, f32)], current: Page) -> Detail {
    let gaps = GROUP_GAP * (GROUPS.len() - 1) as f32;
    let width = |detail: Detail| label_widths.iter().map(|(page, width)| tab_width(detail, *page == current, *width)).sum::<f32>() + gaps;
    [Detail::IconAndLabel, Detail::Label].into_iter().find(|detail| width(*detail) <= available).unwrap_or(Detail::Icon)
}

/// One page's tab; returns true when clicked.
fn tab(ui: &mut egui::Ui, page: Page, selected: bool, detail: Detail) -> bool {
    let galley = ui.painter().layout_no_wrap(page.label().to_string(), theme::medium(text_size::BODY), Color32::PLACEHOLDER);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(tab_width(detail, selected, galley.size().x), TAB_HEIGHT), Sense::click());
    let interaction = Interaction::of(ui, &response);
    let selection = ui.ctx().animate_bool_with_time(response.id.with("selected"), selected, 0.15);
    let color = widgets::paint_tab(ui, rect, &interaction, selection);
    let (shows_icon, shows_label) = (detail != Detail::Label, detail != Detail::Icon || selected);
    let mut left = rect.left() + if shows_label { 12.0 } else { 11.0 };
    if shows_icon {
        icons::paint(ui.painter(), Rect::from_center_size(egui::pos2(left + ICON_SIDE / 2.0, rect.center().y), Vec2::splat(ICON_SIDE)), page.icon(), color);
        left += ICON_SIDE + 7.0;
    }
    if shows_label {
        ui.painter().galley(egui::pos2(left, rect.center().y - galley.size().y / 2.0), galley, color);
    }
    let response = interaction.finish(response);
    let response = if shows_label { response } else { response.on_hover_text(page.label()) };
    response.clicked()
}

/// What the history allows right now.
#[derive(Debug, Clone, Copy, Default)]
pub struct HistoryState {
    pub can_go_back: bool,
    pub can_go_forward: bool,
}

pub fn show(ui: &mut egui::Ui, current: Page, version: &str, history: HistoryState) -> Option<NavigationAction> {
    let palette = Palette::of(ui);
    let mut action = None;
    let bar = ui.max_rect();
    let wide = bar.width() >= 1180.0;

    // Brand.
    let seal = Rect::from_center_size(egui::pos2(bar.left() + 38.0, bar.center().y), Vec2::splat(44.0));
    ui.painter().add(ornaments::seal(ui.ctx(), seal));
    let mut left = seal.right() + spacing::SMALL;
    if wide {
        ui.painter().text(egui::pos2(left, bar.center().y - 9.0), Align2::LEFT_CENTER, "HyunaSF", theme::semibold(16.0), palette.text_bright);
        ui.painter().text(egui::pos2(left, bar.center().y + 10.0), Align2::LEFT_CENTER, format!("ToolKit {version}"), theme::regular(text_size::TINY), palette.accent);
        left += 84.0;
    }

    // The right end first: the tabs take what is left between the two.
    let right_area = Rect::from_min_max(egui::pos2(left, bar.top()), egui::pos2(bar.right() - spacing::LARGE, bar.bottom()));
    let right = ui.scope_builder(egui::UiBuilder::new().max_rect(right_area).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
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
        ui.min_rect().left()
    });

    let tabs_area = Rect::from_min_max(egui::pos2(left, bar.top()), egui::pos2(right.inner - spacing::SMALL, bar.bottom()));
    let label_widths: Vec<(Page, f32)> = Page::all().map(|page| (page, ui.painter().layout_no_wrap(page.label().to_string(), theme::medium(text_size::BODY), Color32::PLACEHOLDER).size().x)).collect();
    let detail = detail_that_fits(tabs_area.width(), &label_widths, current);
    ui.scope_builder(egui::UiBuilder::new().max_rect(tabs_area).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (position, group) in GROUPS.iter().enumerate() {
            if position > 0 {
                let (gap, _) = ui.allocate_exact_size(egui::vec2(GROUP_GAP, TAB_HEIGHT), Sense::hover());
                ui.painter().add(ornaments::gem(ui.ctx(), gap.center()));
            }
            for page in *group {
                if tab(ui, *page, *page == current, detail) {
                    action = Some(NavigationAction::Open(*page));
                }
            }
        }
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
    fn tabs_shed_detail_as_the_bar_shrinks() {
        let widths: Vec<(Page, f32)> = Page::all().map(|page| (page, 70.0)).collect();
        assert_eq!(detail_that_fits(2000.0, &widths, Page::Home), Detail::IconAndLabel);
        assert_eq!(detail_that_fits(920.0, &widths, Page::Home), Detail::Label);
        assert_eq!(detail_that_fits(500.0, &widths, Page::Home), Detail::Icon);
        let narrowest: f32 = widths.iter().map(|(page, width)| tab_width(Detail::Icon, *page == Page::Home, *width)).sum();
        assert!(narrowest + 3.0 * GROUP_GAP < 620.0, "fits into the smallest window");
    }
}
