//! "Canavarlar": the gallery of every mob / NPC with search, type and rank filters, and the detail view of one mob.

use std::sync::Arc;

use eframe::egui::{self, Align2, Color32, Rect, RichText, Sense, Vec2};
use hyunasf_tools::localization::NameKind;

use super::PageEvent;
use super::items::technical_details;
use crate::catalog::labels::{battle_type_label, grouped_number, mob_flag_label, mob_rank_label, mob_type_label};
use crate::catalog::loader::Catalog;
use crate::catalog::filters::{FilterOption, MobFacets, MobFilters};
use crate::catalog::query::{MobQuery, SearchText, SortOrder, filter_mobs};
use crate::catalog::records::MobRecord;
use crate::gallery_layout::GridLayout;
use crate::ui::asset_service::AssetService;
use crate::ui::filter_panel::{self, MobPanelState};
use crate::ui::icons::{self, Icon};
use crate::catalog::relations::is_boss_rank;
use crate::ui::relations::{self, Relations};
use crate::ui::translations;
use crate::ui::theme::{self, Palette, spacing, text_size};
use crate::ui::widgets::{self, Tone};

const CARD_MINIMUM_WIDTH: f32 = 264.0;
const CARD_HEIGHT: f32 = 112.0;
/// The tabs of the detail view.
const DETAIL_TABS: [&str; 2] = ["Genel", "Çeviriler"];

#[derive(Default)]
pub struct MobsPage {
    search_text: String,
    /// Search, filters and sort order; the filters are remembered between runs by the application.
    pub query: MobQuery,
    results: Vec<usize>,
    results_key: Option<(MobQuery, bool)>,
    facets: MobFacets,
    /// The spawn maps offered by the panel, and whether they were built from loaded relation sets.
    map_options: Vec<FilterOption<String>>,
    panel_state: MobPanelState,
    /// The filter panel is shown.
    pub filter_panel_open: bool,
    /// The mob whose detail view is open.
    pub selected: Option<u32>,
    /// The open tab of the detail view (see [`DETAIL_TABS`]).
    pub detail_tab: usize,
    catalog_identity: usize,
}

/// The tone that tells ranks apart at a glance.
fn rank_tone(rank: &str) -> Tone {
    match rank {
        "BOSS" => Tone::Warning,
        "KING" => Tone::Danger,
        "KNIGHT" | "S_KNIGHT" => Tone::Accent,
        _ => Tone::Neutral,
    }
}

fn type_tone(mob_type: &str) -> Tone {
    match mob_type {
        "MONSTER" => Tone::Danger,
        "NPC" => Tone::Success,
        "STONE" => Tone::Warning,
        _ => Tone::Neutral,
    }
}

impl MobsPage {
    fn refresh(&mut self, catalog: &Arc<Catalog>, relations: &Relations<'_>) {
        let identity = Arc::as_ptr(catalog) as usize;
        if self.catalog_identity != identity {
            self.catalog_identity = identity;
            self.facets = MobFacets::build(&catalog.mobs);
            self.results_key = None;
        }
        if self.map_options.is_empty()
            && let Some(sets) = relations.sets
        {
            self.map_options = filter_panel::map_options(&sets.mobs_by_map);
        }
        self.query.search = SearchText::new(&self.search_text);
        let key = (self.query.clone(), relations.sets.is_some());
        if self.results_key.as_ref() != Some(&key) {
            self.results = filter_mobs(&catalog.mobs, &self.query, relations.sets);
            self.results_key = Some(key);
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, catalog: Option<&Arc<Catalog>>, relations: &Relations<'_>, assets: &mut AssetService) -> Option<PageEvent> {
        let Some(catalog) = catalog else {
            widgets::page_header(ui, "Canavarlar", "Canavarlar yükleniyor…");
            widgets::skeleton_grid(ui, CARD_HEIGHT);
            return None;
        };
        if let Some(vnum) = self.selected {
            match catalog.mob(vnum) {
                Some(mob) => return self.show_detail(ui, catalog, relations, mob, assets),
                None => self.selected = None,
            }
        }
        self.refresh(catalog, relations);
        self.show_gallery(ui, catalog)
    }

    fn show_gallery(&mut self, ui: &mut egui::Ui, catalog: &Arc<Catalog>) -> Option<PageEvent> {
        widgets::page_header(ui, "Canavarlar", &format!("Oyundaki {} canavar, NPC ve nesne. Ayrıntılar için birine tıkla.", grouped_number(catalog.mobs.len() as i64)));

        let mut content_rect = None;
        if self.filter_panel_open {
            let (filters, facets, maps, panel_state) = (&mut self.query.filters, &self.facets, &self.map_options, &mut self.panel_state);
            let outcome = filter_panel::show_panel(ui, "mob_filter_panel", |ui| filter_panel::mob_sections(ui, filters, facets, maps, panel_state));
            self.filter_panel_open = outcome.still_open;
            content_rect = outcome.content_rect;
        }
        filter_panel::in_content_area(ui, content_rect, |ui| self.gallery_body(ui, catalog))
    }

    /// Search row, result line and the card grid, drawn in the area the filter panel leaves free.
    fn gallery_body(&mut self, ui: &mut egui::Ui, catalog: &Arc<Catalog>) -> Option<PageEvent> {
        let palette = Palette::of(ui);
        let mut event = None;
        ui.horizontal(|ui| {
            let search_width = (ui.available_width() - 400.0).clamp(220.0, 560.0);
            widgets::search_field(ui, &mut self.search_text, "Canavar adı ya da numarası ara (her dilde)…", search_width);
            let active = self.query.filters.active_count();
            let label = if active > 0 { format!("Filtreler ({active})") } else { "Filtreler".to_string() };
            if widgets::ghost_button(ui, Some(Icon::Filter), &label).on_hover_text(if self.filter_panel_open { "Filtre panelini gizle" } else { "Filtre panelini göster" }).clicked() {
                self.filter_panel_open = !self.filter_panel_open;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let sort = &mut self.query.sort;
                widgets::dropdown(ui, "mob_sort", sort.label(), 170.0, |ui| {
                    for order in SortOrder::ALL {
                        if widgets::dropdown_choice(ui, order.label(), *sort == order) {
                            *sort = order;
                        }
                    }
                });
                ui.label(RichText::new("Sırala").color(palette.text_muted));
            });
        });
        ui.add_space(spacing::SMALL);
        let can_clear = self.query.filters.active_count() > 0 || !self.search_text.is_empty();
        if filter_panel::result_line(ui, &format!("{} kayıt", grouped_number(self.results.len() as i64)), &self.query.filters.summary(), can_clear) {
            self.query.filters = MobFilters::default();
            self.search_text.clear();
        }
        ui.add_space(spacing::SMALL);

        if self.results.is_empty() {
            widgets::empty_state(ui, "Eşleşen canavar yok", "Aramayı değiştirmeyi ya da \"Filtreleri temizle\" ile baştan başlamayı dene.");
            return None;
        }
        let results = &self.results;
        egui::ScrollArea::vertical().id_salt("mob_gallery").auto_shrink(false).show_viewport(ui, |ui, viewport| {
            let layout = GridLayout::fit(ui.available_width() - spacing::MEDIUM, CARD_MINIMUM_WIDTH, CARD_HEIGHT, spacing::LARGE);
            ui.set_height(layout.total_height(results.len()) + spacing::HUGE);
            let origin = ui.max_rect().min;
            for row in layout.visible_rows(viewport.top(), viewport.bottom(), results.len()) {
                for column in 0..layout.columns {
                    let position = row * layout.columns + column;
                    let Some(mob) = results.get(position).map(|record| &catalog.mobs[*record]) else { break };
                    let (x, y) = layout.card_origin(position);
                    let rect = Rect::from_min_size(origin + egui::vec2(x, y), egui::vec2(layout.card_width, layout.card_height));
                    if mob_card(ui, rect, mob) {
                        event = Some(PageEvent::OpenMob(mob.vnum));
                    }
                }
            }
        });
        event
    }

    fn show_detail(&mut self, ui: &mut egui::Ui, catalog: &Arc<Catalog>, relations: &Relations<'_>, mob: &MobRecord, assets: &mut AssetService) -> Option<PageEvent> {
        let palette = Palette::of(ui);
        let mut event = None;
        if widgets::ghost_button(ui, Some(Icon::Back), "Canavarlar").clicked() {
            self.selected = None;
        }
        ui.add_space(spacing::LARGE);
        egui::ScrollArea::vertical().id_salt(("mob_detail", mob.vnum)).auto_shrink(false).show(ui, |ui| {
            ui.set_width(ui.available_width() - spacing::MEDIUM);
            widgets::card(ui, |ui| {
                ui.horizontal(|ui| {
                    let (emblem_rect, _) = ui.allocate_exact_size(Vec2::splat(132.0), Sense::hover());
                    paint_emblem(ui, emblem_rect, mob);
                    ui.add_space(spacing::LARGE);
                    ui.vertical(|ui| {
                        ui.add_space(spacing::TINY);
                        ui.label(RichText::new(&mob.name).font(theme::semibold(26.0)).color(palette.text));
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("No. {}", mob.vnum)).color(palette.text_faint));
                            if widgets::icon_button(ui, Icon::Copy, "Numarayı kopyala").clicked() {
                                ui.ctx().copy_text(mob.vnum.to_string());
                            }
                        });
                        ui.add_space(spacing::SMALL);
                        ui.horizontal_wrapped(|ui| {
                            widgets::badge(ui, &mob_type_label(&mob.mob_type), type_tone(&mob.mob_type));
                            if is_boss_rank(&mob.rank) && mob.mob_type == "MONSTER" {
                                widgets::badge(ui, "Boss", rank_tone(&mob.rank)).on_hover_text(format!("Güç sınıfı: {}. Boss'larda düşürme şansı seviye farkından daha sert etkilenir.", mob_rank_label(&mob.rank)));
                            } else {
                                widgets::badge(ui, &mob_rank_label(&mob.rank), rank_tone(&mob.rank));
                            }
                            widgets::badge(ui, &format!("Seviye {}", mob.level), Tone::Neutral);
                            if !mob.battle_type.is_empty() {
                                widgets::badge(ui, &battle_type_label(&mob.battle_type), Tone::Neutral);
                            }
                            if !mob.has_display_name {
                                widgets::badge(ui, "Çevirisi yok", Tone::Warning);
                            }
                        });
                        ui.add_space(spacing::LARGE);
                        match assets.mob_model(mob.vnum) {
                            None => {
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.label(RichText::new("3D model aranıyor…").color(palette.text_muted));
                                });
                            }
                            Some(Some(model_path)) => {
                                if widgets::primary_button(ui, Some(Icon::Cube), "3D modeli göster").clicked() {
                                    event = Some(PageEvent::ShowModel { title: mob.name.clone(), model_path: model_path.to_string() });
                                }
                            }
                            Some(None) => {
                                ui.label(RichText::new("Bu kaydın 3D modeli yok.").font(theme::regular(text_size::SMALL)).color(palette.text_faint));
                            }
                        }
                    });
                });
            });
            ui.add_space(spacing::SMALL);
            widgets::tab_bar(ui, &DETAIL_TABS, &mut self.detail_tab);
            ui.add_space(spacing::MEDIUM);
            if self.detail_tab == 1 {
                translations::show(ui, catalog, NameKind::Mob, mob.vnum, &mob.server_name);
                ui.add_space(spacing::GIANT);
                return;
            }

            widgets::card(ui, |ui| {
                widgets::section_title(ui, "Savaş değerleri");
                ui.add_space(spacing::MEDIUM);
                widgets::fact_grid(ui, &mob_facts(mob));
            });

            let traits: Vec<(String, Tone)> = mob
                .race_flags
                .iter()
                .map(|flag| (mob_flag_label(flag), Tone::Accent))
                .chain(mob.ai_flags.iter().map(|flag| (mob_flag_label(flag), Tone::Neutral)))
                .chain(mob.immune_flags.iter().map(|flag| (mob_flag_label(flag), Tone::Warning)))
                .collect();
            if !traits.is_empty() {
                ui.add_space(spacing::LARGE);
                widgets::card(ui, |ui| {
                    widgets::section_title(ui, "Özellikler ve davranış");
                    ui.add_space(spacing::MEDIUM);
                    ui.horizontal_wrapped(|ui| {
                        for (label, tone) in &traits {
                            widgets::badge(ui, label, *tone);
                        }
                    });
                });
            }
            if let Some(opened) = relations::mob_sections(ui, catalog, relations, mob, assets) {
                event = Some(opened);
            }
            ui.add_space(spacing::LARGE);
            technical_details(ui, ("mob_technical", mob.vnum), &mob.raw_cells);
            ui.add_space(spacing::GIANT);
        });
        event
    }
}

/// The readable facts of a mob.
fn mob_facts(mob: &MobRecord) -> Vec<(String, String)> {
    let range = |low: i64, high: i64| if low == high { grouped_number(low) } else { format!("{} – {}", grouped_number(low), grouped_number(high)) };
    let mut facts = vec![
        ("Can (HP)".to_string(), grouped_number(mob.max_hp)),
        ("Hasar".to_string(), range(mob.damage_min, mob.damage_max)),
        ("Savunma".to_string(), grouped_number(mob.defence)),
        ("Kazandırdığı tecrübe".to_string(), grouped_number(mob.experience)),
        ("Düşürdüğü Yang".to_string(), range(mob.gold_min, mob.gold_max)),
        ("Saldırı hızı".to_string(), format!("%{}", mob.attack_speed)),
        ("Hareket hızı".to_string(), format!("%{}", mob.move_speed)),
        ("Güç / Çeviklik".to_string(), format!("{} / {}", mob.strength, mob.dexterity)),
        ("Canlılık / Zeka".to_string(), format!("{} / {}", mob.vitality, mob.intelligence)),
    ];
    if mob.mob_type != "MONSTER" && mob.mob_type != "STONE" {
        // Shops, gates and buildings do not fight: only what is set says something.
        facts.retain(|(_, value)| value != "0" && value != "%0" && value != "0 / 0");
    }
    facts
}

/// A round emblem in the colour of the mob's type with its initial.
pub fn paint_emblem(ui: &egui::Ui, rect: Rect, mob: &MobRecord) {
    let palette = Palette::of(ui);
    let color = type_tone(&mob.mob_type).color(&palette);
    let radius = rect.width().min(rect.height()) / 2.0;
    ui.painter().circle_filled(rect.center(), radius, palette.tint(color));
    if radius > 40.0 {
        icons::paint(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(radius)), Icon::Mobs, color);
    } else {
        let initial: String = mob.name.chars().find(|character| character.is_alphanumeric()).map(|character| character.to_uppercase().collect()).unwrap_or_else(|| "?".to_string());
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, initial, theme::semibold(radius * 0.9), color);
    }
}

fn mob_card(ui: &mut egui::Ui, rect: Rect, mob: &MobRecord) -> bool {
    let palette = Palette::of(ui);
    let response = ui.interact(rect, ui.scope_id().with(("mob_card", mob.vnum)), Sense::click());
    widgets::paint_card_background(ui, rect, &response);
    let emblem = Rect::from_center_size(egui::pos2(rect.left() + 46.0, rect.center().y), Vec2::splat(56.0));
    paint_emblem(ui, emblem, mob);

    let text_left = emblem.right() + 16.0;
    let text_width = rect.right() - 16.0 - text_left;
    let name = widgets::clipped_text(ui, &mob.name, theme::medium(text_size::BODY), palette.text, text_width, 1);
    ui.painter().galley(egui::pos2(text_left, rect.top() + 18.0), name, palette.text);
    let summary = if mob.mob_type == "MONSTER" || mob.mob_type == "STONE" { format!("{} · {} HP", mob_type_label(&mob.mob_type), grouped_number(mob.max_hp)) } else { mob_type_label(&mob.mob_type) };
    let summary = widgets::clipped_text(ui, &summary, theme::regular(text_size::SMALL), palette.text_muted, text_width, 1);
    ui.painter().galley(egui::pos2(text_left, rect.top() + 42.0), summary, Color32::PLACEHOLDER);

    let footer = rect.bottom() - 24.0;
    let mut badge_left = text_left;
    badge_left += widgets::paint_badge(ui, egui::pos2(badge_left, footer), &format!("Sv. {}", mob.level), Tone::Neutral) + 6.0;
    if mob.rank != "PAWN" {
        widgets::paint_badge(ui, egui::pos2(badge_left, footer), &mob_rank_label(&mob.rank), rank_tone(&mob.rank));
    }
    ui.painter().text(egui::pos2(rect.right() - 16.0, footer), Align2::RIGHT_CENTER, format!("#{}", mob.vnum), theme::regular(text_size::TINY), palette.text_faint);
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peaceful_records_hide_empty_battle_values() {
        let monster = MobRecord { mob_type: "MONSTER".to_string(), max_hp: 126, ..MobRecord::default() };
        assert_eq!(mob_facts(&monster).len(), 9);
        let shop = MobRecord { mob_type: "NPC".to_string(), max_hp: 0, attack_speed: 100, ..MobRecord::default() };
        let facts = mob_facts(&shop);
        assert!(facts.iter().all(|(label, _)| label != "Can (HP)"));
        assert!(facts.contains(&("Saldırı hızı".to_string(), "%100".to_string())));
    }
}
