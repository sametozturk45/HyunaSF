//! The fields an item is described with (count, bonuses, stones), shared by the windows that give and edit one.

use eframe::egui::{self, RichText};
use hyunasf_tools::management::items::choosable_applies;

use super::icons::Icon;
use super::item_slots::item_name;
use super::theme::{self, Palette, text_size};
use super::widgets;
use crate::catalog::gift::{BonusChoice, can_add_bonus, stones};
use crate::catalog::labels::apply_label;
use crate::catalog::loader::Catalog;

pub fn field_label(ui: &mut egui::Ui, text: &str) {
    let palette = Palette::of(ui);
    ui.label(RichText::new(text).font(theme::medium(text_size::SMALL)).color(palette.accent));
}

/// The applies an item can be given, with their labels, in the labels' order.
pub fn labelled_applies() -> Vec<(&'static str, String)> {
    let mut applies: Vec<(&'static str, String)> = choosable_applies().into_iter().map(|apply| (apply, apply_label(apply))).collect();
    applies.sort_by(|left, right| left.1.cmp(&right.1));
    applies
}

pub fn count_field(ui: &mut egui::Ui, count: &mut u32, most: u32) {
    field_label(ui, &format!("Adet (en çok {most})"));
    ui.horizontal(|ui| {
        ui.add_sized([110.0, 32.0], egui::DragValue::new(count).range(1..=most));
        for preset in [1, 50, most] {
            if widgets::ghost_button(ui, None, &preset.to_string()).clicked() {
                *count = preset;
            }
        }
    });
}

pub fn bonus_fields(ui: &mut egui::Ui, bonuses: &mut Vec<BonusChoice>, applies: &[(&'static str, String)]) {
    let mut removed = None;
    for (position, bonus) in bonuses.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            let shown = if bonus.apply.is_empty() { "Efsun seç".to_string() } else { apply_label(&bonus.apply) };
            widgets::dropdown(ui, ("item_bonus", position), &shown, 230.0, |ui| {
                for (apply, label) in applies {
                    if widgets::dropdown_choice(ui, label, bonus.apply == *apply) {
                        bonus.apply = (*apply).to_string();
                    }
                }
            });
            ui.add_sized([90.0, 32.0], egui::DragValue::new(&mut bonus.value).range(i64::from(i16::MIN)..=i64::from(i16::MAX)));
            if widgets::icon_button(ui, Icon::Cross, "Bu efsunu çıkar").clicked() {
                removed = Some(position);
            }
        });
    }
    if let Some(position) = removed {
        bonuses.remove(position);
    }
    ui.add_enabled_ui(can_add_bonus(bonuses), |ui| {
        if widgets::ghost_button(ui, None, "+ Efsun ekle").clicked() {
            bonuses.push(BonusChoice::default());
        }
    });
}

/// One list per socket; 0 is an empty one.
pub fn stone_fields(ui: &mut egui::Ui, sockets: &mut [u32], catalog: &Catalog) {
    for (position, stone) in sockets.iter_mut().enumerate() {
        let shown = if *stone == 0 { "Boş yuva".to_string() } else { item_name(Some(catalog), *stone) };
        widgets::dropdown(ui, ("item_stone", position), &shown, 300.0, |ui| {
            if widgets::dropdown_choice(ui, "Boş yuva", *stone == 0) {
                *stone = 0;
            }
            for candidate in stones(&catalog.items) {
                if widgets::dropdown_choice(ui, &format!("{}  #{}", candidate.name, candidate.vnum), *stone == candidate.vnum) {
                    *stone = candidate.vnum;
                }
            }
        });
    }
}
