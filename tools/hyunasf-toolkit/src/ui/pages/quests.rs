//! "Görevler": every quest with the characters it involves and its steps, and a progress view of what the quests
//! still need from the server.

use std::sync::Arc;

use eframe::egui::{self, RichText};

use super::PageEvent;
use super::quest_detail::QuestDetailView;
use crate::catalog::loader::Catalog;
use crate::catalog::query::fold_for_search;
use crate::catalog::quest_words::step_label;
use crate::catalog::quests::{QuestOverview, QuestSummary, event_label};
use crate::ui::asset_service::AssetService;
use crate::ui::loadable::Loadable;
use crate::ui::theme::{self, Palette, spacing, text_size};
use crate::ui::widgets::{self, Tone};

/// Missing functions listed before "show all".
const MISSING_PREVIEW: usize = 12;

#[derive(Default)]
pub struct QuestsPage {
    pub search_text: String,
    show_all_missing: bool,
    /// The open quest.
    selected: Option<QuestDetailView>,
    /// Tab of the open quest: steps or script.
    pub detail_tab: usize,
}

impl QuestsPage {
    pub fn open(&mut self, name: String) {
        if self.selected.as_ref().is_none_or(|view| view.name != name) {
            self.selected = Some(QuestDetailView::new(name));
        }
    }

    pub fn close(&mut self) {
        self.selected = None;
    }

    /// The open quest as its position in the list (for the history).
    pub fn selected_position(&self, quests: Option<&QuestOverview>) -> Option<u32> {
        let name = &self.selected.as_ref()?.name;
        quests?.quests.iter().position(|quest| &quest.name == name).and_then(|position| u32::try_from(position).ok())
    }

    pub fn select_position(&mut self, quests: Option<&QuestOverview>, position: Option<u32>) {
        match position.and_then(|position| quests?.quests.get(position as usize)) {
            Some(quest) => self.open(quest.name.clone()),
            None => self.close(),
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, quests: &Loadable<QuestOverview>, catalog: Option<&Arc<Catalog>>, assets: &mut AssetService) -> Option<PageEvent> {
        let palette = Palette::of(ui);
        let overview = match quests {
            Loadable::Ready(overview) => overview,
            Loadable::Loading(_) => {
                widgets::page_header(ui, "Görevler", "Görevler okunuyor…");
                widgets::skeleton_grid(ui, 120.0);
                return None;
            }
            Loadable::Failed(message) => {
                widgets::page_header(ui, "Görevler", "");
                widgets::empty_state(ui, "Görevler okunamadı", message);
                return None;
            }
        };
        if let Some(view) = &mut self.selected {
            if let Some(position) = overview.quests.iter().position(|quest| quest.name == view.name) {
                let (event, keep_open) = view.show(ui, overview, position, catalog.map(Arc::as_ref), assets, &mut self.detail_tab);
                if !keep_open {
                    self.selected = None;
                }
                return event;
            }
            // The quest is not in the tree (any more).
            self.selected = None;
        }
        let mut event = None;
        egui::ScrollArea::vertical().id_salt("quests_scroll").auto_shrink(false).show(ui, |ui| {
            ui.set_width(ui.available_width() - spacing::MEDIUM);
            widgets::page_header(ui, "Görevler", &format!("Sunucudaki {} görev, ilgili karakterler ve adımlarıyla. İçini görmek için birine tıkla.", overview.quests.len()));

            // Progress: what the quests need from the server.
            let functions = &overview.functions;
            widgets::card(ui, |ui| {
                ui.horizontal(|ui| {
                    widgets::section_title(ui, "Görevlerin ihtiyaç duyduğu sunucu işlevleri");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(format!("%{:.0}", functions.fraction() * 100.0)).font(theme::semibold(text_size::SECTION_TITLE)).color(palette.accent));
                    });
                });
                ui.add_space(spacing::SMALL);
                widgets::progress_bar(ui, functions.fraction(), Tone::Accent);
                ui.add_space(spacing::SMALL);
                ui.label(RichText::new(format!("Görevlerin kullandığı {} işlevden {} tanesi hazır, {} tanesi henüz yazılmadı.", functions.needed, functions.ready, functions.missing.len())).color(palette.text_muted));
                if !functions.missing.is_empty() {
                    ui.add_space(spacing::MEDIUM);
                    ui.label(RichText::new("Eksik işlevler (en çok kullanılandan başlayarak)").font(theme::medium(text_size::SMALL)).color(palette.text_muted));
                    ui.add_space(spacing::TINY);
                    let shown = if self.show_all_missing { functions.missing.len() } else { MISSING_PREVIEW.min(functions.missing.len()) };
                    ui.horizontal_wrapped(|ui| {
                        for missing in &functions.missing[..shown] {
                            widgets::badge(ui, &format!("{}  ×{}", missing.name, missing.calls), Tone::Warning).on_hover_text(format!("{} yerde çağrılıyor, {} görev kullanıyor", missing.calls, missing.quests));
                        }
                        if functions.missing.len() > MISSING_PREVIEW && widgets::link_with_font(ui, if self.show_all_missing { "Daha az" } else { "Tümünü göster…" }, theme::medium(text_size::SMALL)).clicked() {
                            self.show_all_missing = !self.show_all_missing;
                        }
                    });
                }
            });
            ui.add_space(spacing::HUGE);

            ui.horizontal(|ui| {
                widgets::search_field(ui, &mut self.search_text, "Görev adı ya da oyundaki yazısı…", ui.available_width().min(480.0));
            });
            ui.add_space(spacing::MEDIUM);

            let needle = fold_for_search(self.search_text.trim());
            let matching: Vec<&QuestSummary> = overview.quests.iter().filter(|quest| needle.is_empty() || quest.search_text.contains(&needle)).collect();
            if matching.is_empty() {
                widgets::empty_state(ui, "Eşleşen görev yok", "Aramayı değiştirmeyi dene.");
            }
            let column_count = ((ui.available_width() / 460.0).floor() as usize).clamp(1, 3);
            let gap = spacing::LARGE;
            let column_width = (ui.available_width() - gap * (column_count as f32 - 1.0)) / column_count as f32;
            for row in matching.chunks(column_count) {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for quest in row {
                        ui.allocate_ui_with_layout(egui::vec2(column_width, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                            ui.set_width(column_width);
                            event = quest_card(ui, quest, catalog).or(event.take());
                        });
                    }
                });
                ui.add_space(spacing::SMALL);
            }
            ui.add_space(spacing::GIANT);
        });
        event
    }
}

fn quest_card(ui: &mut egui::Ui, quest: &QuestSummary, catalog: Option<&Arc<Catalog>>) -> Option<PageEvent> {
    let mut event = None;
    // The whole card opens the quest; the links on it come first.
    let card = ui.scope_builder(egui::UiBuilder::new().id_salt(("quest_card", &quest.name)).sense(egui::Sense::click()), |ui| {
        let is_hovered = ui.response().contains_pointer();
        event = quest_card_contents(ui, quest, catalog, is_hovered);
    });
    if card.response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && event.is_none() {
        event = Some(PageEvent::OpenQuest(quest.name.clone()));
    }
    event
}

fn quest_card_contents(ui: &mut egui::Ui, quest: &QuestSummary, catalog: Option<&Arc<Catalog>>, is_hovered: bool) -> Option<PageEvent> {
    let palette = Palette::of(ui);
    let mut event = None;
    widgets::card(ui, |ui| {
        ui.set_min_height(132.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(quest.name.replace('_', " ").trim()).font(theme::semibold(text_size::SECTION_TITLE)).color(if is_hovered { palette.accent } else { palette.text }));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(format!("{} adım", quest.states.len())).font(theme::regular(text_size::SMALL)).color(palette.text_faint));
            });
        });
        if let Some(subject) = &quest.subject {
            ui.label(RichText::new(format!("“{subject}”")).font(theme::regular(text_size::SMALL)).color(palette.text_muted));
        }
        ui.add_space(spacing::TINY);
        ui.horizontal_wrapped(|ui| {
            for state in quest.states.iter().take(8) {
                widgets::badge(ui, &step_label(state), if state == "start" { Tone::Accent } else { Tone::Neutral });
            }
            if quest.states.len() > 8 {
                ui.label(RichText::new(format!("+{}", quest.states.len() - 8)).color(palette.text_faint));
            }
        });
        ui.add_space(spacing::SMALL);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Karakterler").font(theme::regular(text_size::SMALL)).color(palette.text_muted));
            let named: Vec<(u32, &str)> = quest.targets.iter().filter_map(|target| target.vnum).filter_map(|vnum| Some((vnum, catalog?.mob(vnum)?.name.as_str()))).collect();
            for (vnum, name) in named.iter().take(6) {
                if widgets::link_with_font(ui, name, theme::regular(text_size::SMALL)).clicked() {
                    event = Some(PageEvent::OpenMob(*vnum));
                }
            }
            let unnamed = quest.targets.len() - named.len().min(6);
            if named.is_empty() && quest.targets.iter().all(|target| target.folder == "notarget") {
                ui.label(RichText::new("belirli bir karakter yok").font(theme::regular(text_size::SMALL)).color(palette.text_faint));
            } else if unnamed > 0 {
                ui.label(RichText::new(format!("+{unnamed} diğer")).font(theme::regular(text_size::SMALL)).color(palette.text_faint));
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Tetikleyiciler").font(theme::regular(text_size::SMALL)).color(palette.text_muted));
            let labels: Vec<String> = quest.events.iter().map(|event| event_label(event)).collect();
            ui.label(RichText::new(labels.join(", ")).font(theme::regular(text_size::SMALL)).color(palette.text));
        });
    });
    event
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::test_input::TestScreen;

    #[test]
    fn a_click_on_a_card_opens_the_quest() {
        let screen = TestScreen::new();
        let quest = QuestSummary { name: "pony_buy".to_string(), states: vec!["start".to_string()], ..QuestSummary::default() };
        let mut card = egui::Rect::NOTHING;
        screen.frame(Vec::new(), |ui| {
            assert!(quest_card(ui, &quest, None).is_none());
            card = ui.min_rect();
        });
        let mut event = None;
        screen.frame(TestScreen::click(card.center()), |ui| event = quest_card(ui, &quest, None).or(event.take()));
        assert!(matches!(event, Some(PageEvent::OpenQuest(name)) if name == "pony_buy"));
    }
}
