//! The table widget: a filter line and a table that only lays out the rows on screen, so tens of thousands of rows
//! stay smooth. Sorting, filtering and selection live in `TableViewState`; this file only draws and reports clicks.

use eframe::egui::{self, Color32, RichText};
use egui_extras::{Column, TableBuilder};

use crate::result_model::{Cell, CellValue, Severity, TableModel};
use crate::table_view::TableViewState;

/// Approximate width of one character of the body font, for the initial column widths.
const CHARACTER_WIDTH: f32 = 7.6;
const COLUMN_PADDING: f32 = 22.0;
const NARROWEST_COLUMN: f32 = 44.0;
const HEADER_HEIGHT: f32 = 24.0;

/// Draws the filter line and the table. Returns the model row whose link cell was clicked, if any.
pub fn show(ui: &mut egui::Ui, identifier: egui::Id, table: &TableModel, view: &mut TableViewState, link_column: Option<usize>, max_height: f32) -> Option<usize> {
    let visible: Vec<usize> = view.visible_rows(table).to_vec();
    ui.horizontal(|ui| {
        ui.label("Süz:");
        ui.add(egui::TextEdit::singleline(&mut view.filter).id_salt(identifier.with("filter")).desired_width(240.0).hint_text("satırlarda ara (kelimelerin hepsi)"));
        if !view.filter.is_empty() && ui.small_button("✖").on_hover_text("Süzgeci temizle").clicked() {
            view.filter.clear();
        }
        ui.label(RichText::new(format!("{} / {} satır", visible.len(), table.rows.len())).weak());
        if link_column.is_some() {
            ui.label(RichText::new("· bağlantıya tıklayınca ayrıntı komutu açılır").weak());
        }
    });

    let row_height = ui.text_style_height(&egui::TextStyle::Body) + 6.0;
    let sort = view.sort();
    let mut sort_clicked = None;
    let mut row_clicked = None;
    let mut link_clicked = None;
    let selected_row = view.selected_row;

    egui::ScrollArea::horizontal().id_salt(identifier.with("horizontal")).show(ui, |ui| {
        let mut builder = TableBuilder::new(ui)
            .id_salt(identifier)
            .striped(true)
            .resizable(true)
            .sense(egui::Sense::click())
            .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
            .min_scrolled_height(0.0)
            .max_scroll_height(max_height);
        for column in &table.columns {
            let width = (column.width_characters as f32 * CHARACTER_WIDTH + COLUMN_PADDING).max(NARROWEST_COLUMN);
            builder = builder.column(Column::initial(width).at_least(NARROWEST_COLUMN).clip(true));
        }
        builder
            .header(HEADER_HEIGHT, |mut header| {
                for (index, column) in table.columns.iter().enumerate() {
                    header.col(|ui| {
                        let arrow = match sort {
                            Some(order) if order.column == index && order.descending => " ⬇",
                            Some(order) if order.column == index => " ⬆",
                            _ => "",
                        };
                        let title = RichText::new(format!("{}{arrow}", column.name)).strong();
                        if ui.add(egui::Button::new(title).frame(false)).on_hover_text("Sıralamak için tıkla").clicked() {
                            sort_clicked = Some(index);
                        }
                    });
                }
            })
            .body(|body| {
                body.rows(row_height, visible.len(), |mut row| {
                    let model_row = visible[row.index()];
                    row.set_selected(selected_row == Some(model_row));
                    for (column, cell) in table.rows[model_row].iter().enumerate() {
                        row.col(|ui| {
                            if link_column == Some(column) && !cell.text.is_empty() {
                                if ui.link(cell.text.as_str()).clicked() {
                                    link_clicked = Some(model_row);
                                }
                            } else {
                                show_cell(ui, cell);
                            }
                        });
                    }
                    if row.response().clicked() {
                        row_clicked = Some(model_row);
                    }
                });
            });
    });

    if let Some(column) = sort_clicked {
        view.toggle_sort(column);
    }
    if let Some(row) = row_clicked.filter(|_| link_clicked.is_none()) {
        // A second click on the selected row closes its detail.
        view.selected_row = if view.selected_row == Some(row) { None } else { Some(row) };
    }
    link_clicked
}

fn show_cell(ui: &mut egui::Ui, cell: &Cell) {
    let text = RichText::new(cell.text.as_str());
    let text = match &cell.value {
        CellValue::Severity(severity) => text.color(severity_color(ui, *severity)).strong(),
        CellValue::Nested(_) => text.weak(),
        _ => text,
    };
    // Not selectable: a click anywhere on the row selects the row.
    ui.add(egui::Label::new(text).selectable(false));
}

/// Error red, warning yellow, info grey, in the shades of the current theme.
pub fn severity_color(ui: &egui::Ui, severity: Severity) -> Color32 {
    match severity {
        Severity::Error => ui.visuals().error_fg_color,
        Severity::Warning => ui.visuals().warn_fg_color,
        Severity::Info => ui.visuals().weak_text_color(),
    }
}
