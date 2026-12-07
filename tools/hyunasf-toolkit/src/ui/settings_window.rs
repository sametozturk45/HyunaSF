//! The settings window: the repository root (empty = found automatically), the theme, and where the settings file is.

use std::path::Path;

use eframe::egui::{self, RichText};

use super::theme::{self, Palette, spacing, text_size};
use super::widgets::{self, Tone};
use crate::catalog::localized::{language_label, language_tag};
use crate::settings::{Settings, ThemeChoice};
use hyunasf_tools::localization::LanguageCode;

/// What the window shows besides the editable settings.
pub struct SettingsStatus<'a> {
    /// The repository root the commands will use right now.
    pub resolved_repository: &'a Path,
    pub legacy_data_found: bool,
    pub settings_file: Option<&'a Path>,
    /// The error of the last attempt to write the settings file.
    pub save_error: Option<&'a str>,
}

/// Draws the window; returns true when a setting changed (the caller saves and applies it).
pub fn show(ctx: &egui::Context, open: &mut bool, settings: &mut Settings, status: &SettingsStatus<'_>) -> bool {
    let mut changed = false;
    let palette = Palette::for_mode(ctx.theme() == egui::Theme::Dark);
    let screen = ctx.content_rect();
    let size = egui::vec2(600.0_f32.min(screen.width() - 80.0), 620.0_f32.min(screen.height() - 120.0));
    let keep_open = widgets::modal(ctx, "settings_window", "Ayarlar", size, |ui| {
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let heading = |ui: &mut egui::Ui, text: &str| {
                ui.add_space(spacing::MEDIUM);
                ui.label(RichText::new(text).font(theme::semibold(text_size::BODY)).color(palette.text));
            };
            let note = |ui: &mut egui::Ui, text: &str| {
                ui.label(RichText::new(text).font(theme::regular(text_size::SMALL)).color(palette.text_muted));
            };

            heading(ui, "Tema");
            let choices = [ThemeChoice::System, ThemeChoice::Dark, ThemeChoice::Light];
            let mut selected = choices.iter().position(|choice| *choice == settings.theme).unwrap_or(0);
            if widgets::segmented(ui, &["Sistem", "Koyu", "Açık"], &mut selected) {
                settings.theme = choices[selected];
                changed = true;
            }

            heading(ui, "Tercih edilen dil");
            let current = settings.preferred_language();
            widgets::dropdown(ui, "preferred_language", &language_label(current), 280.0, |ui| {
                for language in LanguageCode::ALL {
                    if widgets::dropdown_choice(ui, &format!("{}   {}", language_tag(language), language_label(language)), language == current) && language != current {
                        settings.language = Some(language.code().to_string());
                        changed = true;
                    }
                }
            });
            note(ui, "Eşya ve canavar adları bu dilde gösterilir; çevirisi olmayanlar İngilizce görünür. Arama bütün dillerde yapılır.");

            heading(ui, "Depo kökü");
            ui.horizontal(|ui| {
                let field = egui::TextEdit::singleline(&mut settings.repository_root).desired_width((ui.available_width() - 150.0).max(160.0)).hint_text("boş: otomatik bul");
                changed |= ui.add(field).changed();
                if widgets::ghost_button(ui, None, "Otomatik bul").on_hover_text("Alanı boşaltır: depo, çalışılan klasörden yukarı doğru aranır").clicked() {
                    settings.repository_root.clear();
                    changed = true;
                }
            });
            ui.horizontal_wrapped(|ui| {
                note(ui, "Kullanılan:");
                ui.label(RichText::new(status.resolved_repository.display().to_string()).monospace());
                if status.legacy_data_found {
                    widgets::badge(ui, "Oyun verisi bulundu", Tone::Success);
                } else {
                    widgets::badge(ui, "Oyun verisi bulunamadı", Tone::Danger).on_hover_text("Bu klasörde extern/legacy/server yok.");
                }
            });
            note(ui, "Boş bırakılırsa depo, programın çalıştığı klasörden yukarı doğru aranır.");

            heading(ui, "Hatırlanan argümanlar");
            ui.horizontal(|ui| {
                note(ui, &format!("Gelişmiş sayfasında {} komutun son değerleri saklanıyor.", settings.remembered_arguments.len()));
                ui.add_enabled_ui(!settings.remembered_arguments.is_empty(), |ui| {
                    if widgets::ghost_button(ui, None, "Temizle").clicked() {
                        settings.remembered_arguments.clear();
                        changed = true;
                    }
                });
            });

            heading(ui, "Ayar dosyası");
            match status.settings_file {
                Some(file) => ui.label(RichText::new(file.display().to_string()).monospace().color(palette.text_muted)),
                None => ui.label("Ev klasörü bilinmediği için ayarlar saklanmıyor."),
            };
            if let Some(error) = status.save_error {
                ui.label(RichText::new(format!("Ayarlar yazılamadı: {error}")).color(palette.danger));
            }
        });
    });
    if !keep_open {
        *open = false;
    }
    changed
}
