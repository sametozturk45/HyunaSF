//! A collapsible tree for JSON without a regular shape: objects and arrays fold, scalars are `key: value` lines.

use eframe::egui::{self, RichText};
use serde_json::Value;

/// Children drawn per array / object; the rest is summarized (a tree is for reading, not for ten thousand rows).
const SHOWN_CHILDREN_LIMIT: usize = 200;

/// Draws `value` under `label`. `identifier` must be unique among the trees on screen.
pub fn show(ui: &mut egui::Ui, identifier: egui::Id, label: &str, value: &Value) {
    match value {
        Value::Object(members) => show_container(ui, identifier, &format!("{label}  {{{}}}", members.len()), members.len(), members.iter().map(|(key, member)| (key.clone(), member))),
        Value::Array(items) => show_container(ui, identifier, &format!("{label}  [{}]", items.len()), items.len(), items.iter().enumerate().map(|(index, item)| (index.to_string(), item))),
        scalar => {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("{label}:")).strong());
                ui.label(scalar_text(scalar));
            });
        }
    }
}

fn show_container<'a>(ui: &mut egui::Ui, identifier: egui::Id, header: &str, child_count: usize, children: impl Iterator<Item = (String, &'a Value)>) {
    egui::CollapsingHeader::new(header).id_salt(identifier).show(ui, |ui| {
        for (key, child) in children.take(SHOWN_CHILDREN_LIMIT) {
            show(ui, identifier.with(&key), &key, child);
        }
        if child_count > SHOWN_CHILDREN_LIMIT {
            ui.label(RichText::new(format!("… {} öğe daha (tamamı JSON sekmesinde)", child_count - SHOWN_CHILDREN_LIMIT)).weak());
        }
    });
}

fn scalar_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}
