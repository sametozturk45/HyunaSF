//! "Eşya ver": choose an item (search on the left), then the receiver, the count, bonuses and stones on the right.

use eframe::egui::{self, Align2, Rect, RichText, Sense, Stroke, Vec2};
use hyunasf_tools::management::players::CharacterSummary;

use super::asset_service::AssetService;
use super::icons::Icon;
use super::item_form::{self, field_label};
use super::management::Change;
use super::pages::items::paint_item_icon;
use super::theme::{self, Palette, spacing, text_size};
use super::widgets::{self, Interaction, Tone};
use crate::catalog::gift::{BonusChoice, GiftForm, accepts_bonuses, maximum_count, socket_count};
use crate::catalog::labels::item_type_label;
use crate::catalog::loader::Catalog;
use crate::catalog::players::{PlayerFilter, filter_players};
use crate::catalog::query::{ItemQuery, SearchText, filter_items};

const ROW_HEIGHT: f32 = 46.0;
const LIST_WIDTH: f32 = 380.0;

pub struct GiftDialog {
    form: GiftForm,
    search_text: String,
    /// Positions of the matching items and the text they were searched with.
    results: Vec<usize>,
    searched: Option<String>,
    /// The applies with their labels, in the labels' order.
    applies: Vec<(&'static str, String)>,
}

/// What the dialog wants after a frame.
pub enum GiftOutcome {
    KeepOpen,
    Close,
    Give(Change),
}

impl GiftDialog {
    pub fn new(character_id: Option<u32>, vnum: Option<u32>) -> Self {
        Self { form: GiftForm::new(character_id, vnum), search_text: String::new(), results: Vec::new(), searched: None, applies: item_form::labelled_applies() }
    }

    pub fn show(&mut self, ctx: &egui::Context, catalog: &Catalog, characters: &[CharacterSummary], channel_open: bool, assets: &mut AssetService) -> GiftOutcome {
        let mut outcome = GiftOutcome::KeepOpen;
        let screen = ctx.content_rect();
        let size = egui::vec2((screen.width() - 120.0).min(900.0), (screen.height() - 130.0).min(620.0));
        let still_open = widgets::modal(ctx, "gift_dialog", "Eşya ver", size, |ui| {
            let area = ui.available_rect_before_wrap();
            let list_width = LIST_WIDTH.min(area.width() * 0.45);
            let list = Rect::from_min_max(area.min, egui::pos2(area.left() + list_width, area.bottom()));
            let form = Rect::from_min_max(egui::pos2(list.right() + spacing::HUGE, area.top()), area.max);
            ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| self.show_items(ui, catalog, assets));
            ui.scope_builder(egui::UiBuilder::new().max_rect(form), |ui| {
                if let Some(change) = self.show_form(ui, catalog, characters, channel_open, assets) {
                    outcome = GiftOutcome::Give(change);
                }
            });
        });
        if still_open || matches!(outcome, GiftOutcome::Give(_)) { outcome } else { GiftOutcome::Close }
    }

    fn show_items(&mut self, ui: &mut egui::Ui, catalog: &Catalog, assets: &mut AssetService) {
        let palette = Palette::of(ui);
        let width = ui.available_width();
        widgets::search_field(ui, &mut self.search_text, "Eşya adı ya da numarası…", width);
        if self.searched.as_ref() != Some(&self.search_text) {
            self.results = filter_items(&catalog.items, &ItemQuery { search: SearchText::new(&self.search_text), ..ItemQuery::default() }, None);
            self.searched = Some(self.search_text.clone());
        }
        ui.add_space(spacing::TINY);
        if self.results.is_empty() {
            ui.label(RichText::new("Eşleşen eşya yok.").color(palette.text_muted));
            return;
        }
        ui.spacing_mut().item_spacing.y = 2.0;
        egui::ScrollArea::vertical().id_salt("gift_items").auto_shrink(false).show_rows(ui, ROW_HEIGHT, self.results.len(), |ui, rows| {
            for position in rows {
                let item = &catalog.items[self.results[position]];
                let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width() - spacing::MEDIUM, ROW_HEIGHT), Sense::click());
                let interaction = Interaction::of(ui, &response);
                if self.form.vnum == Some(item.vnum) {
                    ui.painter().rect(rect, 0.0, palette.selected, Stroke::new(1.0, palette.ember), egui::StrokeKind::Inside);
                } else if interaction.hover > 0.0 {
                    ui.painter().rect_filled(rect, 0.0, palette.surface_raised.gamma_multiply(interaction.hover));
                }
                let well = Rect::from_center_size(egui::pos2(rect.left() + 25.0, rect.center().y), Vec2::splat(38.0));
                widgets::paint_well(ui, well);
                paint_item_icon(ui, well.shrink(3.0), item, assets, 1.0);
                let text_width = rect.right() - well.right() - 80.0;
                let name = widgets::clipped_text(ui, &item.name, theme::medium(text_size::SMALL + 1.0), palette.text, text_width, 1);
                ui.painter().galley(egui::pos2(well.right() + 10.0, rect.top() + 5.0), name, palette.text);
                ui.painter().text(egui::pos2(well.right() + 10.0, rect.bottom() - 5.0), Align2::LEFT_BOTTOM, item_type_label(&item.item_type), theme::regular(text_size::TINY), palette.text_muted);
                ui.painter().text(egui::pos2(rect.right() - 8.0, rect.center().y), Align2::RIGHT_CENTER, format!("#{}", item.vnum), theme::regular(text_size::TINY), palette.text_faint);
                interaction.paint_focus_ring(ui, rect.shrink(2.0));
                if interaction.finish(response).clicked() {
                    self.form.choose_item(item.vnum);
                }
            }
        });
    }

    fn show_form(&mut self, ui: &mut egui::Ui, catalog: &Catalog, characters: &[CharacterSummary], channel_open: bool, assets: &mut AssetService) -> Option<Change> {
        let palette = Palette::of(ui);
        let mut change = None;
        let item = self.form.vnum.and_then(|vnum| catalog.item(vnum));
        let footer_height = 78.0;
        let area = ui.available_rect_before_wrap();
        let body = Rect::from_min_max(area.min, egui::pos2(area.right(), area.bottom() - footer_height));
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            egui::ScrollArea::vertical().id_salt("gift_form").auto_shrink(false).show(ui, |ui| {
                ui.set_width(ui.available_width() - spacing::MEDIUM);
                field_label(ui, "Kime");
                let receiver = characters.iter().find(|character| Some(character.id) == self.form.character_id);
                let shown = receiver.map_or("Karakter seç", |character| character.name.as_str());
                let chosen = widgets::search_dropdown(ui, "gift_character", shown, 300.0, "Karakter, hesap, lonca…", self.form.character_id, |text| {
                    filter_players(characters, text, PlayerFilter::All).into_iter().map(|position| &characters[position]).map(|character| (character.id, format!("{}  ·  Seviye {}", character.name, character.level))).collect()
                });
                if chosen.is_some() {
                    self.form.character_id = chosen;
                }
                ui.add_space(spacing::SMALL);
                widgets::divider(ui);

                let Some(item) = item else {
                    ui.add_space(spacing::HUGE);
                    ui.vertical_centered(|ui| ui.label(RichText::new("Soldan bir eşya seç.").color(palette.text_muted)));
                    return;
                };
                ui.horizontal(|ui| {
                    let (well, _) = ui.allocate_exact_size(egui::vec2(64.0, 76.0), Sense::hover());
                    widgets::paint_well(ui, well);
                    paint_item_icon(ui, well.shrink(5.0), item, assets, 2.0);
                    ui.vertical(|ui| {
                        ui.add_space(spacing::SMALL);
                        ui.label(RichText::new(&item.name).font(theme::semibold(text_size::SECTION_TITLE)).color(palette.text_bright));
                        ui.label(RichText::new(format!("{} · No. {}", item_type_label(&item.item_type), self.form.vnum.unwrap_or(item.vnum))).font(theme::regular(text_size::SMALL)).color(palette.text_muted));
                    });
                });
                ui.add_space(spacing::SMALL);

                let most = maximum_count(item);
                if most > 1 {
                    item_form::count_field(ui, &mut self.form.count, most);
                    ui.add_space(spacing::SMALL);
                }
                if accepts_bonuses(item) {
                    field_label(ui, "Efsunlar");
                    let mut choice = usize::from(self.form.choose_bonuses);
                    if widgets::segmented(ui, &["Standart", "Ben seçeyim"], &mut choice) {
                        self.form.choose_bonuses = choice == 1;
                        if self.form.choose_bonuses && self.form.bonuses.is_empty() {
                            self.form.bonuses.push(BonusChoice::default());
                        }
                    }
                    if self.form.choose_bonuses {
                        item_form::bonus_fields(ui, &mut self.form.bonuses, &self.applies);
                    } else {
                        ui.label(RichText::new("Eşya, sunucunun yeni ürettiği bir eşya gibi oluşturulur.").font(theme::regular(text_size::SMALL)).color(palette.text_faint));
                    }
                    ui.add_space(spacing::SMALL);
                }
                let sockets = socket_count(item);
                if sockets > 0 {
                    field_label(ui, "Taşlar");
                    item_form::stone_fields(ui, &mut self.form.stones[..sockets], catalog);
                }
            });
        });

        let footer = Rect::from_min_max(egui::pos2(area.left(), body.bottom()), area.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(footer), |ui| {
            widgets::divider(ui);
            let order = self.form.order(item);
            ui.horizontal(|ui| {
                ui.add_enabled_ui(order.is_ok(), |ui| {
                    if widgets::primary_button(ui, Some(Icon::Gift), "Ver").clicked()
                        && let (Ok((character_id, gift)), Some(item)) = (&order, item)
                    {
                        change = Some(Change::GiveItem { character_id: *character_id, gift: gift.clone(), item_name: item.name.clone() });
                    }
                });
                match &order {
                    Err(missing) => ui.label(RichText::new(missing).font(theme::regular(text_size::SMALL)).color(palette.text_muted)),
                    Ok(_) if !channel_open => ui.label(RichText::new("Yönetim kanalı kapalı: oyundaki bir karakter eşyayı, çıkıp 11 dakika sonra girince görür.").font(theme::regular(text_size::SMALL)).color(palette.text_faint)),
                    Ok(_) => return,
                };
            });
        });
        change
    }
}

/// The tone of a presence, shared by the pages that show one.
pub fn presence_tone(presence: hyunasf_tools::management::presence::Presence) -> Tone {
    use hyunasf_tools::management::presence::Presence;
    match presence {
        Presence::Online { .. } => Tone::Success,
        Presence::Lingering { .. } => Tone::Warning,
        Presence::Offline | Presence::Unknown => Tone::Neutral,
    }
}
