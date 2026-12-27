//! "Ana sayfa": the overview (how much data there is, whether it is healthy), a quick search across items and mobs,
//! and the entries opened last.

use std::collections::BTreeSet;
use std::sync::Arc;

use eframe::egui::{self, Align2, CornerRadius, Rect, RichText, Sense};
use hyunasf_tools::management::presence::Presence;
use hyunasf_tools::management::stack::ServiceState;

use super::PageEvent;
use super::items::paint_item_icon;
use crate::catalog::checks::{CheckSummary, HealthStatus};
use crate::catalog::labels::{grouped_number, item_type_label, mob_type_label};
use crate::catalog::loader::Catalog;
use crate::catalog::query::SearchText;
use crate::catalog::quests::QuestOverview;
use crate::settings::{RecentEntry, RecentKind};
use crate::ui::asset_service::AssetService;
use crate::ui::loadable::Loadable;
use crate::ui::management::Overview;
use crate::ui::navigation::Page;
use crate::ui::theme::{self, Palette, spacing, text_size};
use crate::ui::widgets::{self, Tone};

/// Search hits shown per kind.
const HIT_LIMIT: usize = 8;

#[derive(Default)]
pub struct HomePage {
    search_text: String,
}

/// Everything the overview reads.
pub struct HomeData<'a> {
    pub catalog: &'a Loadable<Arc<Catalog>>,
    pub quests: &'a Loadable<QuestOverview>,
    pub checks: Option<&'a Loadable<CheckSummary>>,
    pub recent_entries: &'a [RecentEntry],
    /// The running game, once read.
    pub overview: Option<&'a Overview>,
    pub overview_problem: Option<&'a str>,
}

pub fn status_tone(status: HealthStatus) -> Tone {
    match status {
        HealthStatus::Healthy => Tone::Success,
        HealthStatus::NeedsAttention => Tone::Warning,
        HealthStatus::Broken => Tone::Danger,
    }
}

/// A clickable row with a title and a caption; `leading` paints into the square at the left.
fn result_row(ui: &mut egui::Ui, id_salt: impl egui::AsIdSalt, title: &str, caption: &str, trailing: &str, leading: impl FnOnce(&egui::Ui, Rect)) -> bool {
    let palette = Palette::of(ui);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 52.0), Sense::click());
    let _ = id_salt;
    let interaction = widgets::Interaction::of(ui, &response);
    if interaction.hover > 0.0 {
        ui.painter().rect_filled(interaction.pressed_rect(rect), CornerRadius::ZERO, interaction.blend(palette.surface, palette.surface_raised, palette.surface_pressed));
    }
    interaction.paint_focus_ring(ui, rect.shrink(2.0));
    let response = interaction.finish(response);
    let well = Rect::from_center_size(egui::pos2(rect.left() + 28.0, rect.center().y), egui::vec2(40.0, 40.0));
    leading(ui, well);
    let text_left = well.right() + 12.0;
    let width = rect.right() - text_left - 90.0;
    let title = widgets::clipped_text(ui, title, theme::medium(text_size::BODY), palette.text, width, 1);
    ui.painter().galley(egui::pos2(text_left, rect.top() + 7.0), title, palette.text);
    let caption = widgets::clipped_text(ui, caption, theme::regular(text_size::SMALL), palette.text_muted, width, 1);
    ui.painter().galley(egui::pos2(text_left, rect.top() + 28.0), caption, palette.text_muted);
    ui.painter().text(egui::pos2(rect.right() - 12.0, rect.center().y), Align2::RIGHT_CENTER, trailing, theme::regular(text_size::SMALL), palette.text_faint);
    response.clicked()
}

fn item_row(ui: &mut egui::Ui, catalog: &Catalog, vnum: u32, assets: &mut AssetService) -> Option<PageEvent> {
    let item = catalog.item(vnum)?;
    result_row(ui, ("item_row", vnum), &item.name, &item_type_label(&item.item_type), &format!("#{vnum}"), |ui, well| {
        widgets::paint_well(ui, well);
        paint_item_icon(ui, well.shrink(3.0), item, assets, 1.0);
    })
    .then_some(PageEvent::OpenItem(vnum))
}

fn mob_row(ui: &mut egui::Ui, catalog: &Catalog, vnum: u32) -> Option<PageEvent> {
    let mob = catalog.mob(vnum)?;
    let palette = Palette::of(ui);
    result_row(ui, ("mob_row", vnum), &mob.name, &format!("{} · Seviye {}", mob_type_label(&mob.mob_type), mob.level), &format!("#{vnum}"), |ui, well| {
        widgets::paint_medallion(ui, well.center(), 20.0, palette.danger);
        crate::ui::icons::paint(ui.painter(), well.shrink(9.0), crate::ui::icons::Icon::Mobs, palette.danger);
    })
    .then_some(PageEvent::OpenMob(vnum))
}

/// The server tile: value, caption and tone.
fn server_state(services: &[ServiceState], failed: bool) -> (String, String, Tone) {
    let running = services.iter().filter(|service| service.running).count();
    if failed {
        ("!".to_string(), "Servislerin durumu okunamadı".to_string(), Tone::Danger)
    } else if running == 0 {
        ("Kapalı".to_string(), "Hiçbir servis çalışmıyor".to_string(), Tone::Danger)
    } else if running < services.len() {
        ("Eksik".to_string(), format!("{} servisten {running} tanesi çalışıyor", services.len()), Tone::Warning)
    } else {
        ("Açık".to_string(), format!("{running} servis çalışıyor"), Tone::Success)
    }
}

impl HomePage {
    pub fn show(&mut self, ui: &mut egui::Ui, data: &HomeData<'_>, assets: &mut AssetService) -> Option<PageEvent> {
        let palette = Palette::of(ui);
        let mut event = None;
        egui::ScrollArea::vertical().id_salt("home_scroll").auto_shrink(false).show(ui, |ui| {
            ui.set_width(ui.available_width() - spacing::MEDIUM);
            widgets::page_header(ui, "Hoş geldin", "Sunucu verilerine genel bakış. Bir kutuya tıklayarak ilgili sayfaya geçebilirsin.");

            // Overview tiles: three in a row when there is room, two otherwise.
            let width = ui.available_width();
            let columns = if width >= 900.0 { 3 } else { 2 };
            let tile_width = (width - spacing::LARGE * (columns as f32 - 1.0)) / columns as f32;
            let count = |value: Option<usize>| value.map_or_else(|| "…".to_string(), |count| grouped_number(count as i64));
            let catalog = data.catalog.ready();
            let (check_value, check_caption, check_tone) = match data.checks {
                None => ("—".to_string(), "Henüz denetlenmedi".to_string(), Tone::Neutral),
                Some(Loadable::Loading(_)) => ("…".to_string(), "Denetleniyor".to_string(), Tone::Neutral),
                Some(Loadable::Failed(_)) => ("!".to_string(), "Denetim çalışmadı".to_string(), Tone::Danger),
                Some(Loadable::Ready(summary)) => (summary.status().label().to_string(), format!("{} hata · {} uyarı", summary.errors(), summary.warnings()), status_tone(summary.status())),
            };
            let characters = data.overview.map_or(&[][..], Overview::characters);
            let online = characters.iter().filter(|character| matches!(character.presence, Presence::Online { .. })).map(|character| character.account_id).collect::<BTreeSet<_>>().len();
            let (server_value, server_caption, server_tone) = match data.overview {
                None if data.overview_problem.is_some() => ("!".to_string(), "Durum okunamadı".to_string(), Tone::Danger),
                None => ("…".to_string(), "Durum okunuyor".to_string(), Tone::Neutral),
                Some(overview) => server_state(&overview.stack.services, overview.stack.problem.is_some()),
            };
            let (player_value, player_caption) = match data.overview.map(|overview| &overview.facts) {
                Some(Ok(_)) => (grouped_number(characters.len() as i64), format!("karakter · {online} hesap oyunda")),
                Some(Err(_)) => ("!".to_string(), "Veritabanı okunamadı".to_string()),
                None => ("…".to_string(), "karakter".to_string()),
            };
            let tiles = [
                (Page::Server, "Sunucu", server_value, server_caption, server_tone),
                (Page::Players, "Oyuncular", player_value, player_caption, Tone::Neutral),
                (Page::Items, "Eşyalar", count(catalog.map(|catalog| catalog.items.len())), "kayıtlı eşya".to_string(), Tone::Neutral),
                (Page::Mobs, "Canavarlar", count(catalog.map(|catalog| catalog.mobs.len())), "canavar, NPC ve nesne".to_string(), Tone::Neutral),
                (Page::Quests, "Görevler", count(data.quests.ready().map(|quests| quests.quests.len())), "görev".to_string(), Tone::Neutral),
                (Page::Checks, "Veri sağlığı", check_value, check_caption, check_tone),
            ];
            for row in tiles.chunks(columns) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = spacing::LARGE;
                    for (page, label, value, caption, tone) in row {
                        if widgets::stat_tile(ui, tile_width, label, value, caption, *tone).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            event = Some(PageEvent::OpenPage(*page));
                        }
                    }
                });
                ui.add_space(spacing::SMALL);
            }
            if let Some(message) = data.catalog.failure() {
                ui.add_space(spacing::SMALL);
                ui.label(RichText::new(format!("Veriler okunamadı: {message}")).color(palette.danger));
            }
            if let Some(problem) = assets.problem() {
                ui.add_space(spacing::SMALL);
                ui.label(RichText::new(problem).color(palette.warning));
            }
            ui.add_space(spacing::HUGE);

            // Quick search.
            widgets::card(ui, |ui| {
                widgets::section_title(ui, "Hızlı arama");
                ui.add_space(spacing::SMALL);
                let field_width = ui.available_width().min(720.0);
                widgets::search_field(ui, &mut self.search_text, "Eşya ya da canavar ara: isim veya numara…", field_width);
                let search = SearchText::new(&self.search_text);
                if !search.is_empty()
                    && let Some(catalog) = catalog
                {
                    ui.add_space(spacing::MEDIUM);
                    let item_hits: Vec<u32> = catalog.items.iter().filter(|item| search.matches(&item.name, item.vnum, item.vnum_end)).take(HIT_LIMIT).map(|item| item.vnum).collect();
                    let mob_hits: Vec<u32> = catalog.mobs.iter().filter(|mob| search.matches(&mob.name, mob.vnum, mob.vnum)).take(HIT_LIMIT).map(|mob| mob.vnum).collect();
                    if item_hits.is_empty() && mob_hits.is_empty() {
                        ui.label(RichText::new("Eşleşen kayıt yok.").color(palette.text_muted));
                    }
                    ui.columns(2, |columns| {
                        if !item_hits.is_empty() {
                            columns[0].label(RichText::new("Eşyalar").font(theme::medium(text_size::SMALL)).color(palette.text_muted));
                            for vnum in &item_hits {
                                event = item_row(&mut columns[0], catalog, *vnum, assets).or(event.take());
                            }
                        }
                        if !mob_hits.is_empty() {
                            columns[1].label(RichText::new("Canavarlar").font(theme::medium(text_size::SMALL)).color(palette.text_muted));
                            for vnum in &mob_hits {
                                event = mob_row(&mut columns[1], catalog, *vnum).or(event.take());
                            }
                        }
                    });
                }
            });
            ui.add_space(spacing::LARGE);

            // Recently opened.
            widgets::card(ui, |ui| {
                widgets::section_title(ui, "Son bakılanlar");
                ui.add_space(spacing::SMALL);
                match catalog {
                    Some(catalog) if !data.recent_entries.is_empty() => {
                        let column_count = if ui.available_width() >= 900.0 { 3 } else { 2 };
                        let per_column = data.recent_entries.len().div_ceil(column_count);
                        ui.columns(column_count, |columns| {
                            for (position, entry) in data.recent_entries.iter().enumerate() {
                                let column = &mut columns[position / per_column.max(1)];
                                let clicked = match entry.kind {
                                    RecentKind::Item => item_row(column, catalog, entry.vnum, assets),
                                    RecentKind::Mob => mob_row(column, catalog, entry.vnum),
                                };
                                event = clicked.or(event.take());
                            }
                        });
                    }
                    Some(_) => {
                        ui.label(RichText::new("Henüz bir eşya ya da canavar açmadın. Açtıkların burada görünür.").color(palette.text_muted));
                    }
                    None => widgets::skeleton(ui, egui::vec2(ui.available_width(), 52.0)),
                }
            });
            ui.add_space(spacing::GIANT);
        });
        event
    }
}
