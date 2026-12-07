//! The result area of one run: the outcome banner and the tabs "Sonuç" (the JSON output drawn by shape: fields,
//! tables, nested sections), "Metin" (the command line program's text output) and "JSON".
//!
//! [`ResultView::new`] does the heavy work (parsing, building the tables) and is called on the worker thread;
//! drawing only touches what is on screen.

use std::collections::HashMap;
use std::time::Duration;

use eframe::egui::{self, Color32, RichText};
use serde_json::Value;

use super::{json_tree, table};
use crate::command_model::{CommandNode, CommandTree};
use crate::drill_down::DrillDownPlan;
use crate::invocation::FormValues;
use crate::result_model::{Field, ResultDocument, Section, SectionContent, TableModel};
use crate::runner::{RunOutput, RunStatus};
use crate::table_view::TableViewState;
use crate::text_lines::TextLines;

/// Height left for everything but the table when a table fills the result area.
const SPACE_AROUND_TABLE: f32 = 150.0;
const SMALLEST_TABLE_HEIGHT: f32 = 220.0;
/// Height of each table when a result has several.
const SHARED_TABLE_HEIGHT: f32 = 360.0;
/// Field values longer than this are drawn as wrapped lines instead of grid cells.
const LONG_FIELD_CHARACTERS: usize = 90;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResultTab {
    Structured,
    Text,
    Json,
}

/// View state of one table: filter / sort / selection, the detail link and the opened row.
#[derive(Default)]
struct TableState {
    view: TableViewState,
    /// The link to the detail command; `None` until looked up once.
    plan: Option<Option<DrillDownPlan>>,
    /// The selected row arranged for display, with the row it was built from.
    detail: Option<(usize, ResultDocument)>,
}

/// Something the user asked for inside a result that the application has to carry out.
pub enum ResultAction {
    /// Open the command at `path` with `values` and run it.
    OpenDetail { path: Vec<String>, values: FormValues },
}

/// One finished run, ready to draw.
pub struct ResultView {
    status: RunStatus,
    error_chain: Vec<String>,
    duration: Duration,
    /// The command line that was run (secrets masked).
    command_line: String,
    /// The form as it was when the command ran (detail links take values from it).
    values_at_run: FormValues,
    document: Option<ResultDocument>,
    text: TextLines,
    json: TextLines,
    tab: ResultTab,
    table_states: HashMap<String, TableState>,
}

impl ResultView {
    /// Prepares the output of a run for display. Call this off the interface thread: large outputs take a while.
    pub fn new(output: RunOutput, command_line: String, values_at_run: FormValues) -> Self {
        let RunOutput { status, error_chain, text, json, raw, duration } = output;
        // A report gives both forms; raw content (an export to the standard output) is JSON only if it parses.
        let (json_source, text) = if json.is_empty() { (raw.clone(), if text.is_empty() { raw } else { format!("{text}{raw}") }) } else { (json, format!("{text}{raw}")) };
        let (document, json) = match parse_json_documents(&json_source) {
            Some(value) => (Some(ResultDocument::from_json(value)).filter(|document| !document.is_empty()), json_source),
            None => (None, String::new()),
        };
        let tab = if document.is_some() { ResultTab::Structured } else { ResultTab::Text };
        Self { status, error_chain, duration, command_line, values_at_run, document, text: TextLines::new(text), json: TextLines::new(json), tab, table_states: HashMap::new() }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, tree: &CommandTree, command: &CommandNode) -> Option<ResultAction> {
        self.show_banner(ui);
        ui.horizontal(|ui| {
            if self.document.is_some() {
                ui.selectable_value(&mut self.tab, ResultTab::Structured, "Sonuç");
            }
            ui.selectable_value(&mut self.tab, ResultTab::Text, "Metin");
            if !self.json.is_empty() {
                ui.selectable_value(&mut self.tab, ResultTab::Json, "JSON");
            }
            ui.separator();
            if ui.add_enabled(!self.text.is_empty(), egui::Button::new("Metni kopyala")).clicked() {
                ui.ctx().copy_text(self.text.text().to_string());
            }
            if ui.add_enabled(!self.json.is_empty(), egui::Button::new("JSON kopyala")).clicked() {
                ui.ctx().copy_text(self.json.text().to_string());
            }
        });
        ui.separator();

        match (self.tab, &self.document) {
            (ResultTab::Structured, Some(document)) => {
                // A lone table fills the result area; several share it.
                let filling_height = (ui.available_height() - SPACE_AROUND_TABLE).max(SMALLEST_TABLE_HEIGHT);
                let table_height = if document.table_count() == 1 { filling_height } else { filling_height.min(SHARED_TABLE_HEIGHT) };
                let mut renderer = DocumentRenderer { tree, command, values_at_run: &self.values_at_run, states: &mut self.table_states, table_height, action: None };
                egui::ScrollArea::vertical().id_salt("structured_result").auto_shrink(false).show(ui, |ui| renderer.document(ui, document, ""));
                renderer.action
            }
            (ResultTab::Json, _) => {
                show_text_lines(ui, "json_lines", &self.json);
                None
            }
            _ => {
                if self.text.is_empty() {
                    ui.label(RichText::new("Komut çıktı üretmedi.").weak());
                } else {
                    show_text_lines(ui, "text_lines", &self.text);
                }
                None
            }
        }
    }

    fn show_banner(&self, ui: &mut egui::Ui) {
        let (color, message) = match self.status {
            RunStatus::Success => (Color32::from_rgb(110, 190, 110), "✔ Başarılı (çıkış kodu 0)"),
            RunStatus::ProblemsFound => (ui.visuals().warn_fg_color, "⚠ Sorun bulundu (çıkış kodu 1)"),
            RunStatus::Failed => (ui.visuals().error_fg_color, "✖ Hata (çıkış kodu 2)"),
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(message).color(color).strong());
            ui.label(RichText::new(format!("· {}", duration_text(self.duration))).weak());
            ui.label(RichText::new(format!("· {}", self.command_line)).weak().monospace());
        });
        for (depth, cause) in self.error_chain.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(depth as f32 * 14.0);
                let text = if depth == 0 { RichText::new(cause).strong() } else { RichText::new(format!("neden: {cause}")) };
                ui.label(text.color(color));
            });
        }
    }
}

/// Parses everything in `text` as JSON: one document as is, several (a command that reported more than once) as an
/// array. `None` when the text is empty or not JSON.
fn parse_json_documents(text: &str) -> Option<Value> {
    let mut documents = serde_json::Deserializer::from_str(text).into_iter::<Value>().collect::<Result<Vec<_>, _>>().ok()?;
    match documents.len() {
        0 => None,
        1 => documents.pop(),
        _ => Some(Value::Array(documents)),
    }
}

/// `850 ms` or `1,25 sn`.
fn duration_text(duration: Duration) -> String {
    if duration < Duration::from_secs(1) { format!("{} ms", duration.as_millis()) } else { format!("{:.2} sn", duration.as_secs_f64()).replace('.', ",") }
}

/// Draws a text in a fixed width font, laying out only the lines on screen.
fn show_text_lines(ui: &mut egui::Ui, identifier: &str, lines: &TextLines) {
    let row_height = ui.text_style_height(&egui::TextStyle::Monospace);
    egui::ScrollArea::both().id_salt(identifier).auto_shrink(false).show_rows(ui, row_height, lines.line_count(), |ui, range| {
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        ui.spacing_mut().item_spacing.y = 0.0;
        for index in range {
            ui.label(RichText::new(lines.line(index)).monospace());
        }
    });
}

/// Draws a [`ResultDocument`] and everything nested in it, keeping one [`TableState`] per table.
struct DocumentRenderer<'a> {
    tree: &'a CommandTree,
    command: &'a CommandNode,
    values_at_run: &'a FormValues,
    states: &'a mut HashMap<String, TableState>,
    table_height: f32,
    action: Option<ResultAction>,
}

impl DocumentRenderer<'_> {
    /// `key` identifies the document among the nested ones (it prefixes the keys of its tables).
    fn document(&mut self, ui: &mut egui::Ui, document: &ResultDocument, key: &str) {
        show_fields(ui, key, &document.fields);
        for section in &document.sections {
            self.section(ui, section, &format!("{key}/{}", section.title));
        }
    }

    fn section(&mut self, ui: &mut egui::Ui, section: &Section, key: &str) {
        match &section.content {
            SectionContent::Table(table) => {
                let title = format!("{} ({} satır)", section.title, table.rows.len());
                egui::CollapsingHeader::new(RichText::new(title).strong()).id_salt(key).default_open(true).show(ui, |ui| self.table(ui, table, key));
            }
            SectionContent::Document(document) => {
                egui::CollapsingHeader::new(RichText::new(&section.title).strong()).id_salt(key).default_open(true).show(ui, |ui| self.document(ui, document, key));
            }
            SectionContent::Tree(value) => json_tree::show(ui, egui::Id::unique(("tree", key)), &section.title, value),
        }
    }

    fn table(&mut self, ui: &mut egui::Ui, table: &TableModel, key: &str) {
        let (tree, command, values_at_run) = (self.tree, self.command, self.values_at_run);
        let state = self.states.entry(key.to_string()).or_default();
        let plan = state.plan.get_or_insert_with(|| DrillDownPlan::find(tree, command, values_at_run, table)).clone();
        let link_clicked = table::show(ui, egui::Id::unique(("table", key)), table, &mut state.view, plan.as_ref().map(|plan| plan.link_column), self.table_height);

        if let (Some(row), Some(plan)) = (link_clicked, &plan) {
            let values = tree.find(&plan.target_path).and_then(|target| plan.values_for_row(target, &table.rows[row]));
            if let Some(values) = values {
                self.action = Some(ResultAction::OpenDetail { path: plan.target_path.clone(), values });
            }
        }

        // The detail of the selected row is a document of its own; its tables get states under `detail_key`.
        let detail_key = format!("{key}/seçili satır");
        let selected_row = state.view.selected_row.filter(|row| *row < table.rows.len());
        if state.detail.as_ref().map(|(row, _)| *row) != selected_row {
            state.detail = selected_row.map(|row| (row, ResultDocument::from_json(table.row_value(row))));
            self.states.retain(|other_key, _| !other_key.starts_with(&detail_key));
        }
        let Some((row, detail)) = self.states.get_mut(key).and_then(|state| state.detail.take()) else { return };
        let mut close = false;
        ui.group(|ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Seçili satır").strong());
                close = ui.small_button("Kapat").clicked();
            });
            self.document(ui, &detail, &detail_key);
        });
        if let Some(state) = self.states.get_mut(key) {
            state.detail = Some((row, detail));
            if close {
                state.view.selected_row = None;
            }
        }
    }
}

/// Key / value lines: a grid when the values are short, wrapped lines when one of them is long.
fn show_fields(ui: &mut egui::Ui, key: &str, fields: &[Field]) {
    if fields.is_empty() {
        return;
    }
    if fields.iter().all(|field| field.value.chars().count() <= LONG_FIELD_CHARACTERS) {
        egui::Grid::new(("fields", key)).num_columns(2).spacing([16.0, 4.0]).striped(true).show(ui, |ui| {
            for field in fields {
                ui.label(RichText::new(&field.name).strong());
                ui.label(&field.value);
                ui.end_row();
            }
        });
    } else {
        for field in fields {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("{}:", field.name)).strong());
                ui.label(&field.value);
            });
        }
    }
    ui.add_space(4.0);
}
