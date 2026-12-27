//! "Denetimler": one button that runs every data check, and a summary a non technical person can read: a traffic
//! light per area, counts, and the findings grouped by what they say, with the details one click away.

use eframe::egui::{self, Align2, Rect, RichText, Sense, Vec2};
use hyunasf_tools::issues::Severity;

use super::PageEvent;
use super::home::status_tone;
use crate::catalog::checks::{CheckSection, CheckSummary, HealthStatus, IssueGroup, severity_explanation, severity_title};
use crate::ui::icons::{self, Icon};
use crate::ui::loadable::Loadable;
use crate::ui::theme::{self, Palette, spacing, text_size};
use crate::ui::widgets::{self, Tone};

/// Occurrences listed when a group is expanded.
const OCCURRENCE_LIMIT: usize = 200;

#[derive(Default)]
pub struct ChecksPage {
    show_notes: bool,
}

fn severity_tone(severity: Severity) -> Tone {
    match severity {
        Severity::Error => Tone::Danger,
        Severity::Warning => Tone::Warning,
        Severity::Info => Tone::Neutral,
    }
}

/// A round status mark with a check, a warning sign or a cross.
fn status_mark(ui: &mut egui::Ui, status: HealthStatus, diameter: f32) {
    let palette = Palette::of(ui);
    let color = status_tone(status).color(&palette);
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::hover());
    widgets::paint_medallion(ui, rect.center(), diameter / 2.0, color);
    let icon = match status {
        HealthStatus::Healthy => Icon::Check,
        HealthStatus::NeedsAttention => Icon::Warning,
        HealthStatus::Broken => Icon::Cross,
    };
    icons::paint(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(diameter * 0.5)), icon, color);
}

impl ChecksPage {
    pub fn show(&mut self, ui: &mut egui::Ui, checks: Option<&Loadable<CheckSummary>>) -> Option<PageEvent> {
        let palette = Palette::of(ui);
        let mut event = None;
        egui::ScrollArea::vertical().id_salt("checks_scroll").auto_shrink(false).show(ui, |ui| {
            ui.set_width(ui.available_width() - spacing::MEDIUM);
            widgets::page_header(ui, "Denetimler", "Sunucu verilerinin tutarlı olup olmadığını tek tıkla kontrol et.");
            let running = checks.is_some_and(Loadable::is_loading);
            widgets::card(ui, |ui| {
                ui.horizontal(|ui| {
                    match checks.and_then(Loadable::ready) {
                        Some(summary) => {
                            status_mark(ui, summary.status(), 56.0);
                            ui.add_space(spacing::MEDIUM);
                            ui.vertical(|ui| {
                                ui.add_space(spacing::TINY);
                                let headline = match summary.status() {
                                    HealthStatus::Healthy => "Her şey yolunda",
                                    HealthStatus::NeedsAttention => "Gözden geçirilmesi gereken noktalar var",
                                    HealthStatus::Broken => "Düzeltilmesi gereken sorunlar var",
                                };
                                ui.label(RichText::new(headline).font(theme::semibold(20.0)).color(palette.text));
                                ui.label(RichText::new(format!("{} hata · {} uyarı · {} not", summary.errors(), summary.warnings(), summary.notes())).color(palette.text_muted));
                            });
                        }
                        None => {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(if running { "Veriler denetleniyor…" } else { "Veriler henüz denetlenmedi" }).font(theme::semibold(20.0)).color(palette.text));
                                ui.label(RichText::new("Eşya, canavar ve görev dosyaları sunucunun kurallarıyla karşılaştırılır. Hiçbir dosya değiştirilmez.").color(palette.text_muted));
                            });
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if running {
                            ui.spinner();
                        } else if widgets::primary_button(ui, Some(Icon::Checks), if checks.is_some() { "Yeniden denetle" } else { "Verileri denetle" }).clicked() {
                            event = Some(PageEvent::RunChecks);
                        }
                    });
                });
            });
            ui.add_space(spacing::LARGE);

            match checks {
                Some(Loadable::Ready(summary)) => {
                    // One tile per area.
                    let gap = spacing::LARGE;
                    let tile_count = summary.sections.len().max(1);
                    let tile_width = (ui.available_width() - gap * (tile_count as f32 - 1.0)) / tile_count as f32;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for section in &summary.sections {
                            section_tile(ui, tile_width, section);
                        }
                    });
                    ui.add_space(spacing::LARGE);
                    ui.checkbox(&mut self.show_notes, "Notları da göster (bir şey yapmayı gerektirmeyen bilgiler)");
                    ui.add_space(spacing::SMALL);
                    for section in &summary.sections {
                        self.section_details(ui, section);
                        ui.add_space(spacing::LARGE);
                    }
                }
                Some(Loadable::Failed(message)) => widgets::empty_state(ui, "Denetim çalışmadı", message),
                Some(Loadable::Loading(_)) => widgets::skeleton_grid(ui, 120.0),
                None => {}
            }
            ui.add_space(spacing::GIANT);
        });
        event
    }

    fn section_details(&self, ui: &mut egui::Ui, section: &CheckSection) {
        let palette = Palette::of(ui);
        widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                widgets::section_title(ui, &section.title);
                widgets::badge(ui, section.status().label(), status_tone(section.status()));
            });
            ui.label(RichText::new(&section.description).color(palette.text_muted));
            ui.add_space(spacing::SMALL);
            if let Some(failure) = &section.failure {
                ui.label(RichText::new(format!("Denetim çalışmadı: {failure}")).color(palette.danger));
                return;
            }
            let groups: Vec<&IssueGroup> = section.groups.iter().filter(|group| self.show_notes || group.severity != Severity::Info).collect();
            if groups.is_empty() {
                ui.label(RichText::new(if section.notes > 0 { "Hata ya da uyarı yok; yalnızca notlar var." } else { "Sorun bulunamadı." }).color(palette.success));
            }
            for (position, group) in groups.iter().enumerate() {
                let header = format!("{}   ·   {} yerde", group.title, group.occurrences.len());
                ui.horizontal(|ui| {
                    widgets::badge(ui, severity_title(group.severity), severity_tone(group.severity)).on_hover_text(severity_explanation(group.severity));
                    egui::CollapsingHeader::new(RichText::new(header).color(palette.text)).id_salt(("issue_group", &section.title, position)).show(ui, |ui| {
                        ui.label(RichText::new(severity_explanation(group.severity)).font(theme::regular(text_size::SMALL)).color(palette.text_muted));
                        ui.add_space(spacing::TINY);
                        for (location, message) in group.occurrences.iter().take(OCCURRENCE_LIMIT) {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(location).monospace().color(palette.text_muted));
                                ui.label(RichText::new(message).font(theme::regular(text_size::SMALL)));
                            });
                        }
                        if group.occurrences.len() > OCCURRENCE_LIMIT {
                            ui.label(RichText::new(format!("… ve {} tane daha (tam liste: Gelişmiş sayfası)", group.occurrences.len() - OCCURRENCE_LIMIT)).color(palette.text_faint));
                        }
                    });
                });
            }
        });
    }
}

fn section_tile(ui: &mut egui::Ui, width: f32, section: &CheckSection) {
    let palette = Palette::of(ui);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 116.0), Sense::hover());
    widgets::paint_card_background(ui, rect, &response);
    let color = status_tone(section.status()).color(&palette);
    let mark_center = egui::pos2(rect.left() + 42.0, rect.center().y);
    widgets::paint_medallion(ui, mark_center, 22.0, color);
    let icon = match section.status() {
        HealthStatus::Healthy => Icon::Check,
        HealthStatus::NeedsAttention => Icon::Warning,
        HealthStatus::Broken => Icon::Cross,
    };
    icons::paint(ui.painter(), Rect::from_center_size(mark_center, Vec2::splat(22.0)), icon, color);
    let left = rect.left() + 80.0;
    ui.painter().text(egui::pos2(left, rect.top() + 24.0), Align2::LEFT_TOP, &section.title, theme::semibold(text_size::SECTION_TITLE), palette.text);
    ui.painter().text(egui::pos2(left, rect.top() + 52.0), Align2::LEFT_TOP, section.status().label(), theme::medium(text_size::SMALL), color);
    let counts = widgets::clipped_text(ui, &format!("{} hata · {} uyarı · {} not", section.errors, section.warnings, section.notes), theme::regular(text_size::SMALL), palette.text_muted, rect.right() - left - 12.0, 2);
    ui.painter().galley(egui::pos2(left, rect.top() + 72.0), counts, palette.text_muted);
}
