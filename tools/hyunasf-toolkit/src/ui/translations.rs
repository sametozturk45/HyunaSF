//! The "Çeviriler" tab of the item and mob detail pages: the name in every client language, each with a copy button.

use eframe::egui::{self, RichText};
use hyunasf_tools::localization::{LanguageCode, NameKind};

use super::icons::Icon;
use super::theme::{self, Palette, spacing, text_size};
use super::widgets::{self, Tone};
use crate::catalog::loader::Catalog;
use crate::catalog::localized::{language_label, language_tag};

/// Width of the column that holds the language tag and name.
const LANGUAGE_COLUMN_WIDTH: f32 = 380.0;

fn row(ui: &mut egui::Ui, palette: &Palette, tag: &str, tone: Tone, language: &str, name: &str) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(LANGUAGE_COLUMN_WIDTH, 34.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_width(LANGUAGE_COLUMN_WIDTH);
            ui.allocate_ui_with_layout(egui::vec2(46.0, 22.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_width(46.0);
                widgets::badge(ui, tag, tone);
            });
            ui.label(RichText::new(language).color(palette.text_muted));
        });
        if widgets::icon_button(ui, Icon::Copy, "Adı kopyala").clicked() {
            ui.ctx().copy_text(name.to_string());
        }
        ui.add(egui::Label::new(RichText::new(name).font(theme::medium(text_size::BODY)).color(palette.text)).selectable(true));
    });
}

/// Draws the translations card of `vnum`.
pub fn show(ui: &mut egui::Ui, catalog: &Catalog, kind: NameKind, vnum: u32, server_name: &str) {
    let palette = Palette::of(ui);
    widgets::card(ui, |ui| {
        let translations: Vec<(LanguageCode, &str)> = catalog.names.as_ref().map(|names| names.translations(kind, vnum)).unwrap_or_default();
        ui.horizontal(|ui| {
            widgets::section_title(ui, "Çeviriler");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !translations.is_empty() && widgets::ghost_button(ui, Some(Icon::Copy), "Tümünü kopyala").clicked() {
                    let lines: Vec<String> = translations.iter().map(|(language, name)| format!("{}\t{name}", language.code())).collect();
                    ui.ctx().copy_text(lines.join("\n"));
                }
            });
        });
        ui.add_space(spacing::SMALL);
        if catalog.names.is_none() {
            widgets::notice(ui, Tone::Neutral, "Oyun istemcisinin dosyaları bulunamadığı için çeviriler gösterilemiyor.");
        } else if translations.is_empty() {
            widgets::notice(ui, Tone::Neutral, "Bu kaydın istemci dosyalarında çevirisi yok.");
        }
        ui.spacing_mut().item_spacing.y = 2.0;
        for (language, name) in &translations {
            let tone = if *language == catalog.language { Tone::Accent } else { Tone::Neutral };
            row(ui, &palette, &language_tag(*language), tone, &language_label(*language), name);
        }
        ui.add_space(spacing::SMALL);
        row(ui, &palette, "SRV", Tone::Neutral, "Sunucu dosyasındaki ad", server_name);
    });
}
