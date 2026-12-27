//! "Günlükler": what happened in the game (the log database of the new server, and the original server's old tables) and
//! what the running services print.

use std::time::Duration;

use eframe::egui::{self, RichText, Sense};
use egui_extras::{Column, TableBuilder};
use hyunasf_tools::context::DataPaths;
use hyunasf_tools::management::database::DatabaseAddress;
use hyunasf_tools::management::event_logs::entry_text;
use hyunasf_tools::management::game_logs::{CharacterFilter, LogEntry, LogFilter, LogOverview, LogSource, action_label, log_overview};
use hyunasf_tools::management::server_log::{LogLevel, ServerLogLine};
use hyunasf_tools::management::stack::{service_output, service_states};

use super::PageEvent;
use crate::catalog::labels::grouped_number;
use crate::catalog::loader::Catalog;
use crate::ui::item_slots::item_name;
use crate::ui::loadable::Refreshed;
use crate::ui::theme::{self, Palette, spacing, text_size};
use crate::ui::widgets::{self, Tone};

/// Entries read at once.
const ENTRY_LIMIT: u32 = 1000;
/// Lines read per service.
const LINE_LIMIT: usize = 1500;
/// Typing must rest this long before the database is asked.
const TYPING_REST: Duration = Duration::from_millis(350);
const LIVE_PERIOD: Duration = Duration::from_secs(4);
const ROW_HEIGHT: f32 = 26.0;

/// The periods a log of the new server can be narrowed to, in days.
const PERIODS: [(&str, Option<u32>); 4] = [("Son 24 saat", Some(1)), ("Son 7 gün", Some(7)), ("Son 30 gün", Some(30)), ("Bütün zamanlar", None)];
/// Searching a text looks at every entry of the period, so a week is where it starts.
const FIRST_PERIOD: usize = 1;

/// What the entries on screen were asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Question {
    source: usize,
    kind: Option<&'static str>,
    period: usize,
    text: String,
    character: Option<u32>,
}

/// The entries of one log table with its filters; also shown on a character's own page.
pub struct GameLogView {
    /// Position in [`LogSource::all`].
    source: usize,
    /// Code of the only kind shown.
    kind: Option<&'static str>,
    /// Position in [`PERIODS`].
    period: usize,
    search_text: String,
    overview: Refreshed<LogOverview>,
    entries: Refreshed<Vec<LogEntry>>,
    read_for: Option<Question>,
    /// When the text was last changed (egui time).
    typed_at: f64,
}

impl Default for GameLogView {
    fn default() -> Self {
        Self { source: 0, kind: None, period: FIRST_PERIOD, search_text: String::new(), overview: Refreshed::default(), entries: Refreshed::default(), read_for: None, typed_at: 0.0 }
    }
}

/// A dropdown's row of a log: "Oyun olayları (11.799)", "Eski sunucu: Seviye atlama (12)".
fn source_label(source: LogSource, overview: Option<&LogOverview>) -> String {
    let origin = if source.is_current() { "" } else { "Eski sunucu: " };
    let rows = overview.and_then(|overview| overview.tables.iter().find(|size| size.table == source.name())?.rows);
    let count = rows.map(|rows| format!(" ({})", grouped_number(rows as i64))).unwrap_or_default();
    format!("{origin}{}{count}", source.label())
}

impl GameLogView {
    /// `character` narrows the entries to one character.
    pub fn show(&mut self, ui: &mut egui::Ui, paths: &DataPaths, catalog: Option<&Catalog>, character: Option<&CharacterFilter>) -> Option<PageEvent> {
        let palette = Palette::of(ui);
        let ctx = ui.ctx().clone();
        let mut event = None;
        self.overview.poll();
        self.entries.poll();
        if self.overview.value().is_none() && self.overview.is_due(Duration::from_secs(10)) {
            let paths = paths.clone();
            self.overview.start(&ctx, move || log_overview(&DatabaseAddress::of_stack(&paths)?));
        }

        let sources: Vec<LogSource> = LogSource::all().collect();
        let mut read_again = false;
        ui.horizontal(|ui| {
            let overview = self.overview.value();
            widgets::dropdown(ui, "log_table", &source_label(sources[self.source], overview), 230.0, |ui| {
                for (position, source) in sources.iter().enumerate() {
                    if widgets::dropdown_choice(ui, &source_label(*source, overview), self.source == position) {
                        self.source = position;
                        self.kind = None;
                    }
                }
            });
            let kinds = sources[self.source].kinds();
            if !kinds.is_empty() {
                let shown = self.kind.and_then(action_label).unwrap_or("Bütün türler");
                widgets::dropdown(ui, "log_kind", shown, 160.0, |ui| {
                    if widgets::dropdown_choice(ui, "Bütün türler", self.kind.is_none()) {
                        self.kind = None;
                    }
                    for (code, label) in kinds {
                        if widgets::dropdown_choice(ui, label, self.kind == Some(*code)) {
                            self.kind = Some(*code);
                        }
                    }
                });
                widgets::dropdown(ui, "log_period", PERIODS[self.period].0, 130.0, |ui| {
                    for (position, (label, _)) in PERIODS.iter().enumerate() {
                        if widgets::dropdown_choice(ui, label, self.period == position) {
                            self.period = position;
                        }
                    }
                });
            }
            let width = (ui.available_width() - 60.0).clamp(160.0, 420.0);
            if widgets::search_field(ui, &mut self.search_text, "Olay, ayrıntı ya da karakter…", width).changed() {
                self.typed_at = ctx.input(|input| input.time);
            }
            read_again = widgets::icon_button(ui, crate::ui::icons::Icon::Refresh, "Yeniden oku").clicked();
        });

        let source = sources[self.source];
        let wanted = Question { source: self.source, kind: self.kind, period: self.period, text: self.search_text.trim().to_string(), character: character.map(|character| character.id) };
        if self.read_for.as_ref() != Some(&wanted) || read_again {
            let rested = ctx.input(|input| input.time) - self.typed_at >= TYPING_REST.as_secs_f64();
            let only_text_changed = self.read_for.as_ref().is_some_and(|read_for| Question { text: wanted.text.clone(), ..read_for.clone() } == wanted);
            if rested || !only_text_changed {
                let days = if source.is_current() { PERIODS[self.period].1 } else { None };
                let filter = LogFilter { character: character.cloned(), text: wanted.text.clone(), limit: ENTRY_LIMIT, kind: self.kind.map(str::to_string), days };
                let paths = paths.clone();
                self.entries.clear();
                self.entries.start(&ctx, move || source.read(&DatabaseAddress::of_stack(&paths)?, &filter));
                self.read_for = Some(wanted);
            } else {
                ctx.request_repaint_after(TYPING_REST);
            }
        }

        ui.add_space(spacing::SMALL);
        // A log database that is not installed yet is a state of the server, not a fault.
        if source.is_current() && let Some(problem) = self.overview.value().and_then(|overview| overview.problem.as_deref()) {
            widgets::notice(ui, Tone::Warning, &format!("{problem}\n\nEski sunucunun kayıtları yukarıdaki listeden okunabilir."));
            if read_again {
                self.overview.clear();
            }
            return None;
        }
        if let Some(problem) = self.entries.problem() {
            widgets::notice(ui, Tone::Danger, problem);
            return None;
        }
        let Some(entries) = self.entries.value() else {
            widgets::skeleton(ui, egui::vec2(ui.available_width(), 160.0));
            return None;
        };
        if entries.is_empty() {
            widgets::empty_state(ui, "Kayıt yok", if source.is_current() { "Bu dönemde aradığın gibi bir kayıt yok. Dönemi genişletmeyi dene." } else { "Bu tabloda aradığın gibi bir kayıt yok." });
            return None;
        }
        let shown = if entries.len() as u32 == ENTRY_LIMIT { format!("En yeni {} kayıt", grouped_number(i64::from(ENTRY_LIMIT))) } else { format!("{} kayıt", grouped_number(entries.len() as i64)) };
        ui.label(RichText::new(format!("{shown} · {}", if source.is_current() { "saatler UTC" } else { "eski sunucunun kayıtları, artık yenisi eklenmiyor · saatler o sunucunun saati" })).font(theme::regular(text_size::SMALL)).color(palette.text_faint));
        ui.add_space(spacing::TINY);

        let show_character = character.is_none();
        let small = theme::regular(text_size::SMALL);
        ui.push_id(("log_entries", self.source), |ui| {
            let mut builder = TableBuilder::new(ui).striped(true).cell_layout(egui::Layout::left_to_right(egui::Align::Center)).auto_shrink(false).column(Column::initial(150.0).resizable(true).clip(true));
            if show_character {
                builder = builder.column(Column::initial(130.0).resizable(true).clip(true));
            }
            builder = builder.column(Column::initial(170.0).resizable(true).clip(true)).column(Column::initial(200.0).resizable(true).clip(true)).column(Column::remainder().clip(true));
            builder
                .header(ROW_HEIGHT, |mut header| {
                    let titles = ["Zaman", "Karakter", "Olay", "Eşya", "Ayrıntı"];
                    for title in titles.into_iter().filter(|title| show_character || *title != "Karakter") {
                        header.col(|ui| {
                            ui.label(RichText::new(title).font(theme::medium(text_size::SMALL)).color(palette.accent));
                        });
                    }
                })
                .body(|body| {
                    body.rows(ROW_HEIGHT, entries.len(), |mut row| {
                        let entry = &entries[row.index()];
                        row.col(|ui| {
                            ui.label(RichText::new(&entry.time).font(small.clone()).color(palette.text_muted));
                        });
                        if show_character {
                            row.col(|ui| {
                                if entry.character_id != 0 && !entry.character.is_empty() {
                                    if widgets::link_with_font(ui, &entry.character, small.clone()).clicked() {
                                        event = Some(PageEvent::OpenPlayer(entry.character_id));
                                    }
                                } else {
                                    ui.label(RichText::new(&entry.character).font(small.clone()).color(palette.text));
                                }
                            });
                        }
                        row.col(|ui| {
                            ui.label(RichText::new(action_label(&entry.action).unwrap_or(&entry.action)).font(small.clone()).color(palette.text)).on_hover_text(&entry.action);
                        });
                        row.col(|ui| {
                            if entry.vnum != 0 && widgets::link_with_font(ui, &item_name(catalog, entry.vnum), small.clone()).clicked() {
                                event = Some(PageEvent::OpenItem(entry.vnum));
                            }
                        });
                        row.col(|ui| {
                            let text = entry_text(entry, |vnum| catalog.and_then(|catalog| catalog.mob(vnum)).map_or_else(|| format!("Canavar {vnum}"), |mob| mob.name.clone()));
                            let color = if entry.is_success == Some(false) { palette.danger } else { palette.text_muted };
                            ui.label(RichText::new(&text).font(small.clone()).color(color)).on_hover_text(&text);
                        });
                    });
                });
        });
        event
    }
}

/// The levels the live log can be narrowed to.
const LEVEL_LABELS: [&str; 3] = ["Hepsi", "Uyarılar", "Hatalar"];
const LEVELS: [LogLevel; 3] = [LogLevel::Trace, LogLevel::Warn, LogLevel::Error];

#[derive(Default)]
struct LiveLogView {
    /// Compose service name; empty for all.
    service: String,
    level: usize,
    search_text: String,
    lines: Refreshed<Vec<ServerLogLine>>,
}

/// The newest lines of every running service, newest first.
fn read_live_lines() -> anyhow::Result<Vec<ServerLogLine>> {
    let mut lines = Vec::new();
    for service in service_states()? {
        lines.extend(service_output(&service, Some(LINE_LIMIT))?);
    }
    lines.sort_by(|left, right| right.time.cmp(&left.time));
    Ok(lines)
}

impl LiveLogView {
    fn show(&mut self, ui: &mut egui::Ui) {
        let palette = Palette::of(ui);
        let ctx = ui.ctx().clone();
        self.lines.poll();
        if self.lines.is_due(LIVE_PERIOD) {
            self.lines.start(&ctx, read_live_lines);
        }
        ctx.request_repaint_after(LIVE_PERIOD);

        let lines = self.lines.value().map_or(&[][..], Vec::as_slice);
        let mut services: Vec<&str> = lines.iter().map(|line| line.service.as_str()).collect();
        services.sort_unstable();
        services.dedup();
        ui.horizontal(|ui| {
            let shown = if self.service.is_empty() { "Bütün servisler".to_string() } else { self.service.clone() };
            widgets::dropdown(ui, "live_service", &shown, 170.0, |ui| {
                if widgets::dropdown_choice(ui, "Bütün servisler", self.service.is_empty()) {
                    self.service.clear();
                }
                for service in &services {
                    if widgets::dropdown_choice(ui, service, self.service == *service) {
                        self.service = (*service).to_string();
                    }
                }
            });
            ui.allocate_ui(egui::vec2(290.0, 32.0), |ui| widgets::segmented(ui, &LEVEL_LABELS, &mut self.level));
            let width = (ui.available_width() - spacing::MEDIUM).clamp(160.0, 420.0);
            widgets::search_field(ui, &mut self.search_text, "Satırlarda ara…", width);
        });
        ui.add_space(spacing::SMALL);
        if let Some(problem) = self.lines.problem() {
            widgets::notice(ui, Tone::Danger, problem);
        }
        if self.lines.value().is_none() {
            if self.lines.problem().is_none() {
                widgets::skeleton(ui, egui::vec2(ui.available_width(), 160.0));
            }
            return;
        }
        let wanted = self.search_text.trim().to_lowercase();
        let visible: Vec<&ServerLogLine> = lines.iter().filter(|line| (self.service.is_empty() || line.service == self.service) && line.is_at_least(LEVELS[self.level]) && (wanted.is_empty() || line.message.to_lowercase().contains(&wanted))).collect();
        ui.label(RichText::new(format!("{} satır · en yeni üstte · {} saniyede bir yenilenir · satıra tıklayınca kopyalanır", grouped_number(visible.len() as i64), LIVE_PERIOD.as_secs())).font(theme::regular(text_size::SMALL)).color(palette.text_faint));
        ui.add_space(spacing::TINY);
        if visible.is_empty() {
            widgets::empty_state(ui, "Satır yok", "Süzgeçlere uyan bir satır yazılmamış.");
            return;
        }
        let mono = egui::FontId::monospace(12.5);
        egui::ScrollArea::vertical().id_salt("live_lines").auto_shrink(false).show_rows(ui, ROW_HEIGHT - 4.0, visible.len(), |ui, rows| {
            for line in rows.map(|position| visible[position]) {
                let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width() - spacing::MEDIUM, ROW_HEIGHT - 4.0), Sense::click());
                if response.hovered() {
                    ui.painter().rect_filled(rect, 0.0, palette.surface_raised);
                }
                let color = match line.level {
                    Some(LogLevel::Error) | None => palette.danger,
                    Some(LogLevel::Warn) => palette.warning,
                    Some(LogLevel::Info) => palette.text,
                    Some(LogLevel::Debug | LogLevel::Trace) => palette.text_faint,
                };
                let clock = line.time.get(11..19).unwrap_or("");
                for (left, text, color) in [(6.0, clock, palette.text_faint), (74.0, line.service.as_str(), palette.accent)] {
                    ui.painter().text(egui::pos2(rect.left() + left, rect.center().y), egui::Align2::LEFT_CENTER, text, mono.clone(), color);
                }
                let message = widgets::clipped_text(ui, &line.message, mono.clone(), color, rect.width() - 166.0, 1);
                ui.painter().galley(egui::pos2(rect.left() + 160.0, rect.center().y - message.size().y / 2.0), message, color);
                let response = response.on_hover_text(format!("{} (UTC)\n{}", line.time, line.message));
                if response.clicked() {
                    ctx.copy_text(format!("{} {} {}", line.time, line.service, line.message));
                }
            }
        });
    }
}

#[derive(Default)]
pub struct LogsPage {
    /// 0 = the log database, 1 = live.
    pub tab: usize,
    game_log: GameLogView,
    live_log: LiveLogView,
}

impl LogsPage {
    pub fn show(&mut self, ui: &mut egui::Ui, paths: &DataPaths, catalog: Option<&Catalog>) -> Option<PageEvent> {
        widgets::page_header(ui, "Günlükler", "Oyunda olanlar ve sunucunun yazdıkları.");
        widgets::tab_bar(ui, &["Oyun kayıtları", "Canlı sunucu günlüğü"], &mut self.tab);
        ui.add_space(spacing::SMALL);
        if self.tab == 1 {
            self.live_log.show(ui);
            return None;
        }
        self.game_log.show(ui, paths, catalog, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyunasf_tools::management::game_logs::LogTableSize;

    #[test]
    fn logs_are_listed_with_their_origin_and_size() {
        let (events, old) = (LogSource::by_name("game_event").unwrap(), LogSource::by_name("levellog").unwrap());
        assert_eq!((source_label(events, None), source_label(old, None)), ("Oyun olayları".to_string(), "Eski sunucu: Seviye atlama".to_string()));
        let size = |table, rows| LogTableSize { table, label: "", rows };
        let overview = LogOverview { tables: vec![size("game_event", None), size("levellog", Some(11_799))], problem: None };
        assert_eq!((source_label(events, Some(&overview)), source_label(old, Some(&overview))), ("Oyun olayları".to_string(), "Eski sunucu: Seviye atlama (11.799)".to_string()));
    }

    #[test]
    fn the_first_period_keeps_a_search_small() {
        assert_eq!(PERIODS[GameLogView::default().period].1, Some(hyunasf_tools::management::game_logs::TEXT_SEARCH_DAYS));
    }
}
