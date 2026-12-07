//! The relation sections of the detail pages: where an item comes from, what it is used for, what a chest holds,
//! the upgrade chain, the bonuses it can roll; what a mob drops, where it spawns, what it sells. Every row that names
//! an item or a mob opens that record's detail page.
//!
//! The data is `hyunasf_tools::game_data` (file based index + database tables). Chances are shown only where the
//! Rust server defines them (mob drops); numbers of files the server does not read yet are labelled
//! "dosyadaki değer". The database part can be missing: its sections then show a notice with a retry button.

use std::sync::Arc;

use eframe::egui::{self, Align2, CornerRadius, Rect, RichText, Sense, Vec2};
use hyunasf_tools::formats::special_item_group::{SpecialItemGroup, SpecialItemGroupTarget};
use hyunasf_tools::game_data::GameDataIndex;
use hyunasf_tools::game_data::database::{DatabaseTables, PossibleBonus, attribute_set_of};
use hyunasf_tools::game_data::drops::{DropGroupKind, MobDrop};
use hyunasf_tools::game_data::quest_items::QuestItemRole;

use super::loadable::Loadable;
use super::pages::PageEvent;
use super::pages::items::{paint_item_icon, readable_duration};
use super::pages::mobs::paint_emblem;
use super::theme::{self, CONTROL_RADIUS, Palette, spacing, text_size};
use super::widgets::{self, Interaction, Tone};
use crate::catalog::filters::RelationSets;
use crate::catalog::labels::{grouped_number, mob_rank_label};
use crate::catalog::loader::Catalog;
use crate::catalog::records::{ItemRecord, MobRecord};
use crate::catalog::relations::{chance_as_kills, chance_text, database_apply_label, is_boss_rank, map_label, yang_text};

/// What was said in Turkish when the database does not answer.
const DATABASE_UNREACHABLE: &str = "Veritabanına ulaşılamadı; yükseltme, efsun ve dükkan bilgisi gösterilemiyor.";
/// Rows of a list shown before "Tümünü göster".
const VISIBLE_ROWS: usize = 8;
const ROW_HEIGHT: f32 = 50.0;
const DROP_CHANCE_NOTE: &str = "Şanslar, canavarla aynı seviyedeki bir oyuncu için ve öldürme başınadır. Seviye farkı şansı değiştirir (sunucunun düşürme kuralları).";
const FILE_VALUE_NOTE: &str = "Sunucunun yeni sürümü bu dosyayı henüz okumadığı için sayılar yorumlanmadan, dosyada yazdığı gibi gösterilir.";

/// The relation data the pages draw from; either part may still be loading or missing.
pub struct Relations<'a> {
    pub index: &'a Loadable<Arc<GameDataIndex>>,
    pub database: &'a Loadable<Arc<DatabaseTables>>,
    /// The vnum sets of the relation filters, once the index is loaded.
    pub sets: Option<&'a RelationSets>,
}

/// What a row shows at its right edge.
struct Trailing<'a> {
    text: &'a str,
    caption: &'a str,
}

/// A clickable list row: a square at the left painted by `leading`, title and caption, a value at the right.
fn link_row(ui: &mut egui::Ui, title: &str, caption: &str, badges: &[(&str, Tone)], trailing: Trailing<'_>, leading: impl FnOnce(&egui::Ui, Rect)) -> bool {
    let palette = Palette::of(ui);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    let interaction = Interaction::of(ui, &response);
    if interaction.hover > 0.0 {
        ui.painter().rect_filled(interaction.pressed_rect(rect), CornerRadius::same(CONTROL_RADIUS), interaction.blend(palette.surface, palette.surface_raised, palette.surface_pressed));
    }
    interaction.paint_focus_ring(ui, rect.shrink(2.0), CONTROL_RADIUS);
    let well = Rect::from_center_size(egui::pos2(rect.left() + 26.0, rect.center().y), Vec2::splat(38.0));
    leading(ui, well);
    let text_left = well.right() + 12.0;
    let trailing_width = 190.0;
    let width = (rect.right() - text_left - trailing_width).max(80.0);
    let title_galley = widgets::clipped_text(ui, title, theme::medium(text_size::BODY), palette.text, width, 1);
    let title_width = title_galley.size().x;
    let single_line = caption.is_empty();
    let title_top = if single_line { rect.center().y - title_galley.size().y / 2.0 } else { rect.top() + 6.0 };
    ui.painter().galley(egui::pos2(text_left, title_top), title_galley, palette.text);
    let mut badge_left = text_left + title_width + 8.0;
    for (text, tone) in badges {
        badge_left += widgets::paint_badge(ui, egui::pos2(badge_left, title_top + 10.0), text, *tone) + 6.0;
    }
    if !single_line {
        let caption_galley = widgets::clipped_text(ui, caption, theme::regular(text_size::SMALL), palette.text_muted, width, 1);
        ui.painter().galley(egui::pos2(text_left, rect.top() + 27.0), caption_galley, palette.text_muted);
    }
    if trailing.caption.is_empty() {
        ui.painter().text(egui::pos2(rect.right() - 12.0, rect.center().y), Align2::RIGHT_CENTER, trailing.text, theme::semibold(text_size::BODY), palette.text);
    } else {
        ui.painter().text(egui::pos2(rect.right() - 12.0, rect.top() + 7.0), Align2::RIGHT_TOP, trailing.text, theme::semibold(text_size::BODY), palette.text);
        ui.painter().text(egui::pos2(rect.right() - 12.0, rect.top() + 28.0), Align2::RIGHT_TOP, trailing.caption, theme::regular(text_size::TINY), palette.text_faint);
    }
    interaction.finish(response).clicked()
}

fn item_row(ui: &mut egui::Ui, catalog: &Catalog, assets: &mut super::asset_service::AssetService, vnum: u32, caption: &str, trailing: Trailing<'_>) -> Option<PageEvent> {
    let palette = Palette::of(ui);
    let item = catalog.item(vnum);
    let title = item.map_or_else(|| format!("Bilinmeyen eşya #{vnum}"), |item| item.name.clone());
    let clicked = link_row(ui, &title, caption, &[], trailing, |ui, well| {
        ui.painter().rect_filled(well, CornerRadius::same(CONTROL_RADIUS), palette.surface_raised);
        if let Some(item) = item {
            paint_item_icon(ui, well.shrink(3.0), item, assets, 1.0);
        }
    });
    (clicked && item.is_some()).then_some(PageEvent::OpenItem(vnum))
}

fn mob_caption(mob: &MobRecord) -> String {
    format!("Seviye {} · {}", mob.level, mob_rank_label(&mob.rank))
}

fn mob_row(ui: &mut egui::Ui, catalog: &Catalog, vnum: u32, caption: Option<&str>, trailing: Trailing<'_>) -> Option<PageEvent> {
    let mob = catalog.mob(vnum);
    let title = mob.map_or_else(|| format!("Bilinmeyen canavar #{vnum}"), |mob| mob.name.clone());
    let default_caption = mob.map(mob_caption).unwrap_or_default();
    let badges: Vec<(&str, Tone)> = if mob.is_some_and(|mob| is_boss_rank(&mob.rank)) { vec![("Boss", Tone::Warning)] } else { Vec::new() };
    let clicked = link_row(ui, &title, caption.unwrap_or(&default_caption), &badges, trailing, |ui, well| {
        if let Some(mob) = mob {
            paint_emblem(ui, well, mob);
        }
    });
    (clicked && mob.is_some()).then_some(PageEvent::OpenMob(vnum))
}

/// How many of `total` rows to draw, and (after the rows) the toggle that shows the rest.
struct RowLimit {
    id: egui::Id,
    total: usize,
    expanded: bool,
}

impl RowLimit {
    fn new(ui: &egui::Ui, id_salt: impl egui::AsIdSalt, total: usize) -> Self {
        let id = ui.scope_id().with(id_salt);
        let expanded = ui.data(|data| data.get_temp::<bool>(id)).unwrap_or(false);
        Self { id, total, expanded }
    }

    fn shown(&self) -> usize {
        if self.expanded { self.total } else { self.total.min(VISIBLE_ROWS) }
    }

    fn toggle(&self, ui: &mut egui::Ui) {
        if self.total <= VISIBLE_ROWS {
            return;
        }
        let label = if self.expanded { "Daha az göster".to_string() } else { format!("Tümünü göster ({} tane daha)", self.total - VISIBLE_ROWS) };
        ui.add_space(spacing::TINY);
        if widgets::link_with_font(ui, &label, theme::medium(text_size::SMALL)).clicked() {
            ui.data_mut(|data| data.insert_temp(self.id, !self.expanded));
        }
    }
}

fn sub_heading(ui: &mut egui::Ui, text: &str, count: usize) {
    let palette = Palette::of(ui);
    ui.add_space(spacing::SMALL);
    ui.horizontal(|ui| {
        ui.label(RichText::new(text).font(theme::semibold(text_size::BODY)).color(palette.text));
        ui.label(RichText::new(count.to_string()).font(theme::regular(text_size::SMALL)).color(palette.text_faint));
    });
}

fn note(ui: &mut egui::Ui, text: &str) {
    let palette = Palette::of(ui);
    ui.label(RichText::new(text).font(theme::regular(text_size::SMALL)).color(palette.text_faint));
}

/// The notice of a database section while the tables load or when they are missing; true when there is data.
fn database_state(ui: &mut egui::Ui, database: &Loadable<Arc<DatabaseTables>>, event: &mut Option<PageEvent>) -> bool {
    match database {
        Loadable::Ready(_) => true,
        Loadable::Loading(_) => {
            widgets::skeleton(ui, egui::vec2(ui.available_width(), 44.0));
            false
        }
        Loadable::Failed(_) => {
            ui.horizontal(|ui| {
                ui.allocate_ui(egui::vec2(ui.available_width() - 150.0, 40.0), |ui| widgets::notice(ui, Tone::Warning, DATABASE_UNREACHABLE));
                if widgets::ghost_button(ui, None, "Yeniden dene").on_hover_text("Veritabanına yeniden bağlanmayı dener").clicked() {
                    *event = Some(PageEvent::RetryDatabase);
                }
            });
            false
        }
    }
}

fn drop_caption(drop: &MobDrop, base: String) -> String {
    let mut parts = vec![base];
    if drop.count > 1 {
        parts.push(format!("{} adet", drop.count));
    }
    if let Some(level) = drop.minimum_killer_level {
        parts.push(format!("öldüren en az {level}. seviye olmalı"));
    }
    if drop.kind == DropGroupKind::Kill {
        parts.push("öldürme sayısına bağlı".to_string());
    }
    parts.retain(|part| !part.is_empty());
    parts.join(" · ")
}

/// One cell of a chest grid; returns true when clicked.
fn grid_cell(ui: &mut egui::Ui, size: Vec2, tooltip: &str, top: &str, bottom: &str, paint: impl FnOnce(&egui::Ui, Rect)) -> bool {
    let palette = Palette::of(ui);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let interaction = Interaction::of(ui, &response);
    ui.painter().rect(interaction.pressed_rect(rect), CornerRadius::same(CONTROL_RADIUS), interaction.quiet_fill(&palette, palette.surface_raised), egui::Stroke::new(1.0, interaction.quiet_border(&palette)), egui::StrokeKind::Inside);
    interaction.paint_focus_ring(ui, rect, CONTROL_RADIUS);
    paint(ui, Rect::from_min_max(rect.min + egui::vec2(8.0, 8.0), egui::pos2(rect.right() - 8.0, rect.bottom() - 40.0)));
    ui.painter().text(egui::pos2(rect.center().x, rect.bottom() - 30.0), Align2::CENTER_CENTER, top, theme::medium(text_size::SMALL), palette.text);
    ui.painter().text(egui::pos2(rect.center().x, rect.bottom() - 13.0), Align2::CENTER_CENTER, bottom, theme::regular(text_size::TINY), palette.text_faint);
    interaction.finish(response).on_hover_text(tooltip).clicked()
}

/// The contents of a chest group as an icon grid.
fn chest_grid(ui: &mut egui::Ui, catalog: &Catalog, assets: &mut super::asset_service::AssetService, group: &SpecialItemGroup, event: &mut Option<PageEvent>) {
    let palette = Palette::of(ui);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(spacing::SMALL, spacing::SMALL);
        for row in &group.rows {
            let count = row.count.map(|count| format!("x{}", grouped_number(count))).unwrap_or_default();
            let value = row.raw_value.map(|value| format!("değer {value}")).unwrap_or_default();
            match &row.target {
                SpecialItemGroupTarget::Item { vnum } => {
                    let item = catalog.item(*vnum);
                    let name = item.map_or_else(|| format!("Bilinmeyen eşya #{vnum}"), |item| item.name.clone());
                    let tooltip = format!("{name}\n{count}  ·  dosyadaki değer: {}", row.raw_value.map_or_else(|| "-".to_string(), |value| value.to_string()));
                    if grid_cell(ui, egui::vec2(92.0, 112.0), &tooltip, &count, &value, |ui, area| match item {
                        Some(item) => paint_item_icon(ui, area, item, assets, 1.6),
                        None => {
                            ui.painter().text(area.center(), Align2::CENTER_CENTER, "?", theme::semibold(22.0), palette.text_faint);
                        }
                    }) && item.is_some()
                    {
                        *event = Some(PageEvent::OpenItem(*vnum));
                    }
                }
                SpecialItemGroupTarget::Named { name } => {
                    let label = match name.to_lowercase().as_str() {
                        "exp" => "Tecrübe",
                        "mob" => "Canavar çıkar",
                        "gold" | "elk" => "Yang",
                        "slow" => "Yavaşlatma",
                        "drain_hp" => "Can kaybı",
                        "poison" => "Zehir",
                        "group" => "Canavar grubu",
                        _ => name.as_str(),
                    };
                    let amount = row.count.map(grouped_number).unwrap_or_default();
                    let opens_mob = name.eq_ignore_ascii_case("mob").then(|| row.count.and_then(|vnum| u32::try_from(vnum).ok())).flatten().filter(|vnum| catalog.mob(*vnum).is_some());
                    let tooltip = match opens_mob.and_then(|vnum| catalog.mob(vnum)) {
                        Some(mob) => format!("{label}: {}", mob.name),
                        None => format!("{label}: {amount}"),
                    };
                    if grid_cell(ui, egui::vec2(92.0, 112.0), &tooltip, &amount, &value, |ui, area| {
                        ui.painter().text(area.center(), Align2::CENTER_CENTER, label, theme::medium(text_size::TINY), palette.text_muted);
                    }) && let Some(vnum) = opens_mob
                    {
                        *event = Some(PageEvent::OpenMob(vnum));
                    }
                }
                SpecialItemGroupTarget::Number { value: number } => {
                    grid_cell(ui, egui::vec2(92.0, 112.0), "Bu satır bir eşya değil, bir sayı çifti.", &number.to_string(), &value, |_, _| {});
                }
            }
        }
    });
}

/// "Sandık içeriği", when the item opens a group.
fn chest_card(ui: &mut egui::Ui, catalog: &Catalog, index: &GameDataIndex, item: &ItemRecord, assets: &mut super::asset_service::AssetService, event: &mut Option<PageEvent>) {
    let groups = index.chest_contents(item.vnum);
    if groups.is_empty() {
        return;
    }
    ui.add_space(spacing::LARGE);
    widgets::card(ui, |ui| {
        widgets::section_title(ui, "Sandık içeriği");
        note(ui, "Bu eşya açıldığında aşağıdakilerden çıkar. Bir kutuya tıklayınca o eşyanın sayfası açılır.");
        for group in groups {
            ui.add_space(spacing::SMALL);
            if let Some(group_type) = &group.group_type {
                widgets::badge(ui, &format!("Grup türü: {group_type}"), Tone::Neutral).on_hover_text("special_item_group.txt dosyasındaki Type satırı.");
            }
            chest_grid(ui, catalog, assets, group, event);
        }
        ui.add_space(spacing::SMALL);
        note(ui, &format!("\"değer\" dosyadaki sayıdır, yüzde değildir. {FILE_VALUE_NOTE}"));
    });
}

/// "Nereden elde edilir".
fn sources_card(ui: &mut egui::Ui, catalog: &Catalog, relations: &Relations<'_>, index: &GameDataIndex, item: &ItemRecord, assets: &mut super::asset_service::AssetService, event: &mut Option<PageEvent>) {
    let palette = Palette::of(ui);
    ui.add_space(spacing::LARGE);
    widgets::card(ui, |ui| {
        widgets::section_title(ui, "Nereden elde edilir");
        let mut any = false;

        let mut drops = index.drops.of_item(item.vnum);
        drops.sort_by(|left, right| right.chance_percent.total_cmp(&left.chance_percent));
        if !drops.is_empty() {
            any = true;
            sub_heading(ui, "Canavarlardan düşer", drops.len());
            let limit = RowLimit::new(ui, ("drops", item.vnum), drops.len());
            for drop in &drops[..limit.shown()] {
                let base = catalog.mob(drop.mob_vnum).map(mob_caption).unwrap_or_default();
                let kills = chance_as_kills(drop.chance_percent).unwrap_or_default();
                if let Some(opened) = mob_row(ui, catalog, drop.mob_vnum, Some(&drop_caption(drop, base)), Trailing { text: &chance_text(drop.chance_percent), caption: &kills }) {
                    *event = Some(opened);
                }
            }
            limit.toggle(ui);
            note(ui, DROP_CHANCE_NOTE);
        }

        let chests: Vec<_> = index.groups_containing(item.vnum).into_iter().filter(|(group, _)| catalog.item(group.vnum).is_some()).collect();
        if !chests.is_empty() {
            any = true;
            sub_heading(ui, "Sandıklardan çıkar", chests.len());
            let limit = RowLimit::new(ui, ("chests", item.vnum), chests.len());
            for (group, row_position) in &chests[..limit.shown()] {
                let row = &group.rows[*row_position];
                let count = row.count.map(|count| format!("{} adet", grouped_number(count))).unwrap_or_default();
                let value = row.raw_value.map(|value| value.to_string()).unwrap_or_else(|| "-".to_string());
                if let Some(opened) = item_row(ui, catalog, assets, group.vnum, &count, Trailing { text: &value, caption: "dosyadaki değer" }) {
                    *event = Some(opened);
                }
            }
            limit.toggle(ui);
        }

        let recipes = index.recipes_rewarding(item.vnum);
        if !recipes.is_empty() {
            any = true;
            sub_heading(ui, "Üretilir", recipes.len());
            for recipe in &recipes {
                egui::Frame::new().fill(palette.surface_raised).corner_radius(CornerRadius::same(CONTROL_RADIUS)).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Üreten:").color(palette.text_muted));
                        for npc in &recipe.npc_vnums {
                            let name = catalog.mob(*npc).map_or_else(|| format!("NPC #{npc}"), |mob| mob.name.clone());
                            if widgets::link(ui, &name).clicked() && catalog.mob(*npc).is_some() {
                                *event = Some(PageEvent::OpenMob(*npc));
                            }
                        }
                        if let Some(gold) = recipe.gold.filter(|gold| *gold > 0) {
                            widgets::badge(ui, &yang_text(gold), Tone::Neutral);
                        }
                        if let Some(raw_percent) = recipe.raw_percent {
                            widgets::badge(ui, &format!("percent: {raw_percent}"), Tone::Neutral).on_hover_text(format!("cube.txt dosyasındaki percent değeri. {FILE_VALUE_NOTE}"));
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Malzemeler:").color(palette.text_muted));
                        for material in &recipe.materials {
                            let name = catalog.item(material.vnum).map_or_else(|| format!("#{}", material.vnum), |item| item.name.clone());
                            if widgets::link(ui, &format!("{} x{}", name, material.count)).clicked() && catalog.item(material.vnum).is_some() {
                                *event = Some(PageEvent::OpenItem(material.vnum));
                            }
                        }
                    });
                });
            }
        }

        if let Some(database) = relations.database.ready() {
            let offers = database.shops_selling(item.vnum);
            if !offers.is_empty() {
                any = true;
                sub_heading(ui, "NPC'lerde satılır", offers.len());
                for offer in offers {
                    let price = yang_text(item.gold * i64::from(offer.count));
                    let caption = if offer.count > 1 { format!("{} adet", offer.count) } else { String::new() };
                    if let Some(opened) = mob_row(ui, catalog, offer.npc_vnum, Some(&caption), Trailing { text: &price, caption: "" }) {
                        *event = Some(opened);
                    }
                }
            }
        }

        let quests: Vec<_> = index.quest_items.of_item(item.vnum).into_iter().filter(|reference| reference.role == QuestItemRole::Reward).collect();
        if !quests.is_empty() {
            any = true;
            sub_heading(ui, "Görev ödülü", quests.len());
            ui.horizontal_wrapped(|ui| {
                for reference in quests {
                    let label = match reference.count {
                        Some(count) if count > 1 => format!("{}  x{count}", reference.quest),
                        _ => reference.quest.clone(),
                    };
                    widgets::badge(ui, &label, Tone::Accent).on_hover_text(format!("Görev dosyası: {}", reference.script_path));
                }
            });
        }

        let fishing = index.fishing_rows_with(item.vnum);
        if !fishing.is_empty() {
            any = true;
            sub_heading(ui, "Balık tutma", fishing.len());
            note(ui, &format!("fishing.txt dosyasında geçiyor. {FILE_VALUE_NOTE}"));
        }

        if !any {
            ui.add_space(spacing::SMALL);
            widgets::notice(ui, Tone::Neutral, "Bu eşya hiçbir canavarın düşürme listesinde, sandıkta, üretim tarifinde ya da görev ödülünde geçmiyor.");
        }
        if !matches!(relations.database, Loadable::Ready(_)) {
            ui.add_space(spacing::SMALL);
            database_state(ui, relations.database, event);
        }
    });
}

/// "Nerede kullanılır" (only when there is something).
fn uses_card(ui: &mut egui::Ui, catalog: &Catalog, relations: &Relations<'_>, index: &GameDataIndex, item: &ItemRecord, assets: &mut super::asset_service::AssetService, event: &mut Option<PageEvent>) {
    let recipes = index.recipes_using(item.vnum);
    let upgrades = relations.database.ready().map(|database| database.upgrades_using(&index.items, item.vnum)).unwrap_or_default();
    let quests: Vec<_> = index.quest_items.of_item(item.vnum).into_iter().filter(|reference| reference.role == QuestItemRole::Required).collect();
    let triggers = index.quest_items.triggers_of(item.vnum);
    let blends = index.blends_of(item.vnum);
    if recipes.is_empty() && upgrades.is_empty() && quests.is_empty() && triggers.is_empty() && blends.is_empty() {
        return;
    }
    ui.add_space(spacing::LARGE);
    widgets::card(ui, |ui| {
        widgets::section_title(ui, "Nerede kullanılır");
        if !upgrades.is_empty() {
            sub_heading(ui, "Yükseltme malzemesi", upgrades.len());
            let limit = RowLimit::new(ui, ("upgrades", item.vnum), upgrades.len());
            for (upgraded, recipe) in &upgrades[..limit.shown()] {
                let needed = recipe.materials.iter().find(|material| material.vnum == item.vnum).map_or(0, |material| material.count);
                if let Some(opened) = item_row(ui, catalog, assets, *upgraded, "yükseltilirken gerekir", Trailing { text: &format!("{needed} adet"), caption: &yang_text(recipe.cost) }) {
                    *event = Some(opened);
                }
            }
            limit.toggle(ui);
        }
        if !recipes.is_empty() {
            sub_heading(ui, "Üretim malzemesi", recipes.len());
            let limit = RowLimit::new(ui, ("recipes", item.vnum), recipes.len());
            for recipe in &recipes[..limit.shown()] {
                let needed = recipe.materials.iter().find(|material| material.vnum == item.vnum).map_or(0, |material| material.count);
                for reward in &recipe.rewards {
                    if let Some(opened) = item_row(ui, catalog, assets, reward.vnum, "üretilirken gerekir", Trailing { text: &format!("{needed} adet"), caption: "" }) {
                        *event = Some(opened);
                    }
                }
            }
            limit.toggle(ui);
        }
        if !quests.is_empty() || !triggers.is_empty() {
            sub_heading(ui, "Görevler", quests.len() + triggers.len());
            ui.horizontal_wrapped(|ui| {
                for reference in &quests {
                    widgets::badge(ui, &reference.quest, Tone::Accent).on_hover_text("Bu görev eşyayı sayıyor ya da oyuncudan alıyor.");
                }
                for trigger in &triggers {
                    widgets::badge(ui, &format!("{} · {}", trigger.quest, trigger.event), Tone::Neutral).on_hover_text("Bu görev eşya kullanılınca (ya da verilince) tetiklenir.");
                }
            });
        }
        if !blends.is_empty() {
            sub_heading(ui, "Karışım", blends.len());
            for blend in blends {
                let values: Vec<String> = blend.apply_values.iter().map(i64::to_string).collect();
                let durations: Vec<String> = blend.apply_durations.iter().map(|seconds| readable_duration(*seconds)).collect();
                ui.label(format!("{}: {}", database_apply_label(&blend.apply_type), values.join(" / ")));
                note(ui, &format!("Süreler: {}. {FILE_VALUE_NOTE}", durations.join(" / ")));
            }
        }
    });
}

/// The upgrade chain as a horizontal stepper.
fn refine_card(ui: &mut egui::Ui, catalog: &Catalog, relations: &Relations<'_>, index: &GameDataIndex, item: &ItemRecord, assets: &mut super::asset_service::AssetService, event: &mut Option<PageEvent>) {
    let Some(facts) = index.items.get(item.vnum) else { return };
    let in_chain = facts.refined_vnum != 0 || !index.items.refine_predecessors(facts.vnum).is_empty();
    if !in_chain {
        return;
    }
    let palette = Palette::of(ui);
    ui.add_space(spacing::LARGE);
    widgets::card(ui, |ui| {
        widgets::section_title(ui, "Yükseltme zinciri");
        ui.add_space(spacing::SMALL);
        if !database_state(ui, relations.database, event) {
            return;
        }
        let Some(database) = relations.database.ready() else { return };
        let chain = database.refine_chain(&index.items, item.vnum);
        if chain.is_empty() {
            widgets::notice(ui, Tone::Neutral, "Bu eşya yükseltilemiyor.");
            return;
        }
        egui::ScrollArea::horizontal().id_salt(("refine_chain", item.vnum)).show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = spacing::SMALL;
                let stage = |ui: &mut egui::Ui, vnum: u32, assets: &mut super::asset_service::AssetService, event: &mut Option<PageEvent>| {
                    let current = vnum == item.vnum;
                    let record = catalog.item(vnum);
                    let (rect, response) = ui.allocate_exact_size(egui::vec2(72.0, 92.0), Sense::click());
                    let interaction = Interaction::of(ui, &response);
                    let border = if current { palette.accent } else { interaction.quiet_border(&palette) };
                    ui.painter().rect(interaction.pressed_rect(rect), CornerRadius::same(CONTROL_RADIUS), if current { palette.accent_soft } else { interaction.quiet_fill(&palette, palette.surface_raised) }, egui::Stroke::new(if current { 1.5 } else { 1.0 }, border), egui::StrokeKind::Inside);
                    interaction.paint_focus_ring(ui, rect, CONTROL_RADIUS);
                    if let Some(record) = record {
                        paint_item_icon(ui, Rect::from_min_max(rect.min + egui::vec2(6.0, 6.0), egui::pos2(rect.right() - 6.0, rect.bottom() - 22.0)), record, assets, 1.4);
                    }
                    let grade = record.and_then(|record| record.name.rsplit_once('+').map(|(_, grade)| format!("+{grade}"))).unwrap_or_else(|| format!("#{vnum}"));
                    ui.painter().text(egui::pos2(rect.center().x, rect.bottom() - 12.0), Align2::CENTER_CENTER, grade, theme::medium(text_size::SMALL), palette.text);
                    let response = interaction.finish(response).on_hover_text(record.map_or_else(|| format!("#{vnum}"), |record| record.name.clone()));
                    if response.clicked() && !current && record.is_some() {
                        *event = Some(PageEvent::OpenItem(vnum));
                    }
                };
                stage(ui, chain[0].from_vnum, assets, event);
                for step in &chain {
                    ui.vertical(|ui| {
                        ui.set_width(132.0);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.add_space(4.0);
                        ui.label(RichText::new("→").font(theme::semibold(text_size::SECTION_TITLE)).color(palette.text_faint));
                        match &step.recipe {
                            Some(recipe) => {
                                ui.label(RichText::new(yang_text(recipe.cost)).font(theme::medium(text_size::SMALL)).color(palette.text));
                                ui.label(RichText::new(format!("prob: {}", recipe.raw_probability)).font(theme::regular(text_size::TINY)).color(palette.text_muted)).on_hover_text("refine_proto tablosundaki prob değeri. Sunucunun yeni sürümü yükseltmeyi henüz uygulamadığı için yorumlanmadan gösterilir.");
                                for material in &recipe.materials {
                                    let name = catalog.item(material.vnum).map_or_else(|| format!("#{}", material.vnum), |item| item.name.clone());
                                    if widgets::link_with_font(ui, &format!("{} x{}", name, material.count), theme::regular(text_size::TINY)).on_hover_text("Yükseltme malzemesi").clicked() && catalog.item(material.vnum).is_some() {
                                        *event = Some(PageEvent::OpenItem(material.vnum));
                                    }
                                }
                            }
                            None => {
                                ui.label(RichText::new("tarif yok").font(theme::regular(text_size::TINY)).color(palette.text_faint));
                            }
                        }
                    });
                    stage(ui, step.to_vnum, assets, event);
                }
            });
            ui.add_space(spacing::MEDIUM);
        });
    });
}

fn bonus_table(ui: &mut egui::Ui, id_salt: &str, bonuses: &[&PossibleBonus]) {
    let palette = Palette::of(ui);
    egui::Grid::new(id_salt).num_columns(7).spacing(egui::vec2(spacing::HUGE, 7.0)).striped(true).show(ui, |ui| {
        for header in ["Efsun", "1. seviye", "2. seviye", "3. seviye", "4. seviye", "5. seviye", "prob"] {
            ui.label(RichText::new(header).font(theme::medium(text_size::SMALL)).color(palette.text_muted));
        }
        ui.end_row();
        for bonus in bonuses {
            ui.label(RichText::new(database_apply_label(&bonus.apply)).color(palette.text)).on_hover_text(&bonus.apply);
            for level in 0..5 {
                match bonus.values.get(level) {
                    Some(value) => ui.label(RichText::new(format!("{value:+}")).color(palette.text)),
                    None => ui.label(RichText::new("–").color(palette.text_faint)),
                };
            }
            ui.label(RichText::new(bonus.raw_probability.to_string()).color(palette.text_muted));
            ui.end_row();
        }
    });
}

/// "Alabileceği efsunlar".
fn bonuses_card(ui: &mut egui::Ui, relations: &Relations<'_>, index: &GameDataIndex, item: &ItemRecord, event: &mut Option<PageEvent>) {
    let Some(set) = index.items.get(item.vnum).and_then(attribute_set_of) else { return };
    ui.add_space(spacing::LARGE);
    widgets::card(ui, |ui| {
        widgets::section_title(ui, "Alabileceği efsunlar");
        ui.add_space(spacing::SMALL);
        if !database_state(ui, relations.database, event) {
            return;
        }
        let Some(database) = relations.database.ready() else { return };
        let bonuses = database.possible_bonuses(set);
        if bonuses.is_empty() {
            widgets::notice(ui, Tone::Neutral, "Bu eşya türü için tabloda efsun yok.");
            return;
        }
        let (rare, normal): (Vec<&PossibleBonus>, Vec<&PossibleBonus>) = bonuses.iter().partition(|bonus| bonus.rare);
        egui::ScrollArea::horizontal().id_salt(("bonuses", item.vnum)).show(ui, |ui| {
            if !normal.is_empty() {
                sub_heading(ui, "Efsunlar (1-5)", normal.len());
                bonus_table(ui, "bonus_table", &normal);
            }
            if !rare.is_empty() {
                sub_heading(ui, "Nadir efsunlar (6-7)", rare.len());
                bonus_table(ui, "rare_bonus_table", &rare);
            }
        });
        ui.add_space(spacing::SMALL);
        note(ui, &format!("Tablo: item_attr / item_attr_rare, küme: {set}. \"prob\" tablodaki değerdir; sunucunun yeni sürümü efsun atmayı henüz uygulamadığı için yorumlanmadan gösterilir."));
    });
}

/// Every relation section of an item's detail page.
pub fn item_sections(ui: &mut egui::Ui, catalog: &Catalog, relations: &Relations<'_>, item: &ItemRecord, assets: &mut super::asset_service::AssetService) -> Option<PageEvent> {
    let mut event = None;
    match relations.index {
        Loadable::Ready(index) => {
            chest_card(ui, catalog, index, item, assets, &mut event);
            sources_card(ui, catalog, relations, index, item, assets, &mut event);
            uses_card(ui, catalog, relations, index, item, assets, &mut event);
            refine_card(ui, catalog, relations, index, item, assets, &mut event);
            bonuses_card(ui, relations, index, item, &mut event);
        }
        Loadable::Loading(_) => {
            ui.add_space(spacing::LARGE);
            widgets::skeleton(ui, egui::vec2(ui.available_width(), 160.0));
        }
        Loadable::Failed(message) => {
            ui.add_space(spacing::LARGE);
            widgets::notice(ui, Tone::Warning, &format!("İlişki bilgileri yüklenemedi: {message}"));
        }
    }
    event
}

/// Every relation section of a mob's detail page.
pub fn mob_sections(ui: &mut egui::Ui, catalog: &Catalog, relations: &Relations<'_>, mob: &MobRecord, assets: &mut super::asset_service::AssetService) -> Option<PageEvent> {
    let mut event = None;
    let index = match relations.index {
        Loadable::Ready(index) => index,
        Loadable::Loading(_) => {
            ui.add_space(spacing::LARGE);
            widgets::skeleton(ui, egui::vec2(ui.available_width(), 160.0));
            return None;
        }
        Loadable::Failed(message) => {
            ui.add_space(spacing::LARGE);
            widgets::notice(ui, Tone::Warning, &format!("İlişki bilgileri yüklenemedi: {message}"));
            return None;
        }
    };

    let drops = index.drops.of_mob(mob.vnum);
    if !drops.is_empty() {
        ui.add_space(spacing::LARGE);
        widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                widgets::section_title(ui, "Düşürdükleri");
                ui.label(RichText::new(drops.len().to_string()).color(Palette::of(ui).text_faint));
            });
            ui.add_space(spacing::SMALL);
            let mut sorted: Vec<&MobDrop> = drops.iter().collect();
            sorted.sort_by(|left, right| right.chance_percent.total_cmp(&left.chance_percent));
            let limit = RowLimit::new(ui, ("mob_drops", mob.vnum), sorted.len());
            for drop in &sorted[..limit.shown()] {
                let kills = chance_as_kills(drop.chance_percent).unwrap_or_default();
                if let Some(opened) = item_row(ui, catalog, assets, drop.item_vnum, &drop_caption(drop, String::new()), Trailing { text: &chance_text(drop.chance_percent), caption: &kills }) {
                    event = Some(opened);
                }
            }
            limit.toggle(ui);
            note(ui, DROP_CHANCE_NOTE);
        });
    }

    let spawns = index.spawns.of_mob(mob.vnum);
    if !spawns.is_empty() {
        ui.add_space(spacing::LARGE);
        widgets::card(ui, |ui| {
            let palette = Palette::of(ui);
            ui.horizontal(|ui| {
                widgets::section_title(ui, "Doğduğu haritalar");
                ui.label(RichText::new(spawns.len().to_string()).color(palette.text_faint));
            });
            ui.add_space(spacing::SMALL);
            egui::Grid::new(("spawn_grid", mob.vnum)).num_columns(4).spacing(egui::vec2(spacing::GIANT, 8.0)).striped(true).show(ui, |ui| {
                for header in ["Harita", "Adet", "Yeniden doğma", ""] {
                    ui.label(RichText::new(header).font(theme::medium(text_size::SMALL)).color(palette.text_muted));
                }
                ui.end_row();
                for spawn in spawns {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(map_label(&spawn.map_name)).font(theme::medium(text_size::BODY)).color(palette.text)).on_hover_text(match spawn.map_index {
                            Some(index) => format!("{} (harita no. {index})", spawn.map_name),
                            None => spawn.map_name.clone(),
                        });
                    });
                    let count = match (spawn.certain_count, spawn.possible_count) {
                        (certain, 0) => certain.to_string(),
                        (0, possible) => format!("en çok {possible}"),
                        (certain, possible) => format!("{certain} – {}", certain + possible),
                    };
                    ui.label(count);
                    ui.label(if spawn.respawn_seconds > 0 { readable_duration(i64::from(spawn.respawn_seconds)) } else { "–".to_string() });
                    ui.horizontal(|ui| {
                        if spawn.in_group {
                            widgets::badge(ui, "Grup hâlinde", Tone::Neutral);
                        }
                    });
                    ui.end_row();
                }
            });
        });
    }

    if let Some(database) = relations.database.ready() {
        let offers = database.offers_of_npc(mob.vnum);
        if !offers.is_empty() {
            ui.add_space(spacing::LARGE);
            widgets::card(ui, |ui| {
                ui.horizontal(|ui| {
                    widgets::section_title(ui, "Sattıkları");
                    ui.label(RichText::new(offers.len().to_string()).color(Palette::of(ui).text_faint));
                });
                ui.add_space(spacing::SMALL);
                let limit = RowLimit::new(ui, ("offers", mob.vnum), offers.len());
                for offer in &offers[..limit.shown()] {
                    let price = catalog.item(offer.item_vnum).map(|item| yang_text(item.gold * i64::from(offer.count))).unwrap_or_default();
                    let caption = if offer.count > 1 { format!("{} adet", offer.count) } else { String::new() };
                    if let Some(opened) = item_row(ui, catalog, assets, offer.item_vnum, &caption, Trailing { text: &price, caption: "" }) {
                        event = Some(opened);
                    }
                }
                limit.toggle(ui);
            });
        }
    } else if mob.mob_type == "NPC" {
        ui.add_space(spacing::LARGE);
        widgets::card(ui, |ui| {
            widgets::section_title(ui, "Sattıkları");
            ui.add_space(spacing::SMALL);
            database_state(ui, relations.database, &mut event);
        });
    }

    let triggers = index.quest_items.triggers_of(mob.vnum);
    if !triggers.is_empty() {
        ui.add_space(spacing::LARGE);
        widgets::card(ui, |ui| {
            widgets::section_title(ui, "İlgili görevler");
            ui.add_space(spacing::SMALL);
            ui.horizontal_wrapped(|ui| {
                for trigger in triggers {
                    let event_label = match trigger.event.as_str() {
                        "kill" => "öldürünce",
                        "click" => "tıklayınca",
                        "chat" => "konuşunca",
                        "take" => "eşya verince",
                        "target" => "hedef olunca",
                        other => other,
                    };
                    widgets::badge(ui, &format!("{} · {event_label}", trigger.quest), Tone::Accent);
                }
            });
        });
    }
    event
}
