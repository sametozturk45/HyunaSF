//! The argument form of one command, drawn from its argument descriptions: a check box for a flag, a combo box for an
//! argument with fixed choices, check boxes for a repeatable one, a text field otherwise.

use eframe::egui::{self, Color32, RichText};

use crate::command_model::{ArgumentKind, ArgumentModel, CommandNode};
use crate::invocation::{ArgumentValue, FormValues, is_selection};

/// Width of text fields and combo boxes.
const FIELD_WIDTH: f32 = 280.0;

/// Draws the form; returns true when the user pressed Enter in a text field (run the command).
pub fn show(ui: &mut egui::Ui, command: &CommandNode, values: &mut FormValues) -> bool {
    if command.arguments.is_empty() {
        ui.label(RichText::new("Bu komutun argümanı yok.").weak());
        return false;
    }
    let mut submitted = false;
    egui::Grid::new(("argument_form", &command.path)).num_columns(3).spacing([12.0, 6.0]).show(ui, |ui| {
        for argument in &command.arguments {
            show_label(ui, argument);
            submitted |= show_field(ui, command, argument, values.entry(argument));
            ui.label(RichText::new(help_text(argument)).weak());
            ui.end_row();
        }
    });
    submitted
}

fn show_label(ui: &mut egui::Ui, argument: &ArgumentModel) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(argument.label()).monospace());
        if argument.required {
            ui.label(RichText::new("*").color(required_color(ui)).strong()).on_hover_text("Zorunlu");
        }
    });
}

fn required_color(ui: &egui::Ui) -> Color32 {
    ui.visuals().error_fg_color
}

/// The help of the argument plus what the definition says about defaults and repetition.
fn help_text(argument: &ArgumentModel) -> String {
    let mut parts = Vec::new();
    if !argument.help.is_empty() {
        parts.push(argument.help.clone());
    }
    if !argument.default_values.is_empty() && !argument.help.contains("varsayılan") {
        parts.push(format!("varsayılan: {}", argument.default_values.join(" ")));
    }
    if argument.repeatable && !is_selection(argument) {
        parts.push("birden çok değer boşlukla ayrılır".to_string());
    }
    parts.join(" · ")
}

/// Draws the input of one argument; returns true when Enter was pressed in it.
fn show_field(ui: &mut egui::Ui, command: &CommandNode, argument: &ArgumentModel, value: &mut ArgumentValue) -> bool {
    let identifier = ("argument", &command.path, &argument.identifier);
    match value {
        ArgumentValue::Flag(enabled) => {
            ui.checkbox(enabled, "");
            false
        }
        ArgumentValue::Selection(selected) => {
            ui.horizontal_wrapped(|ui| {
                for choice in &argument.choices {
                    let mut ticked = selected.contains(&choice.name);
                    let response = ui.checkbox(&mut ticked, choice.name.as_str());
                    if !choice.help.is_empty() {
                        response.clone().on_hover_text(&choice.help);
                    }
                    if response.changed() {
                        selected.retain(|name| name != &choice.name);
                        if ticked {
                            selected.push(choice.name.clone());
                        }
                        // Keep the order of the definition, whatever the click order was.
                        selected.sort_by_key(|name| argument.choices.iter().position(|choice| &choice.name == name));
                    }
                }
            });
            false
        }
        ArgumentValue::Text(text) if !argument.choices.is_empty() && argument.kind != ArgumentKind::Flag => {
            let shown = if text.is_empty() { "(boş)".to_string() } else { text.clone() };
            egui::ComboBox::from_id_salt(identifier).width(FIELD_WIDTH).selected_text(shown).show_ui(ui, |ui| {
                if !argument.required {
                    ui.selectable_value(text, String::new(), "(boş)");
                }
                for choice in &argument.choices {
                    let response = ui.selectable_value(text, choice.name.clone(), choice.name.as_str());
                    if !choice.help.is_empty() {
                        response.on_hover_text(&choice.help);
                    }
                }
            });
            false
        }
        ArgumentValue::Text(text) => {
            let hint = if argument.value_name.is_empty() { argument.identifier.clone() } else { argument.value_name.clone() };
            let response = ui.add(egui::TextEdit::singleline(text).id_salt(identifier).desired_width(FIELD_WIDTH).hint_text(hint).password(argument.sensitive));
            response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter))
        }
    }
}
