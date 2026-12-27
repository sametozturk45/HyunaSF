//! "Oyuncular": the list of characters and the page of one character: its values, everything it carries, its history,
//! and what can be changed. With the management channel closed, a change that the running server would overwrite is not
//! offered; the page says why.

use std::sync::Arc;

use eframe::egui::{self, Align2, Rect, RichText, Sense, Vec2};
use hyunasf_management::requests::{MAXIMUM_ANNOUNCEMENT_LENGTH, MAXIMUM_CHEQUE, MAXIMUM_GOLD};
use hyunasf_tools::management::clock::unix_now;
use hyunasf_tools::management::game_logs::CharacterFilter;
use hyunasf_tools::management::item_pages::{ItemPage, bag_pages, other_pages, stone_wear_cells, wear_cell_label};
use hyunasf_tools::management::biologist::BiologistMission;
use hyunasf_tools::management::items::{ItemPlace, OwnedItem};
use hyunasf_tools::management::players::{CharacterDetail, CharacterSummary, race_label};
use hyunasf_tools::management::presence::{Presence, presence_text};

use super::PageEvent;
use super::logs::GameLogView;
use super::server::refresh_line;
use crate::catalog::labels::grouped_number;
use crate::catalog::loader::Catalog;
use crate::catalog::players::{COSTUME_SLOTS, EQUIPMENT_SLOTS, FIGURE_SIZE, FigureSlot, MissionState, PlayerFilter, SLOT_SIDE, authority_label, filter_players, mission_state, player_caption, playtime_text, status_label, wait_text, wanted_amount};
use crate::catalog::relations::{map_label, yang_text};
use crate::ui::asset_service::AssetService;
use crate::ui::character_windows::{BiologistWindow, CashWindow, ItemWindow, WindowOutcome};
use crate::ui::gift_dialog::{GiftDialog, GiftOutcome, presence_tone};
use crate::ui::icons::Icon;
use crate::ui::item_slots::{self, CELL_SIDE, bonus_line, item_name, stone_names};
use crate::ui::management::{Change, Management, Overview};
use crate::ui::theme::{self, Palette, spacing, text_size};
use crate::ui::widgets::{self, Interaction, Tone};

const DETAIL_TABS: [&str; 4] = ["Genel", "Eşyalar", "Geçmiş", "Biyolog"];
const ROW_HEIGHT: f32 = 60.0;
/// Shown beside a disabled "Düzenle"; the reason with the remaining time is its tooltip.
const EDIT_NEEDS_OFFLINE: &str = "Yalnız oyuncu oyunda değilken düzenlenebilir.";
/// The badge of a character whose account was deleted.
const NO_ACCOUNT: &str = "Hesabı yok";
/// The figure is drawn this much larger than in the game, so its cells match the bag's.
const FIGURE_SCALE: f32 = CELL_SIDE / SLOT_SIDE;

/// A window over the page.
enum Dialog {
    Gift(GiftDialog),
    Remove { character_id: u32, item_id: u32, item_name: String },
    /// With the amounts that were shown when it was opened.
    Money { character_id: u32, shown: (i64, i64), gold: String, cheque: String },
    Kick { character_id: u32, name: String },
    Announcement { text: String },
    Status { character_id: u32, name: String, blocked: bool },
    Item(ItemWindow),
    Cash(CashWindow),
    Biologist(BiologistWindow),
}

/// A window of a character's page that is to be opened as soon as the character is loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerWindow {
    Cash,
    Biologist,
    /// The item with this id.
    Item(u32),
}

impl PlayerWindow {
    pub fn parse(parts: &[&str]) -> Option<Self> {
        match parts {
            ["cash"] => Some(Self::Cash),
            ["biologist"] => Some(Self::Biologist),
            ["item", id] => Some(Self::Item(id.parse().ok()?)),
            _ => None,
        }
    }
}

#[derive(Default)]
pub struct PlayersPage {
    search_text: String,
    filter: usize,
    /// The opened character.
    pub selected: Option<u32>,
    pub detail_tab: usize,
    /// 0 = equipment, 1 = costume, 2 = dragon stones.
    figure_tab: usize,
    /// The ordinary bag page, or one of the other pages by its label.
    bag_page: usize,
    other_page: Option<String>,
    /// The item whose details are shown, by id.
    selected_item: Option<u32>,
    history: GameLogView,
    dialog: Option<Dialog>,
    pub requested_window: Option<PlayerWindow>,
}

fn presence_dot(ui: &egui::Ui, center: egui::Pos2, presence: Presence) {
    let palette = Palette::of(ui);
    let color = if presence == Presence::Offline { palette.text_faint } else { presence_tone(presence).color(&palette) };
    ui.painter().circle(center, 6.0, color, egui::Stroke::new(2.0, palette.stone.bottom));
}

/// The medallion of a character: the first letter of the name, and whether the account is in the game.
fn paint_portrait(ui: &egui::Ui, center: egui::Pos2, radius: f32, character: &CharacterSummary) {
    let palette = Palette::of(ui);
    widgets::paint_medallion(ui, center, radius, palette.accent);
    let initial: String = character.name.chars().find(|letter| letter.is_alphanumeric()).unwrap_or('?').to_uppercase().collect();
    ui.painter().text(center, Align2::CENTER_CENTER, initial, theme::semibold(radius * 0.9), palette.accent);
    presence_dot(ui, center + Vec2::splat(radius * 0.72), character.presence);
}

pub fn map_text(overview: &Overview, map_index: i64) -> String {
    if map_index == 0 {
        return "Henüz oyuna girmedi".to_string();
    }
    overview.map_names.get(&map_index).map_or_else(|| format!("Harita {map_index}"), |name| map_label(name))
}

/// One character of a list; true when clicked. `with_columns` adds map, money and the last time played.
pub fn character_row(ui: &mut egui::Ui, character: &CharacterSummary, overview: &Overview, with_columns: bool) -> bool {
    let palette = Palette::of(ui);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    let interaction = Interaction::of(ui, &response);
    if interaction.hover > 0.0 {
        ui.painter().rect_filled(rect, 0.0, palette.surface_raised.gamma_multiply(interaction.hover));
    }
    ui.painter().hline(rect.x_range(), rect.bottom(), egui::Stroke::new(1.0, palette.well_border));
    paint_portrait(ui, egui::pos2(rect.left() + 32.0, rect.center().y), 20.0, character);
    let left = rect.left() + 66.0;
    let columns_width = if with_columns { (rect.width() * 0.52).min(620.0) } else { 210.0 };
    let name = widgets::clipped_text(ui, &character.name, theme::semibold(text_size::BODY), palette.text_bright, rect.right() - columns_width - left - 110.0, 1);
    let mut badge_left = left + name.size().x + 10.0;
    ui.painter().galley(egui::pos2(left, rect.top() + 10.0), name, palette.text_bright);
    if !character.authority.is_empty() {
        badge_left += widgets::paint_badge(ui, egui::pos2(badge_left, rect.top() + 20.0), authority_label(&character.authority), Tone::Accent) + 6.0;
    }
    if character.is_blocked() {
        widgets::paint_badge(ui, egui::pos2(badge_left, rect.top() + 20.0), &status_label(&character.account_status), Tone::Danger);
    } else if !character.has_account() {
        widgets::paint_badge(ui, egui::pos2(badge_left, rect.top() + 20.0), NO_ACCOUNT, Tone::Neutral);
    }
    let caption = widgets::clipped_text(ui, &player_caption(character), theme::regular(text_size::SMALL), palette.text_muted, rect.right() - columns_width - left - 10.0, 1);
    ui.painter().galley(egui::pos2(left, rect.top() + 33.0), caption, palette.text_muted);

    let two_lines = |x: f32, align: Align2, top: &str, bottom: &str, color| {
        ui.painter().text(egui::pos2(x, rect.top() + 12.0), align, top, theme::medium(text_size::SMALL), color);
        ui.painter().text(egui::pos2(x, rect.top() + 34.0), align, bottom, theme::regular(text_size::TINY), palette.text_faint);
    };
    let presence = presence_text(character.presence, unix_now());
    let presence_color = if character.presence == Presence::Offline { palette.text_muted } else { presence_tone(character.presence).color(&palette) };
    let last_play = character.last_play.get(..16).unwrap_or(&character.last_play);
    two_lines(rect.right() - 14.0, Align2::RIGHT_TOP, &presence, &format!("son oyun {last_play}"), presence_color);
    if with_columns {
        two_lines(rect.right() - columns_width, Align2::LEFT_TOP, &map_text(overview, character.map_index), &if character.has_account() { format!("hesap {}", character.login) } else { "hesabı silinmiş".to_string() }, palette.text);
        two_lines(rect.right() - columns_width * 0.40, Align2::RIGHT_TOP, &yang_text(character.gold), &format!("{} Won", character.cheque), palette.text);
    }
    interaction.paint_focus_ring(ui, rect.shrink(2.0));
    interaction.finish(response).clicked()
}

impl PlayersPage {
    pub fn show(&mut self, ui: &mut egui::Ui, management: &mut Management, catalog: Option<&Arc<Catalog>>, assets: &mut AssetService) -> Option<PageEvent> {
        let ctx = ui.ctx().clone();
        management.keep_overview_fresh(&ctx);
        match self.selected {
            Some(character_id) => self.show_detail(ui, management, character_id, catalog.map(Arc::as_ref), assets),
            None => self.show_list(ui, management),
        }
    }

    /// Opens the "give an item" window, from any page.
    pub fn open_gift(&mut self, character_id: Option<u32>, vnum: Option<u32>) {
        self.dialog = Some(Dialog::Gift(GiftDialog::new(character_id, vnum)));
    }

    pub fn open_announcement(&mut self) {
        self.dialog = Some(Dialog::Announcement { text: String::new() });
    }

    fn show_list(&mut self, ui: &mut egui::Ui, management: &mut Management) -> Option<PageEvent> {
        let mut event = None;
        widgets::page_header(ui, "Oyuncular", "Karakterler, üzerlerindekiler ve hesapları. Bir satıra tıklayarak karakterin sayfasını aç.");
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 460.0).clamp(200.0, 420.0);
            widgets::search_field(ui, &mut self.search_text, "Karakter, hesap ya da lonca…", width);
            ui.allocate_ui(egui::vec2(380.0, 32.0), |ui| widgets::segmented(ui, &PlayerFilter::LABELS, &mut self.filter));
        });
        refresh_line(ui, management);
        let Some(overview) = management.overview.value().cloned() else {
            match management.overview.problem() {
                Some(problem) => widgets::notice(ui, Tone::Danger, problem),
                None => widgets::skeleton_grid(ui, ROW_HEIGHT),
            }
            return None;
        };
        if let Err(problem) = &overview.facts {
            widgets::notice(ui, Tone::Danger, &format!("Veritabanı okunamadı: {problem}"));
            return None;
        }
        let characters = overview.characters();
        let positions = filter_players(characters, &self.search_text, PlayerFilter::ALL[self.filter]);
        if positions.is_empty() {
            widgets::empty_state(ui, "Eşleşen karakter yok", "Aramayı ya da süzgeci değiştirmeyi dene.");
            return None;
        }
        ui.add_space(spacing::SMALL);
        widgets::stone_panel(ui, egui::Margin::symmetric(6, 8), |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            let height = (positions.len() as f32 * ROW_HEIGHT).min(ui.available_height() - spacing::HUGE);
            egui::ScrollArea::vertical().id_salt("players").auto_shrink(false).max_height(height).show_rows(ui, ROW_HEIGHT, positions.len(), |ui, rows| {
                let with_columns = ui.available_width() >= 900.0;
                for position in rows {
                    let character = &characters[positions[position]];
                    if character_row(ui, character, &overview, with_columns) {
                        event = Some(PageEvent::OpenPlayer(character.id));
                    }
                }
            });
        });
        event
    }

    fn show_detail(&mut self, ui: &mut egui::Ui, management: &mut Management, character_id: u32, catalog: Option<&Catalog>, assets: &mut AssetService) -> Option<PageEvent> {
        let ctx = ui.ctx().clone();
        management.keep_character_fresh(&ctx, character_id);
        ui.horizontal(|ui| {
            if widgets::ghost_button(ui, Some(Icon::Back), "Oyuncular").clicked() {
                self.selected = None;
            }
            refresh_line(ui, management);
        });
        ui.add_space(spacing::SMALL);
        let Some(character) = management.character.value().cloned() else {
            match management.character.problem() {
                Some(problem) => widgets::notice(ui, Tone::Danger, problem),
                None => widgets::skeleton(ui, egui::vec2(ui.available_width(), 180.0)),
            }
            return None;
        };
        let overview = management.overview.value().cloned();
        if let Some(window) = self.requested_window.take() {
            self.open_window(&character, window);
        }
        self.show_hero(ui, management, &character);
        ui.add_space(spacing::SMALL);
        widgets::tab_bar(ui, &DETAIL_TABS, &mut self.detail_tab);
        ui.add_space(spacing::SMALL);
        match self.detail_tab {
            1 => {
                let mut event = None;
                egui::ScrollArea::vertical().id_salt("character_items").auto_shrink(false).show(ui, |ui| {
                    ui.set_width(ui.available_width() - spacing::MEDIUM);
                    event = self.show_items(ui, management, &character, catalog, assets);
                    ui.add_space(spacing::GIANT);
                });
                event
            }
            2 => {
                let filter = CharacterFilter { id: character.summary.id, name: character.summary.name.clone() };
                let paths = management.paths().clone();
                self.history.show(ui, &paths, catalog, Some(&filter))
            }
            3 => {
                let mut event = None;
                egui::ScrollArea::vertical().id_salt("character_biologist").auto_shrink(false).show(ui, |ui| {
                    ui.set_width(ui.available_width() - spacing::MEDIUM);
                    event = self.show_biologist(ui, management, &character, catalog, assets);
                    ui.add_space(spacing::GIANT);
                });
                event
            }
            _ => {
                egui::ScrollArea::vertical().id_salt("character_facts").auto_shrink(false).show(ui, |ui| {
                    ui.set_width(ui.available_width() - spacing::MEDIUM);
                    show_facts(ui, &character, overview.as_deref());
                    ui.add_space(spacing::GIANT);
                });
                None
            }
        }
    }

    fn open_window(&mut self, character: &CharacterDetail, window: PlayerWindow) {
        let id = character.summary.id;
        self.dialog = match window {
            PlayerWindow::Cash => Some(Dialog::Cash(CashWindow::new(id, character.cash))),
            PlayerWindow::Biologist => Some(Dialog::Biologist(BiologistWindow::new(id, character.biologist, &character.biologist_missions))),
            PlayerWindow::Item(item_id) => {
                self.selected_item = Some(item_id);
                character.items.iter().find(|item| item.id == item_id).map(|item| Dialog::Item(ItemWindow::new(id, item)))
            }
        };
    }

    /// The missions of the biologist and how far the character is.
    fn show_biologist(&mut self, ui: &mut egui::Ui, management: &Management, character: &CharacterDetail, catalog: Option<&Catalog>, assets: &mut AssetService) -> Option<PageEvent> {
        let mut event = None;
        let (progress, missions) = (character.biologist, &character.biologist_missions);
        widgets::card(ui, |ui| {
            let palette = Palette::of(ui);
            widgets::section_title(ui, "Biyolog");
            ui.add_space(spacing::TINY);
            let done = usize::from(progress.mission).min(missions.len());
            let current = missions.iter().find(|mission| mission.number == progress.mission);
            let line = match current {
                Some(mission) => format!("{done} / {} görev bitti · {} / {} eşya teslim edildi · sonraki teslim {}", missions.len(), progress.collected, mission.item_count, wait_text(progress.ready_at, unix_now())),
                None => "Bütün görevler bitti".to_string(),
            };
            ui.label(RichText::new(line).color(palette.text));
            widgets::progress_bar(ui, done as f32 / missions.len().max(1) as f32, Tone::Accent);
            ui.add_space(spacing::SMALL);
            let refusal = management.stored_refusal(&character.summary);
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!management.is_changing() && !missions.is_empty(), |ui| {
                    guarded(ui, refusal.as_deref(), |ui| {
                        if widgets::ghost_button(ui, Some(Icon::Settings), "Düzenle").clicked() {
                            self.open_window(character, PlayerWindow::Biologist);
                        }
                    });
                });
                if refusal.is_some() {
                    ui.label(RichText::new(EDIT_NEEDS_OFFLINE).font(theme::regular(text_size::SMALL)).color(palette.text_muted));
                }
            });
            widgets::divider(ui);
            for mission in missions {
                if mission_row(ui, mission, mission_state(progress, mission), progress.collected, catalog, assets) {
                    event = Some(PageEvent::OpenItem(mission.item_vnum));
                }
            }
        });
        event
    }

    /// Portrait, name and the actions.
    fn show_hero(&mut self, ui: &mut egui::Ui, management: &Management, character: &CharacterDetail) {
        let palette = Palette::of(ui);
        let summary = &CharacterSummary { presence: management.presence_of(&character.summary), ..character.summary.clone() };
        widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                let (portrait, _) = ui.allocate_exact_size(Vec2::splat(76.0), Sense::hover());
                paint_portrait(ui, portrait.center(), 36.0, summary);
                ui.add_space(spacing::SMALL);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 5.0;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&summary.name).font(theme::semibold(24.0)).color(palette.text_bright));
                        widgets::badge(ui, &presence_text(summary.presence, unix_now()), presence_tone(summary.presence));
                        if !summary.authority.is_empty() {
                            widgets::badge(ui, authority_label(&summary.authority), Tone::Accent);
                        }
                        if summary.is_blocked() {
                            widgets::badge(ui, &status_label(&summary.account_status), Tone::Danger);
                        } else if !summary.has_account() {
                            widgets::badge(ui, NO_ACCOUNT, Tone::Neutral);
                        }
                    });
                    ui.label(RichText::new(player_caption(summary)).color(palette.text_muted));
                    ui.horizontal_wrapped(|ui| {
                        let refusal = management.refusal(summary);
                        ui.add_enabled_ui(!management.is_changing(), |ui| {
                            if widgets::primary_button(ui, Some(Icon::Gift), "Eşya ver").clicked() {
                                self.open_gift(Some(summary.id), None);
                            }
                            guarded(ui, refusal.as_deref(), |ui| {
                                if widgets::ghost_button(ui, Some(Icon::Coin), "Parayı değiştir").clicked() {
                                    self.dialog = Some(Dialog::Money { character_id: summary.id, shown: (summary.gold, summary.cheque), gold: summary.gold.to_string(), cheque: summary.cheque.to_string() });
                                }
                            });
                            if summary.has_account() && widgets::ghost_button(ui, Some(Icon::Coin), "EP ver").clicked() {
                                self.open_window(character, PlayerWindow::Cash);
                            }
                            let label = if summary.is_blocked() { "Engeli kaldır" } else { "Hesabı engelle" };
                            if summary.has_account() && widgets::ghost_button(ui, Some(Icon::Lock), label).clicked() {
                                self.dialog = Some(Dialog::Status { character_id: summary.id, name: summary.name.clone(), blocked: !summary.is_blocked() });
                            }
                            if management.overview.value().is_some_and(|overview| overview.in_game(summary.id).is_some()) && widgets::ghost_button(ui, Some(Icon::Cross), "Oyundan at").clicked() {
                                self.dialog = Some(Dialog::Kick { character_id: summary.id, name: summary.name.clone() });
                            }
                        });
                        if management.is_changing() {
                            ui.label(RichText::new("Uygulanıyor…").color(palette.text_muted));
                        }
                    });
                });
            });
        });
    }

    fn show_items(&mut self, ui: &mut egui::Ui, management: &Management, character: &CharacterDetail, catalog: Option<&Catalog>, assets: &mut AssetService) -> Option<PageEvent> {
        let mut event = None;
        let figure_width = FIGURE_SIZE.0 * FIGURE_SCALE + 40.0;
        let bag_width = CELL_SIDE * 8.0 + 40.0;
        let gap = spacing::LARGE;
        let side_by_side = ui.available_width() >= figure_width + bag_width + 300.0 + gap * 2.0;
        let card_height = CELL_SIDE * 9.0 + 120.0;
        if side_by_side {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                let details_width = ui.available_width() - figure_width - bag_width - gap * 2.0;
                fixed_card(ui, egui::vec2(figure_width, card_height), |ui| self.show_figure(ui, character, catalog, assets));
                fixed_card(ui, egui::vec2(bag_width, card_height), |ui| self.show_bag(ui, character, catalog, assets));
                fixed_card(ui, egui::vec2(details_width, card_height), |ui| event = self.show_item_details(ui, management, character, catalog, assets));
            });
        } else {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                fixed_card(ui, egui::vec2(figure_width, card_height), |ui| self.show_figure(ui, character, catalog, assets));
                fixed_card(ui, egui::vec2(bag_width, card_height), |ui| self.show_bag(ui, character, catalog, assets));
            });
            ui.add_space(gap);
            widgets::card(ui, |ui| event = self.show_item_details(ui, management, character, catalog, assets));
        }
        event
    }

    /// What the character wears.
    fn show_figure(&mut self, ui: &mut egui::Ui, character: &CharacterDetail, catalog: Option<&Catalog>, assets: &mut AssetService) {
        let palette = Palette::of(ui);
        widgets::section_title(ui, "Üzerinde");
        ui.add_space(spacing::TINY);
        widgets::segmented(ui, &["Donanım", "Kostüm", "Simya"], &mut self.figure_tab);
        ui.add_space(spacing::MEDIUM);
        let worn = |cell: u16| character.items.iter().find(|item| item.place == ItemPlace::Equipment && item.cell == cell);
        if self.figure_tab == 2 {
            for (deck, cells) in stone_wear_cells().into_iter().enumerate() {
                ui.label(RichText::new(format!("{}. deste", deck + 1)).font(theme::medium(text_size::SMALL)).color(palette.text_muted));
                self.show_worn_row(ui, cells.collect(), &worn, catalog, assets);
                ui.add_space(spacing::MEDIUM);
            }
            return;
        }
        let slots: &[FigureSlot] = if self.figure_tab == 1 { &COSTUME_SLOTS } else { &EQUIPMENT_SLOTS };
        let (area, _) = ui.allocate_exact_size(egui::vec2(FIGURE_SIZE.0, FIGURE_SIZE.1) * FIGURE_SCALE, Sense::hover());
        for slot in slots {
            let rect = Rect::from_min_size(area.min + egui::vec2(slot.left, slot.top) * FIGURE_SCALE, egui::vec2(SLOT_SIDE, slot.height) * FIGURE_SCALE);
            self.show_worn(ui, rect, slot.cell, worn(slot.cell), catalog, assets);
        }
        // Whatever is worn in a cell neither figure nor deck shows is still listed.
        let shown = |cell: u16| EQUIPMENT_SLOTS.iter().chain(&COSTUME_SLOTS).any(|slot| slot.cell == cell) || stone_wear_cells().iter().any(|cells| cells.contains(&cell));
        let rest: Vec<u16> = character.items.iter().filter(|item| item.place == ItemPlace::Equipment && !shown(item.cell)).map(|item| item.cell).collect();
        if !rest.is_empty() {
            ui.add_space(spacing::SMALL);
            ui.label(RichText::new("Diğer").font(theme::medium(text_size::SMALL)).color(palette.text_muted));
            self.show_worn_row(ui, rest, &worn, catalog, assets);
        }
    }

    fn show_worn_row<'item>(&mut self, ui: &mut egui::Ui, cells: Vec<u16>, worn: &impl Fn(u16) -> Option<&'item OwnedItem>, catalog: Option<&Catalog>, assets: &mut AssetService) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(4.0);
            for cell in cells {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(CELL_SIDE), Sense::hover());
                self.show_worn(ui, rect, cell, worn(cell), catalog, assets);
            }
        });
    }

    fn show_worn(&mut self, ui: &mut egui::Ui, rect: Rect, cell: u16, item: Option<&OwnedItem>, catalog: Option<&Catalog>, assets: &mut AssetService) {
        let label = wear_cell_label(cell);
        match item {
            Some(item) => {
                if item_slots::show_item(ui, rect, item, &label, self.selected_item == Some(item.id), catalog, assets).clicked() {
                    self.selected_item = Some(item.id);
                }
            }
            None => {
                item_slots::paint_cell(ui, rect);
                ui.interact(rect, ui.scope_id().with(("empty_wear_cell", cell)), Sense::hover()).on_hover_text(format!("{label}: boş"));
            }
        }
    }

    /// The carried and stored items, one page at a time.
    fn show_bag(&mut self, ui: &mut egui::Ui, character: &CharacterDetail, catalog: Option<&Catalog>, assets: &mut AssetService) {
        let palette = Palette::of(ui);
        let bag = bag_pages();
        let others = other_pages(&character.items);
        let count_on = |page: &ItemPage| character.items.iter().filter(|item| page.holds(item)).count();
        widgets::section_title(ui, "Çanta");
        ui.add_space(spacing::TINY);
        ui.horizontal(|ui| {
            // No bag page is marked while one of the other pages is open.
            let mut chosen = if self.other_page.is_some() { bag.len() } else { self.bag_page };
            ui.allocate_ui(egui::vec2(170.0, 32.0), |ui| {
                if widgets::segmented(ui, &["I", "II", "III", "IV"], &mut chosen) {
                    self.bag_page = chosen;
                    self.other_page = None;
                }
            });
            if !others.is_empty() {
                let shown = self.other_page.clone().unwrap_or_else(|| "Diğer sayfalar".to_string());
                widgets::dropdown(ui, "other_pages", &shown, 150.0, |ui| {
                    for page in &others {
                        if widgets::dropdown_choice(ui, &format!("{}  ({})", page.label, count_on(page)), self.other_page.as_ref() == Some(&page.label)) {
                            self.other_page = Some(page.label.clone());
                        }
                    }
                });
            }
        });
        ui.add_space(spacing::MEDIUM);
        let page = self.other_page.as_ref().and_then(|label| others.iter().find(|page| page.label == *label)).unwrap_or(&bag[self.bag_page.min(bag.len() - 1)]);
        ui.vertical_centered(|ui| {
            if let Some(clicked) = item_slots::show_page(ui, page, &character.items, self.selected_item, catalog, assets) {
                self.selected_item = Some(clicked);
            }
            ui.label(RichText::new(format!("{} · {} eşya", page.label, count_on(page))).font(theme::regular(text_size::SMALL)).color(palette.text_faint));
        });
    }

    fn show_item_details(&mut self, ui: &mut egui::Ui, management: &Management, character: &CharacterDetail, catalog: Option<&Catalog>, assets: &mut AssetService) -> Option<PageEvent> {
        let palette = Palette::of(ui);
        let mut event = None;
        widgets::section_title(ui, "Seçili eşya");
        ui.add_space(spacing::TINY);
        let Some(item) = self.selected_item.and_then(|id| character.items.iter().find(|item| item.id == id)) else {
            ui.label(RichText::new("Ayrıntılarını görmek için bir eşyaya tıkla.").color(palette.text_muted));
            return None;
        };
        let name = item_name(catalog, item.vnum);
        ui.horizontal(|ui| {
            let (well, _) = ui.allocate_exact_size(egui::vec2(60.0, 76.0), Sense::hover());
            widgets::paint_well(ui, well);
            if let Some(record) = catalog.and_then(|catalog| catalog.item(item.vnum)) {
                super::items::paint_item_icon(ui, well.shrink(5.0), record, assets, 2.0);
            }
            ui.vertical(|ui| {
                ui.label(RichText::new(&name).font(theme::semibold(text_size::BODY + 1.0)).color(palette.text_bright));
                let place = if item.place == ItemPlace::Equipment { wear_cell_label(item.cell) } else { item.place.label().to_string() };
                ui.label(RichText::new(format!("{place} · {} adet", grouped_number(i64::from(item.count)))).font(theme::regular(text_size::SMALL)).color(palette.text_muted));
                ui.label(RichText::new(format!("No. {} · eşya no {}", item.vnum, item.id)).font(theme::regular(text_size::TINY)).color(palette.text_faint));
            });
        });
        widgets::divider(ui);
        for bonus in &item.random_bonuses {
            ui.label(RichText::new(bonus_line(&bonus.apply, i64::from(bonus.value))).color(palette.accent)).on_hover_text("Eşya oluşurken belirlenen özellik");
        }
        for bonus in &item.bonuses {
            ui.label(RichText::new(bonus_line(&bonus.apply, i64::from(bonus.value))).color(if bonus.value < 0 { palette.danger } else { palette.success }));
        }
        let stones = stone_names(catalog, item);
        for stone in &stones {
            ui.label(RichText::new(format!("Taş: {stone}")).color(palette.text));
        }
        if item.look != 0 {
            ui.label(RichText::new(format!("Görünüm: {}", item_name(catalog, item.look))).color(palette.text_muted));
        }
        if item.bonuses.is_empty() && item.random_bonuses.is_empty() && stones.is_empty() {
            ui.label(RichText::new("Efsunu ya da taşı yok.").color(palette.text_muted));
        }
        ui.add_space(spacing::MEDIUM);
        let edit_refusal = management.stored_refusal(&character.summary);
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(!management.is_changing(), |ui| {
                if catalog.and_then(|catalog| catalog.item(item.vnum)).is_some() {
                    guarded(ui, edit_refusal.as_deref(), |ui| {
                        if widgets::primary_button(ui, Some(Icon::Settings), "Düzenle").clicked() {
                            self.open_window(character, PlayerWindow::Item(item.id));
                        }
                    });
                }
                guarded(ui, management.item_refusal(&character.summary, item).as_deref(), |ui| {
                    if widgets::ghost_button(ui, Some(Icon::Trash), "Sil").clicked() {
                        self.dialog = Some(Dialog::Remove { character_id: character.summary.id, item_id: item.id, item_name: name.clone() });
                    }
                });
            });
            if widgets::ghost_button(ui, Some(Icon::Items), "Eşyanın sayfası").clicked() {
                event = Some(PageEvent::OpenItem(item.vnum));
            }
        });
        if edit_refusal.is_some() {
            ui.label(RichText::new(EDIT_NEEDS_OFFLINE).font(theme::regular(text_size::SMALL)).color(palette.text_muted));
        }
        event
    }

    /// The windows over the page, and what came of the last change. Drawn on every page: an item can be given from its
    /// own page too.
    pub fn show_dialogs(&mut self, ctx: &egui::Context, management: &mut Management, catalog: Option<&Arc<Catalog>>, assets: &mut AssetService) {
        let mut change = None;
        let keep = match &mut self.dialog {
            None => true,
            Some(Dialog::Gift(dialog)) => {
                management.keep_overview_fresh(ctx);
                let overview = management.overview.value().cloned();
                let characters = overview.as_ref().map_or(&[][..], |overview| overview.characters());
                match catalog {
                    None => true, // the window appears once the items are loaded
                    Some(catalog) => match dialog.show(ctx, catalog, characters, management.is_channel_open(), assets) {
                        GiftOutcome::KeepOpen => true,
                        GiftOutcome::Close => false,
                        GiftOutcome::Give(gift) => {
                            change = Some(gift);
                            false
                        }
                    },
                }
            }
            Some(Dialog::Item(window)) => match catalog {
                None => true, // the window appears once the items are loaded
                Some(catalog) => settle(window.show(ctx, catalog, assets), &mut change),
            },
            Some(Dialog::Cash(window)) => settle(window.show(ctx), &mut change),
            Some(Dialog::Biologist(window)) => match catalog {
                None => true,
                Some(catalog) => settle(window.show(ctx, catalog), &mut change),
            },
            Some(Dialog::Remove { character_id, item_id, item_name }) => {
                let question = format!("{item_name} kalıcı olarak silinecek. Geri alınamaz.");
                confirm(ctx, "Eşyayı sil", &question, "Sil", true, || change = Some(Change::RemoveItem { character_id: *character_id, item_id: *item_id, item_name: item_name.clone() }))
            }
            Some(Dialog::Status { character_id, name, blocked }) => {
                let (title, question, action) = if *blocked {
                    ("Hesabı engelle", format!("{name} karakterinin hesabı bir daha giriş yapamayacak. Şu an oyundaysa ayrıca \"Oyundan at\" gerekir."), "Engelle")
                } else {
                    ("Engeli kaldır", format!("{name} karakterinin hesabı yeniden giriş yapabilecek."), "Engeli kaldır")
                };
                confirm(ctx, title, &question, action, true, || change = Some(Change::SetBlocked { character_id: *character_id, blocked: *blocked }))
            }
            Some(Dialog::Kick { character_id, name }) => {
                let question = format!("{name} kaydedilip oyundan atılacak. Hesabı engelli değilse hemen yeniden girebilir.");
                confirm(ctx, "Oyundan at", &question, "At", true, || change = Some(Change::Kick { character_id: *character_id }))
            }
            Some(Dialog::Announcement { text }) => show_announcement(ctx, text, management, &mut change),
            Some(Dialog::Money { character_id, shown, gold, cheque }) => {
                let mut open = true;
                let still_open = widgets::modal(ctx, "money_dialog", "Parayı değiştir", egui::vec2(380.0, 260.0), |ui| {
                    let palette = Palette::of(ui);
                    for (label, text) in [(format!("Yang (en çok {})", grouped_number(i64::from(MAXIMUM_GOLD))), &mut *gold), (format!("Won (en çok {})", grouped_number(i64::from(MAXIMUM_CHEQUE))), &mut *cheque)] {
                        ui.label(RichText::new(&label).font(theme::medium(text_size::SMALL)).color(palette.accent));
                        ui.add(egui::TextEdit::singleline(text).id_salt(label).desired_width(f32::INFINITY).margin(egui::Margin::symmetric(10, 7)));
                    }
                    ui.label(RichText::new("Yazdığın miktar yeni değer olur.").font(theme::regular(text_size::SMALL)).color(palette.text_faint));
                    ui.add_space(spacing::SMALL);
                    // Nothing to do when both fields still say what they said at first.
                    let amounts = wanted_amount(gold, shown.0, MAXIMUM_GOLD).ok().zip(wanted_amount(cheque, shown.1, MAXIMUM_CHEQUE).ok()).filter(|amounts| *amounts != (None, None));
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(amounts.is_some(), |ui| {
                            if widgets::primary_button(ui, Some(Icon::Check), "Değiştir").clicked()
                                && let Some((gold, cheque)) = amounts
                            {
                                change = Some(Change::SetMoney { character_id: *character_id, gold, cheque });
                                open = false;
                            }
                        });
                        if widgets::ghost_button(ui, None, "Vazgeç").clicked() {
                            open = false;
                        }
                    });
                });
                still_open && open
            }
        };
        if !keep {
            self.dialog = None;
        }
        if let Some(change) = change {
            management.apply(ctx, change);
        }
        show_notice(ctx, management);
    }
}

/// Keeps what a window asks for; false when it is to be closed.
fn settle(outcome: WindowOutcome, change: &mut Option<Change>) -> bool {
    match outcome {
        WindowOutcome::KeepOpen => true,
        WindowOutcome::Close => false,
        WindowOutcome::Apply(wanted) => {
            *change = Some(wanted);
            false
        }
    }
}

/// One mission of the biologist; true when its item was clicked.
fn mission_row(ui: &mut egui::Ui, mission: &BiologistMission, state: MissionState, collected: u16, catalog: Option<&Catalog>, assets: &mut AssetService) -> bool {
    let palette = Palette::of(ui);
    let mut clicked = false;
    ui.horizontal(|ui| {
        let (well, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
        widgets::paint_well(ui, well);
        if let Some(record) = catalog.and_then(|catalog| catalog.item(mission.item_vnum)) {
            super::items::paint_item_icon(ui, well.shrink(3.0), record, assets, 1.0);
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{}.", u32::from(mission.number) + 1)).font(theme::medium(text_size::BODY)).color(palette.text_muted));
                clicked = widgets::link(ui, &item_name(catalog, mission.item_vnum)).clicked();
                let (text, tone) = match state {
                    MissionState::Done => ("Bitti".to_string(), Tone::Success),
                    MissionState::Current => (format!("{collected} / {}", mission.item_count), Tone::Accent),
                    MissionState::Ahead => ("Sırada".to_string(), Tone::Neutral),
                };
                widgets::badge(ui, &text, tone);
            });
            ui.label(RichText::new(format!("Seviye {} · {} adet · kabul şansı %{} · teslimler arası {} dakika", mission.required_level, mission.item_count, mission.chance, mission.cooldown_seconds / 60)).font(theme::regular(text_size::SMALL)).color(palette.text_muted));
        });
    });
    ui.add_space(spacing::TINY);
    clicked
}

/// The window that writes an announcement; false when it is to be closed.
fn show_announcement(ctx: &egui::Context, text: &mut String, management: &Management, change: &mut Option<Change>) -> bool {
    let mut open = true;
    let still_open = widgets::modal(ctx, "announcement_dialog", "Duyuru yap", egui::vec2(520.0, 200.0), |ui| {
        let palette = Palette::of(ui);
        ui.label(RichText::new(format!("Bütün kanallarda oyundaki herkes görür (en çok {MAXIMUM_ANNOUNCEMENT_LENGTH} karakter).")).font(theme::regular(text_size::SMALL)).color(palette.text_muted));
        ui.add(egui::TextEdit::singleline(text).char_limit(MAXIMUM_ANNOUNCEMENT_LENGTH as usize).desired_width(f32::INFINITY).margin(egui::Margin::symmetric(10, 7)));
        ui.add_space(spacing::MEDIUM);
        ui.horizontal(|ui| {
            ui.add_enabled_ui(!text.trim().is_empty() && !management.is_changing(), |ui| {
                if widgets::primary_button(ui, Some(Icon::Check), "Duyur").clicked() {
                    *change = Some(Change::Announce { text: text.trim().to_string() });
                    open = false;
                }
            });
            if widgets::ghost_button(ui, None, "Vazgeç").clicked() {
                open = false;
            }
        });
    });
    still_open && open
}

/// A question with one action; false when the window is to be closed.
fn confirm(ctx: &egui::Context, title: &str, question: &str, action: &str, primary: bool, on_confirm: impl FnOnce()) -> bool {
    let mut open = true;
    let mut on_confirm = Some(on_confirm);
    let still_open = widgets::modal(ctx, "confirm_dialog", title, egui::vec2(420.0, 150.0), |ui| {
        let palette = Palette::of(ui);
        ui.label(RichText::new(question).color(palette.text));
        ui.add_space(spacing::MEDIUM);
        ui.horizontal(|ui| {
            let button = if primary { widgets::primary_button(ui, None, action) } else { widgets::ghost_button(ui, None, action) };
            if button.clicked()
                && let Some(on_confirm) = on_confirm.take()
            {
                on_confirm();
                open = false;
            }
            if widgets::ghost_button(ui, None, "Vazgeç").clicked() {
                open = false;
            }
        });
    });
    still_open && open
}

/// The result of the last change at the bottom of the window, until it is dismissed.
fn show_notice(ctx: &egui::Context, management: &mut Management) {
    let Some((tone, text)) = management.notice.clone() else { return };
    let mut dismissed = false;
    egui::Area::new(egui::Id::unique("change_notice")).anchor(Align2::CENTER_BOTTOM, [0.0, -24.0]).order(egui::Order::Foreground).show(ctx, |ui| {
        widgets::stone_panel(ui, egui::Margin::symmetric(18, 12), |ui| {
            ui.set_max_width(640.0);
            ui.horizontal(|ui| {
                let palette = Palette::of(ui);
                ui.add(egui::Label::new(RichText::new(&text).color(tone.color(&palette))).wrap());
                dismissed = widgets::icon_button(ui, Icon::Cross, "Kapat").clicked();
            });
        });
    });
    if dismissed {
        management.notice = None;
    }
}

/// Disables what `add_contents` draws while the server would overwrite the change, and says why on hover.
fn guarded(ui: &mut egui::Ui, refusal: Option<&str>, add_contents: impl FnOnce(&mut egui::Ui)) {
    let response = ui.add_enabled_ui(refusal.is_none(), add_contents).response;
    if let Some(refusal) = refusal {
        response.on_hover_text(refusal).on_disabled_hover_text(refusal);
    }
}

fn fixed_card(ui: &mut egui::Ui, size: Vec2, add_contents: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(size, egui::Layout::top_down(egui::Align::Min), |ui| {
        widgets::stone_panel(ui, egui::Margin::same(20), |ui| {
            ui.set_width(size.x - 40.0);
            ui.set_min_height(size.y - 40.0);
            add_contents(ui);
        });
    });
}

fn show_facts(ui: &mut egui::Ui, character: &CharacterDetail, overview: Option<&Overview>) {
    let summary = &character.summary;
    let fact = |label: &str, value: String| (label.to_string(), value);
    let number = |label: &str, value: i64| fact(label, grouped_number(value));
    widgets::card(ui, |ui| {
        widgets::section_title(ui, "Karakter");
        ui.add_space(spacing::SMALL);
        let map = overview.map_or_else(|| format!("Harita {}", summary.map_index), |overview| map_text(overview, summary.map_index));
        widgets::fact_grid(
            ui,
            &[
                fact("Sınıf", race_label(summary.race).to_string()),
                number("Seviye", i64::from(summary.level)),
                number("Deneyim", character.experience),
                number("Derece puanı", character.alignment),
                fact("Yang", grouped_number(summary.gold)),
                number("Won", summary.cheque),
                number("HP", character.health),
                number("SP", character.mana),
                number("Canlılık", character.vitality),
                number("Zeka", character.intelligence),
                number("Güç", character.strength),
                number("Çeviklik", character.dexterity),
                number("Boştaki statü puanı", character.stat_points),
                number("Boştaki beceri puanı", character.skill_points),
                number("At seviyesi", character.horse_level),
                fact("Lonca", if summary.guild.is_empty() { "Yok".to_string() } else { summary.guild.clone() }),
                fact("Yer", format!("{map} ({}, {})", character.x, character.y)),
                fact("Oyunda geçen süre", playtime_text(summary.playtime_minutes)),
                fact("Son oyun", format!("{} (UTC)", summary.last_play)),
            ],
        );
    });
    ui.add_space(spacing::LARGE);
    widgets::card(ui, |ui| {
        widgets::section_title(ui, "Hesap");
        ui.add_space(spacing::SMALL);
        let status = if !summary.has_account() { NO_ACCOUNT.to_string() } else if summary.is_blocked() { status_label(&summary.account_status) } else { "Açık".to_string() };
        let others = if character.other_characters.is_empty() { "Yok".to_string() } else { character.other_characters.join(", ") };
        widgets::fact_grid(ui, &[fact("Kullanıcı adı", summary.login.clone()), number("Hesap no", i64::from(summary.account_id)), fact("Giriş", status), fact("Açılış", format!("{} (UTC)", character.account_created)), number("EP (nesne market parası)", character.cash), fact("Diğer karakterleri", others)]);
    });
}
