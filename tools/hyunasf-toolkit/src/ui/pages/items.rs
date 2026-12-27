//! "Eşyalar": the icon gallery of every item with search, type filters and sorting, and the detail view of one item.

use std::sync::Arc;

use eframe::egui::{self, Align2, Color32, Rect, RichText, Sense, Vec2};
use hyunasf_tools::localization::NameKind;

use super::PageEvent;
use crate::catalog::labels::{apply_label, grouped_number, item_flag_label, item_sub_type_label, item_type_label, tidy_identifier, trade_restrictions, usable_classes};
use crate::catalog::loader::Catalog;
use crate::catalog::filters::{ItemFacets, ItemFilters, npc_sell_price};
use crate::catalog::query::{ItemQuery, SearchText, SortOrder, filter_items};
use crate::catalog::records::ItemRecord;
use crate::catalog::relations::yang_text;
use crate::gallery_layout::GridLayout;
use crate::ui::asset_service::{AssetService, IconState};
use crate::ui::filter_panel::{self, ItemPanelState};
use crate::ui::icons::Icon;
use crate::ui::relations::{self, Relations};
use crate::ui::translations;
use crate::ui::theme::{self, Palette, spacing, text_size};
use crate::ui::widgets::{self, Tone};

const CARD_MINIMUM_WIDTH: f32 = 264.0;
const CARD_HEIGHT: f32 = 124.0;
/// The tabs of the detail view.
const DETAIL_TABS: [&str; 2] = ["Genel", "Çeviriler"];

#[derive(Default)]
pub struct ItemsPage {
    search_text: String,
    /// Search, filters and sort order; the filters are remembered between runs by the application.
    pub query: ItemQuery,
    /// Positions matching `query`, and what they were computed for (query, relation sets loaded).
    results: Vec<usize>,
    results_key: Option<(ItemQuery, bool)>,
    facets: ItemFacets,
    panel_state: ItemPanelState,
    /// The filter panel is shown.
    pub filter_panel_open: bool,
    /// The item whose detail view is open.
    pub selected: Option<u32>,
    /// The open tab of the detail view (see [`DETAIL_TABS`]).
    pub detail_tab: usize,
    /// The catalog the cached lists belong to.
    catalog_identity: usize,
}

impl ItemsPage {
    /// Recomputes the cached lists when the catalog, the query or the relation sets changed.
    fn refresh(&mut self, catalog: &Arc<Catalog>, relations: &Relations<'_>) {
        let identity = Arc::as_ptr(catalog) as usize;
        if self.catalog_identity != identity {
            self.catalog_identity = identity;
            self.facets = ItemFacets::build(&catalog.items);
            self.results_key = None;
        }
        self.query.search = SearchText::new(&self.search_text);
        let key = (self.query.clone(), relations.sets.is_some());
        if self.results_key.as_ref() != Some(&key) {
            self.results = filter_items(&catalog.items, &self.query, relations.sets);
            self.results_key = Some(key);
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, catalog: Option<&Arc<Catalog>>, relations: &Relations<'_>, assets: &mut AssetService) -> Option<PageEvent> {
        let Some(catalog) = catalog else {
            widgets::page_header(ui, "Eşyalar", "Eşyalar yükleniyor…");
            widgets::skeleton_grid(ui, CARD_HEIGHT);
            return None;
        };
        if let Some(vnum) = self.selected {
            match catalog.item(vnum) {
                Some(item) => return self.show_detail(ui, catalog, relations, item, assets),
                None => self.selected = None,
            }
        }
        self.refresh(catalog, relations);
        self.show_gallery(ui, catalog, relations, assets)
    }

    fn show_gallery(&mut self, ui: &mut egui::Ui, catalog: &Arc<Catalog>, relations: &Relations<'_>, assets: &mut AssetService) -> Option<PageEvent> {
        widgets::page_header(ui, "Eşyalar", &format!("Oyundaki {} eşyanın tamamı. Ayrıntılar için bir eşyaya tıkla.", grouped_number(catalog.items.len() as i64)));

        let mut content_rect = None;
        if self.filter_panel_open {
            let (filters, facets, panel_state) = (&mut self.query.filters, &self.facets, &mut self.panel_state);
            let outcome = filter_panel::show_panel(ui, "item_filter_panel", |ui| filter_panel::item_sections(ui, filters, facets, panel_state, relations.sets.is_some()));
            self.filter_panel_open = outcome.still_open;
            content_rect = outcome.content_rect;
        }
        filter_panel::in_content_area(ui, content_rect, |ui| self.gallery_body(ui, catalog, assets))
    }

    /// Search row, result line and the card grid, drawn in the area the filter panel leaves free.
    fn gallery_body(&mut self, ui: &mut egui::Ui, catalog: &Arc<Catalog>, assets: &mut AssetService) -> Option<PageEvent> {
        let palette = Palette::of(ui);
        let mut event = None;
        ui.horizontal(|ui| {
            let search_width = (ui.available_width() - 400.0).clamp(220.0, 560.0);
            widgets::search_field(ui, &mut self.search_text, "Eşya adı ya da numarası ara (her dilde)…", search_width);
            let active = self.query.filters.active_count();
            let label = if active > 0 { format!("Filtreler ({active})") } else { "Filtreler".to_string() };
            if widgets::ghost_button(ui, Some(Icon::Filter), &label).on_hover_text(if self.filter_panel_open { "Filtre panelini gizle" } else { "Filtre panelini göster" }).clicked() {
                self.filter_panel_open = !self.filter_panel_open;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let sort = &mut self.query.sort;
                widgets::dropdown(ui, "item_sort", sort.label(), 170.0, |ui| {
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
        if filter_panel::result_line(ui, &format!("{} eşya", grouped_number(self.results.len() as i64)), &self.query.filters.summary(), can_clear) {
            self.query.filters = ItemFilters::default();
            self.search_text.clear();
        }
        ui.add_space(spacing::SMALL);

        if self.results.is_empty() {
            widgets::empty_state(ui, "Eşleşen eşya yok", "Aramayı değiştirmeyi ya da \"Filtreleri temizle\" ile baştan başlamayı dene.");
            return None;
        }

        let results = &self.results;
        egui::ScrollArea::vertical().id_salt("item_gallery").auto_shrink(false).show_viewport(ui, |ui, viewport| {
            let layout = GridLayout::fit(ui.available_width() - spacing::MEDIUM, CARD_MINIMUM_WIDTH, CARD_HEIGHT, spacing::LARGE);
            ui.set_height(layout.total_height(results.len()) + spacing::HUGE);
            let origin = ui.max_rect().min;
            for row in layout.visible_rows(viewport.top(), viewport.bottom(), results.len()) {
                for column in 0..layout.columns {
                    let position = row * layout.columns + column;
                    let Some(item) = results.get(position).map(|record| &catalog.items[*record]) else { break };
                    let (x, y) = layout.card_origin(position);
                    let rect = Rect::from_min_size(origin + egui::vec2(x, y), egui::vec2(layout.card_width, layout.card_height));
                    if item_card(ui, rect, item, assets) {
                        event = Some(PageEvent::OpenItem(item.vnum));
                    }
                }
            }
        });
        event
    }

    fn show_detail(&mut self, ui: &mut egui::Ui, catalog: &Arc<Catalog>, relations: &Relations<'_>, item: &ItemRecord, assets: &mut AssetService) -> Option<PageEvent> {
        let palette = Palette::of(ui);
        let mut event = None;
        if widgets::ghost_button(ui, Some(Icon::Back), "Eşyalar").clicked() {
            self.selected = None;
        }
        ui.add_space(spacing::LARGE);
        egui::ScrollArea::vertical().id_salt(("item_detail", item.vnum)).auto_shrink(false).show(ui, |ui| {
            ui.set_width(ui.available_width() - spacing::MEDIUM);
            // Hero: big icon, name, badges, main action.
            widgets::card(ui, |ui| {
                ui.horizontal(|ui| {
                    let (icon_rect, _) = ui.allocate_exact_size(egui::vec2(132.0, 148.0), Sense::hover());
                    widgets::paint_well(ui, icon_rect);
                    paint_item_icon(ui, icon_rect.shrink(10.0), item, assets, 4.0);
                    ui.add_space(spacing::LARGE);
                    ui.vertical(|ui| {
                        ui.add_space(spacing::TINY);
                        ui.label(RichText::new(&item.name).font(theme::semibold(26.0)).color(palette.text));
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(vnum_text(item)).color(palette.text_faint));
                            if widgets::icon_button(ui, Icon::Copy, "Numarayı kopyala").clicked() {
                                ui.ctx().copy_text(item.vnum.to_string());
                            }
                        });
                        if let Some(text) = catalog.names.as_ref().and_then(|names| names.item_description(catalog.language, item.vnum)) {
                            ui.add_space(spacing::TINY);
                            for paragraph in [&text.description, &text.summary] {
                                if !paragraph.is_empty() {
                                    ui.label(RichText::new(paragraph).color(palette.text_muted));
                                }
                            }
                        }
                        ui.add_space(spacing::SMALL);
                        ui.horizontal_wrapped(|ui| {
                            widgets::badge(ui, &item_type_label(&item.item_type), Tone::Accent);
                            if let Some(sub_type) = item_sub_type_label(&item.sub_type) {
                                widgets::badge(ui, &sub_type, Tone::Neutral);
                            }
                            if let Some(level) = item.level_limit {
                                widgets::badge(ui, &format!("Seviye {level}"), Tone::Neutral);
                            }
                            if !item.has_display_name {
                                widgets::badge(ui, "Çevirisi yok", Tone::Warning).on_hover_text("Bu eşyanın isim dosyasında kaydı yok; oyunda iç adı görünür.");
                            }
                        });
                        ui.add_space(spacing::LARGE);
                        if widgets::primary_button(ui, Some(Icon::Gift), "Bir oyuncuya ver").clicked() {
                            event = Some(PageEvent::GiveItem(item.vnum));
                        }
                        match assets.item_model(item.vnum) {
                            Some(model_path) => {
                                if widgets::ghost_button(ui, Some(Icon::Cube), "3D modeli göster").clicked() {
                                    event = Some(PageEvent::ShowModel { title: item.name.clone(), model_path: model_path.to_string() });
                                }
                            }
                            None => {
                                ui.label(RichText::new("Bu eşyanın 3D modeli yok.").font(theme::regular(text_size::SMALL)).color(palette.text_faint));
                            }
                        }
                    });
                });
            });
            ui.add_space(spacing::SMALL);
            widgets::tab_bar(ui, &DETAIL_TABS, &mut self.detail_tab);
            ui.add_space(spacing::MEDIUM);
            if self.detail_tab == 1 {
                translations::show(ui, catalog, NameKind::Item, item.vnum, &item.server_name);
                ui.add_space(spacing::GIANT);
                return;
            }

            widgets::card(ui, |ui| {
                widgets::section_title(ui, "Özellikler");
                ui.add_space(spacing::MEDIUM);
                widgets::fact_grid(ui, &item_facts(item));
            });

            if !item.bonuses.is_empty() {
                ui.add_space(spacing::LARGE);
                widgets::card(ui, |ui| {
                    widgets::section_title(ui, "Bonuslar");
                    ui.add_space(spacing::MEDIUM);
                    let bonuses: Vec<(String, String)> = item.bonuses.iter().map(|bonus| (apply_label(&bonus.apply), format!("{:+}", bonus.value))).collect();
                    widgets::fact_grid(ui, &bonuses);
                });
            }

            let restrictions = trade_restrictions(&item.anti_flags);
            let flags: Vec<String> = item.flags.iter().map(|flag| item_flag_label(flag)).collect();
            if !restrictions.is_empty() || !flags.is_empty() || usable_classes(&item.anti_flags).is_some() {
                ui.add_space(spacing::LARGE);
                widgets::card(ui, |ui| {
                    widgets::section_title(ui, "Kullanım");
                    ui.add_space(spacing::MEDIUM);
                    if let Some(classes) = usable_classes(&item.anti_flags) {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("Kullanabilenler").color(palette.text_muted));
                            if classes.is_empty() {
                                widgets::badge(ui, "Hiçbir sınıf", Tone::Danger);
                            }
                            for class in classes {
                                widgets::badge(ui, class, Tone::Success);
                            }
                        });
                    }
                    if !restrictions.is_empty() || !flags.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            for restriction in &restrictions {
                                widgets::badge(ui, restriction, Tone::Warning);
                            }
                            for flag in &flags {
                                widgets::badge(ui, flag, Tone::Neutral);
                            }
                        });
                    }
                });
            }

            if let Some(opened) = relations::item_sections(ui, catalog, relations, item, assets) {
                event = Some(opened);
            }

            ui.add_space(spacing::LARGE);
            technical_details(ui, ("item_technical", item.vnum), &item.raw_cells);
            ui.add_space(spacing::GIANT);
        });
        event
    }
}

fn vnum_text(item: &ItemRecord) -> String {
    if item.vnum_end > item.vnum { format!("No. {} – {}", item.vnum, item.vnum_end) } else { format!("No. {}", item.vnum) }
}

/// The readable facts of an item; type specific values first.
fn item_facts(item: &ItemRecord) -> Vec<(String, String)> {
    let mut facts = Vec::new();
    let range = |low: i64, high: i64| if low == high { low.to_string() } else { format!("{low} – {high}") };
    match item.item_type.as_str() {
        "ITEM_WEAPON" => {
            if item.values[3] != 0 || item.values[4] != 0 {
                facts.push(("Saldırı değeri".to_string(), range(item.values[3] + item.values[5], item.values[4] + item.values[5])));
            }
            if item.values[1] != 0 || item.values[2] != 0 {
                facts.push(("Büyülü saldırı değeri".to_string(), range(item.values[1] + item.values[5], item.values[2] + item.values[5])));
            }
        }
        "ITEM_ARMOR" if item.values[1] != 0 => {
            facts.push(("Savunma".to_string(), (item.values[1] + item.values[5] * 2).to_string()));
        }
        _ => {}
    }
    if let Some(level) = item.level_limit {
        facts.push(("Gereken seviye".to_string(), level.to_string()));
    }
    for (limit, value) in &item.other_limits {
        let label = match limit.as_str() {
            "REAL_TIME" | "REAL_TIME_FIRST_USE" => "Süre".to_string(),
            "TIMER_BASED_ON_WEAR" => "Kullanım süresi".to_string(),
            other => tidy_identifier(other, &[]),
        };
        let text = if limit.contains("TIME") { readable_duration(*value) } else { grouped_number(*value) };
        facts.push((label, text));
    }
    facts.push(("Dükkan fiyatı".to_string(), if item.gold > 0 { yang_text(item.gold) } else { "Ücretsiz / satılmaz".to_string() }));
    if npc_sell_price(item) > 0 {
        facts.push(("NPC'ye satış değeri".to_string(), yang_text(npc_sell_price(item))));
    }
    facts.push(("Envanterde kapladığı yer".to_string(), format!("{} kutu", item.size)));
    if item.socket_count > 0 {
        facts.push(("Taş yuvası".to_string(), item.socket_count.to_string()));
    }
    if !item.wear_flags.is_empty() {
        let places: Vec<String> = item.wear_flags.iter().map(|flag| wear_label(flag)).collect();
        facts.push(("Takıldığı yer".to_string(), places.join(", ")));
    }
    facts
}

fn wear_label(flag: &str) -> String {
    match flag {
        "WEAR_BODY" => "Gövde".to_string(),
        "WEAR_HEAD" => "Baş".to_string(),
        "WEAR_FOOTS" => "Ayak".to_string(),
        "WEAR_WRIST" => "Bilek".to_string(),
        "WEAR_WEAPON" => "Silah eli".to_string(),
        "WEAR_NECK" => "Boyun".to_string(),
        "WEAR_EAR" => "Kulak".to_string(),
        "WEAR_SHIELD" => "Kalkan eli".to_string(),
        "WEAR_UNIQUE" => "Özel yuva".to_string(),
        "WEAR_ARROW" => "Ok yuvası".to_string(),
        "WEAR_PENDANT" => "Tılsım yuvası".to_string(),
        "WEAR_GLOVE" => "El".to_string(),
        other => tidy_identifier(other, &["WEAR_"]),
    }
}

/// Seconds as "3 gün", "2 saat", "45 dakika".
pub fn readable_duration(seconds: i64) -> String {
    match seconds {
        seconds if seconds >= 86_400 => format!("{} gün", seconds / 86_400),
        seconds if seconds >= 3_600 => format!("{} saat", seconds / 3_600),
        seconds if seconds >= 60 => format!("{} dakika", seconds / 60),
        seconds => format!("{seconds} saniye"),
    }
}

/// The collapsible table of every raw proto cell.
pub fn technical_details(ui: &mut egui::Ui, id_salt: impl egui::AsIdSalt, cells: &[(String, String)]) {
    let palette = Palette::of(ui);
    widgets::card(ui, |ui| {
        egui::CollapsingHeader::new(RichText::new("Teknik ayrıntılar").font(theme::semibold(text_size::SECTION_TITLE)).color(palette.text)).id_salt(id_salt).show(ui, |ui| {
            ui.add_space(spacing::SMALL);
            ui.label(RichText::new("Veri dosyasındaki ham değerler.").font(theme::regular(text_size::SMALL)).color(palette.text_faint));
            ui.add_space(spacing::SMALL);
            egui::Grid::new("technical_grid").num_columns(2).spacing(egui::vec2(spacing::HUGE, 6.0)).striped(true).show(ui, |ui| {
                for (column, value) in cells {
                    ui.label(RichText::new(column).monospace().color(palette.text_muted));
                    ui.label(RichText::new(value).monospace().color(palette.text));
                    ui.end_row();
                }
            });
        });
    });
}

/// Paints the item's icon centred in `area`, scaled up to `maximum_scale` (icons are 32 pixels wide).
pub fn paint_item_icon(ui: &egui::Ui, area: Rect, item: &ItemRecord, assets: &mut AssetService, maximum_scale: f32) {
    let palette = Palette::of(ui);
    match assets.item_icon(item.vnum) {
        IconState::Ready(texture) => {
            let size = texture.size_vec2();
            let scale = (area.width() / size.x).min(area.height() / size.y).min(maximum_scale);
            let rect = Rect::from_center_size(area.center(), size * scale);
            ui.painter().image(texture.id(), rect, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
        }
        IconState::Loading => widgets::paint_skeleton(ui, Rect::from_center_size(area.center(), Vec2::splat(area.width().min(area.height()).min(40.0))), &palette),
        IconState::Missing => {
            ui.painter().text(area.center(), Align2::CENTER_CENTER, "?", theme::semibold(22.0), palette.text_faint);
        }
    }
}

/// One gallery card; returns true when clicked.
fn item_card(ui: &mut egui::Ui, rect: Rect, item: &ItemRecord, assets: &mut AssetService) -> bool {
    let palette = Palette::of(ui);
    let response = ui.interact(rect, ui.scope_id().with(("item_card", item.vnum)), Sense::click());
    widgets::paint_card_background(ui, rect, &response);

    let icon_well = Rect::from_min_size(rect.min + egui::vec2(14.0, 14.0), egui::vec2(64.0, rect.height() - 28.0));
    widgets::paint_well(ui, icon_well);
    paint_item_icon(ui, icon_well.shrink(4.0), item, assets, 1.75);

    let text_left = icon_well.right() + 14.0;
    let text_width = rect.right() - 16.0 - text_left;
    let name = widgets::clipped_text(ui, &item.name, theme::medium(text_size::BODY), palette.text, text_width, 2);
    let name_height = name.size().y;
    ui.painter().galley(egui::pos2(text_left, rect.top() + 16.0), name, palette.text);
    let kind = match item_sub_type_label(&item.sub_type) {
        Some(sub_type) => format!("{} · {sub_type}", item_type_label(&item.item_type)),
        None => item_type_label(&item.item_type),
    };
    let kind = widgets::clipped_text(ui, &kind, theme::regular(text_size::SMALL), palette.text_muted, text_width, 1);
    ui.painter().galley(egui::pos2(text_left, rect.top() + 20.0 + name_height), kind, palette.text_muted);

    let footer = rect.bottom() - 24.0;
    let mut badge_left = text_left;
    if let Some(level) = item.level_limit.filter(|level| *level > 0) {
        badge_left += widgets::paint_badge(ui, egui::pos2(badge_left, footer), &format!("Sv. {level}"), Tone::Accent) + 6.0;
    }
    let _ = badge_left;
    ui.painter().text(egui::pos2(rect.right() - 16.0, footer), Align2::RIGHT_CENTER, format!("#{}", item.vnum), theme::regular(text_size::TINY), palette.text_faint);
    response
        .on_hover_ui(|ui| {
            ui.set_max_width(320.0);
            ui.label(RichText::new(&item.name).font(theme::semibold(text_size::BODY)).color(palette.text));
            ui.label(RichText::new(kind_text(item)).font(theme::regular(text_size::SMALL)).color(palette.text_muted));
            for (label, value) in item_facts(item).iter().take(5) {
                ui.label(RichText::new(format!("{label}: {value}")).font(theme::regular(text_size::SMALL)).color(palette.text));
            }
            for bonus in &item.bonuses {
                ui.label(RichText::new(format!("{} {:+}", apply_label(&bonus.apply), bonus.value)).font(theme::regular(text_size::SMALL)).color(palette.success));
            }
        })
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// "Silah · Kılıç".
fn kind_text(item: &ItemRecord) -> String {
    match item_sub_type_label(&item.sub_type) {
        Some(sub_type) => format!("{} · {sub_type}", item_type_label(&item.item_type)),
        None => item_type_label(&item.item_type),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_are_readable() {
        assert_eq!(readable_duration(30), "30 saniye");
        assert_eq!(readable_duration(600), "10 dakika");
        assert_eq!(readable_duration(7200), "2 saat");
        assert_eq!(readable_duration(259_200), "3 gün");
    }

    #[test]
    fn weapon_facts_lead_with_the_attack_value() {
        let sword = ItemRecord { item_type: "ITEM_WEAPON".to_string(), values: [0, 0, 0, 15, 19, 42], level_limit: Some(5), gold: 1500, size: 2, wear_flags: vec!["WEAR_WEAPON".to_string()], ..ItemRecord::default() };
        let facts = item_facts(&sword);
        assert_eq!(facts[0], ("Saldırı değeri".to_string(), "57 – 61".to_string()));
        assert!(facts.contains(&("Gereken seviye".to_string(), "5".to_string())));
        assert!(facts.contains(&("Dükkan fiyatı".to_string(), "1.500 Yang".to_string())));
        assert!(facts.contains(&("Takıldığı yer".to_string(), "Silah eli".to_string())));
    }
}
