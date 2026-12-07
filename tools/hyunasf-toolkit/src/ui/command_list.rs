//! The command list of the advanced page: groups as collapsible headers, runnable commands as selectable entries, all
//! read from the command tree (so a new command line command appears here without any change).

use eframe::egui::{self, RichText};

use crate::command_model::{CommandNode, CommandTree};

/// Draws the list; returns the path of the command the user clicked.
pub fn show(ui: &mut egui::Ui, tree: &CommandTree, selected: &[String]) -> Option<Vec<String>> {
    let mut clicked = None;
    egui::ScrollArea::vertical().id_salt("command_list").auto_shrink(false).show(ui, |ui| {
        for command in &tree.commands {
            if let Some(path) = show_node(ui, command, selected) {
                clicked = Some(path);
            }
        }
    });
    clicked
}

/// Draws one command and its sub commands; returns the path the user clicked.
fn show_node(ui: &mut egui::Ui, node: &CommandNode, selected: &[String]) -> Option<Vec<String>> {
    if node.children.is_empty() {
        return show_entry(ui, node, node.name(), selected).then(|| node.path.clone());
    }
    let mut clicked = None;
    egui::CollapsingHeader::new(RichText::new(node.name()).strong()).id_salt(("command_group", &node.path)).default_open(true).show(ui, |ui| {
        // A group that also runs on its own gets an entry for itself.
        if node.runnable && show_entry(ui, node, "(kendisi)", selected) {
            clicked = Some(node.path.clone());
        }
        for child in &node.children {
            if let Some(path) = show_node(ui, child, selected) {
                clicked = Some(path);
            }
        }
    });
    clicked
}

/// Draws the selectable entry of a runnable command; returns true when it was clicked.
fn show_entry(ui: &mut egui::Ui, node: &CommandNode, label: &str, selected: &[String]) -> bool {
    let response = ui.selectable_label(node.path == selected, label);
    let response = if node.about.is_empty() { response } else { response.on_hover_text(&node.about) };
    response.clicked()
}
