//! The page of one quest: what happens in it step by step (who says what, the answers, what is asked for and given), and the
//! author's script on a second tab.

use std::collections::BTreeMap;

use eframe::egui::{self, RichText, Sense, Vec2};
use hyunasf_tools::quest::contents::{BranchCondition, QuestAction, QuestHandler, QuestStep, QuestText};

use super::PageEvent;
use super::items::paint_item_icon;
use crate::catalog::loader::Catalog;
use crate::catalog::quest_words::{amount_words, condition_words, count_prefix, step_label};
use crate::catalog::quests::{QuestDetail, QuestOverview, QuestSummary, event_label};
use crate::ui::asset_service::AssetService;
use crate::ui::icons::Icon;
use crate::ui::theme::{self, Palette, spacing, text_size};
use crate::ui::widgets::{self, Interaction, Tone};

const TABS: [&str; 2] = ["Adımlar", "Betik"];
/// A quest with more steps opens with only the first ones unfolded.
const UNFOLDED_STEPS: usize = 4;
/// Characters named before "+N".
const NAMED_TARGETS: usize = 8;

/// The view state of an open quest.
pub struct QuestDetailView {
    pub name: String,
    /// The steps the user folded or unfolded.
    folding: BTreeMap<String, bool>,
    /// A step to bring into view on the next frame.
    wanted_step: Option<String>,
}

/// What the lines are drawn with.
struct Drawing<'a> {
    catalog: Option<&'a Catalog>,
    event: Option<PageEvent>,
    /// A step the user clicked.
    wanted_step: Option<String>,
}

impl Drawing<'_> {
    fn item_name(&self, vnum: u32) -> String {
        self.catalog.and_then(|catalog| catalog.item(vnum)).map_or_else(|| format!("eşya #{vnum}"), |item| item.name.clone())
    }

    fn mob_name(&self, vnum: u32) -> String {
        self.catalog.and_then(|catalog| catalog.mob(vnum)).map_or_else(|| format!("canavar #{vnum}"), |mob| mob.name.clone())
    }

    fn words(&self, text: &QuestText) -> String {
        text.display(&|vnum| self.item_name(vnum), &|vnum| self.mob_name(vnum))
    }

    /// "Verir: 5 × Kırmızı İksir", the name leading to the item.
    fn item_line(&mut self, ui: &mut egui::Ui, verb: &str, tone: Tone, vnum: Option<u32>, count: Option<u32>) {
        ui.horizontal_wrapped(|ui| {
            widgets::badge(ui, verb, tone);
            match vnum {
                Some(vnum) => {
                    if widgets::link(ui, &format!("{}{}", count_prefix(count), self.item_name(vnum))).clicked() {
                        self.event = Some(PageEvent::OpenItem(vnum));
                    }
                }
                None => {
                    ui.label(RichText::new("hangi eşya olduğunu görev hesaplar").color(Palette::of(ui).text_muted));
                }
            }
        });
    }

    fn badge_line(ui: &mut egui::Ui, label: &str, tone: Tone, text: &str) {
        ui.horizontal_wrapped(|ui| {
            widgets::badge(ui, label, tone);
            ui.label(RichText::new(text).color(Palette::of(ui).text));
        });
    }

    fn actions(&mut self, ui: &mut egui::Ui, actions: &[QuestAction]) {
        let palette = Palette::of(ui);
        for action in actions {
            match action {
                QuestAction::Title { text } => {
                    ui.add_space(spacing::TINY);
                    ui.label(RichText::new(self.words(text)).font(theme::semibold(text_size::BODY)).color(palette.ornament));
                }
                QuestAction::Say { text } => {
                    ui.label(RichText::new(self.words(text)).color(palette.text));
                }
                QuestAction::Highlight { text } => {
                    ui.label(RichText::new(self.words(text)).color(palette.accent));
                }
                QuestAction::PlayerSpeaks => {
                    ui.add_space(spacing::TINY);
                    ui.label(RichText::new("Oyuncu:").font(theme::semibold(text_size::BODY)).color(palette.text_bright));
                }
                QuestAction::Choice { options } if options.is_empty() => {
                    Self::badge_line(ui, "Seçim", Tone::Accent, "Seçenekleri görev o an hazırlar.");
                }
                QuestAction::Choice { options } => {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Seçenekler:").color(palette.text_muted));
                        for option in options {
                            widgets::badge(ui, &self.words(option).replace('\n', " "), Tone::Accent);
                        }
                    });
                }
                QuestAction::Letter { text } => Self::badge_line(ui, "Görev listesinde", Tone::Neutral, &self.words(text)),
                QuestAction::Notice { text } => Self::badge_line(ui, "Ekranda yazar", Tone::Neutral, &self.words(text)),
                QuestAction::GiveItem { vnum, count } => self.item_line(ui, "Verir", Tone::Success, *vnum, *count),
                QuestAction::TakeItem { vnum, count } => self.item_line(ui, "Alır", Tone::Warning, *vnum, *count),
                QuestAction::ChangeMoney { amount, is_taken: true } => Self::badge_line(ui, "Alır", Tone::Warning, &amount_words(*amount, "Yang")),
                QuestAction::ChangeMoney { amount, is_taken: false } => Self::badge_line(ui, "Verir", Tone::Success, &amount_words(*amount, "Yang")),
                QuestAction::GiveExperience { amount } => Self::badge_line(ui, "Verir", Tone::Success, &amount_words(*amount, "tecrübe")),
                QuestAction::Teleport => Self::badge_line(ui, "Işınlar", Tone::Neutral, "Oyuncu başka bir yere gider."),
                QuestAction::GoToStep { step: Some(step) } => {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Sonraki adım:").color(palette.text_muted));
                        if widgets::link(ui, &step_label(step)).clicked() {
                            self.wanted_step = Some(step.clone());
                        }
                    });
                }
                QuestAction::GoToStep { step: None } => Self::badge_line(ui, "Sonraki adım", Tone::Neutral, "görev o an seçer"),
                QuestAction::Branches { branches } => {
                    for branch in branches {
                        ui.add_space(spacing::TINY);
                        let heading = match &branch.condition {
                            BranchCondition::Answer { text } => format!("“{}” seçilirse", self.words(text).replace('\n', " ")),
                            BranchCondition::Code { code } => format!("Eğer {}", condition_words(code, &|vnum| self.item_name(vnum))),
                            BranchCondition::Otherwise => "Değilse".to_string(),
                        };
                        ui.label(RichText::new(heading).font(theme::medium(text_size::SMALL)).color(palette.text_muted));
                        let inner = egui::Frame::new().inner_margin(egui::Margin { left: 18, right: 0, top: 2, bottom: 2 }).show(ui, |ui| {
                            if branch.actions.is_empty() {
                                ui.label(RichText::new("Gösterilecek bir şey olmaz.").font(theme::regular(text_size::SMALL)).color(palette.text_faint));
                            }
                            self.actions(ui, &branch.actions);
                        });
                        let rect = inner.response.rect;
                        ui.painter().vline(rect.left() + 6.0, rect.y_range(), egui::Stroke::new(1.0, palette.border));
                    }
                }
            }
        }
    }

    fn handler(&mut self, ui: &mut egui::Ui, handler: &QuestHandler, vnum_of: &BTreeMap<&str, u32>) {
        let palette = Palette::of(ui);
        ui.horizontal_wrapped(|ui| {
            for event in &handler.events {
                widgets::badge(ui, &event_label(event), Tone::Neutral);
            }
            for target in handler.targets.iter().filter(|target| *target != "notarget").take(NAMED_TARGETS) {
                let vnum = vnum_of.get(target.as_str()).copied();
                let mob = vnum.and_then(|vnum| self.catalog?.mob(vnum));
                let item = vnum.and_then(|vnum| self.catalog?.item(vnum));
                // An item's own events are using it and giving it to someone; the numbers of items and mobs overlap.
                let is_item_event = handler.events.iter().any(|event| matches!(event.as_str(), "use" | "sig_use" | "pick" | "item_informer"));
                match (mob, item) {
                    (_, Some(item)) if is_item_event || mob.is_none() => {
                        if widgets::link(ui, &item.name).clicked() {
                            self.event = Some(PageEvent::OpenItem(item.vnum));
                        }
                    }
                    (Some(mob), _) => {
                        if widgets::link(ui, &mob.name).clicked() {
                            self.event = Some(PageEvent::OpenMob(mob.vnum));
                        }
                    }
                    _ => {
                        ui.label(RichText::new(target).color(palette.text));
                    }
                }
            }
            if handler.targets.len() > NAMED_TARGETS {
                ui.label(RichText::new(format!("+{} diğer", handler.targets.len() - NAMED_TARGETS)).color(palette.text_faint));
            }
        });
        if let Some(text) = &handler.menu_text {
            ui.label(RichText::new(format!("Menüde: “{}”", self.words(text))).font(theme::medium(text_size::BODY)).color(palette.text_bright));
        }
        if let Some(condition) = &handler.condition {
            ui.label(RichText::new(format!("Koşul: {}", condition_words(condition, &|vnum| self.item_name(vnum)))).font(theme::regular(text_size::SMALL)).color(palette.text_muted));
        }
        if handler.actions.is_empty() {
            ui.label(RichText::new("Oyuncunun göreceği bir şey olmaz; görev yalnız kendi kaydını tutar (Betik sekmesi).").font(theme::regular(text_size::SMALL)).color(palette.text_faint));
        }
        self.actions(ui, &handler.actions);
    }
}

/// The clickable title of a step; returns true when clicked.
fn step_heading(ui: &mut egui::Ui, step: &QuestStep, position: usize, is_unfolded: bool) -> egui::Response {
    let palette = Palette::of(ui);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 34.0), Sense::click());
    let interaction = Interaction::of(ui, &response);
    let color = widgets::lerp_color(palette.text, palette.accent, interaction.hover);
    ui.painter().text(rect.left_center(), egui::Align2::LEFT_CENTER, format!("{}. {}", position + 1, step_label(&step.name)), theme::semibold(text_size::SECTION_TITLE), color);
    let chevron = egui::Rect::from_center_size(egui::pos2(rect.right() - 12.0, rect.center().y), Vec2::splat(14.0));
    crate::ui::icons::paint(ui.painter(), chevron, if is_unfolded { Icon::ChevronDown } else { Icon::ChevronRight }, color);
    let count = if step.handlers.is_empty() { "içi boş".to_string() } else { format!("{} olay", step.handlers.len()) };
    ui.painter().text(egui::pos2(chevron.left() - 12.0, rect.center().y), egui::Align2::RIGHT_CENTER, count, theme::regular(text_size::SMALL), palette.text_faint);
    interaction.paint_focus_ring(ui, rect);
    interaction.finish(response)
}

/// "İstediği eşyalar" / "Verdiği eşyalar": icons with names.
fn item_row(ui: &mut egui::Ui, label: &str, vnums: impl ExactSizeIterator<Item = u32>, catalog: Option<&Catalog>, assets: &mut AssetService) -> Option<PageEvent> {
    let mut event = None;
    if vnums.len() == 0 {
        return None;
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(label).font(theme::regular(text_size::SMALL)).color(Palette::of(ui).text_muted));
        for vnum in vnums {
            let Some(item) = catalog.and_then(|catalog| catalog.item(vnum)) else { continue };
            let (well, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
            widgets::paint_well(ui, well);
            paint_item_icon(ui, well.shrink(2.0), item, assets, 1.0);
            if widgets::link_with_font(ui, &item.name, theme::regular(text_size::SMALL)).clicked() {
                event = Some(PageEvent::OpenItem(vnum));
            }
        }
    });
    event
}

impl QuestDetailView {
    pub fn new(name: String) -> Self {
        Self { name, folding: BTreeMap::new(), wanted_step: None }
    }

    /// Draws the page of the quest at `position`. The second value is false when the user went back to the list.
    #[must_use]
    pub fn show(&mut self, ui: &mut egui::Ui, overview: &QuestOverview, position: usize, catalog: Option<&Catalog>, assets: &mut AssetService, tab: &mut usize) -> (Option<PageEvent>, bool) {
        let (quest, detail) = (&overview.quests[position], &overview.details[position]);
        let palette = Palette::of(ui);
        let mut event = None;
        let keep_open = !widgets::ghost_button(ui, Some(Icon::Back), "Görevler").clicked();
        ui.add_space(spacing::MEDIUM);
        ui.label(RichText::new(quest.name.replace('_', " ").trim()).font(theme::semibold(26.0)).color(palette.text));
        if let Some(subject) = &quest.subject {
            ui.label(RichText::new(format!("Oyundaki yazısı: “{subject}”")).color(palette.text_muted));
        }
        event = item_row(ui, "İstediği eşyalar", detail.wanted_items.iter().copied(), catalog, assets).or(event);
        event = item_row(ui, "Verdiği eşyalar", detail.given_items.iter().copied(), catalog, assets).or(event);
        ui.add_space(spacing::SMALL);
        *tab = (*tab).min(TABS.len() - 1);
        widgets::tab_bar(ui, &TABS, tab);
        ui.add_space(spacing::SMALL);
        if *tab == 1 {
            show_source(ui, detail);
        } else {
            event = self.show_steps(ui, quest, detail, &overview.text_problems, catalog).or(event);
        }
        (event, keep_open)
    }

    fn show_steps(&mut self, ui: &mut egui::Ui, quest: &QuestSummary, detail: &QuestDetail, text_problems: &[String], catalog: Option<&Catalog>) -> Option<PageEvent> {
        let vnum_of: BTreeMap<&str, u32> = quest.targets.iter().filter_map(|target| Some((target.folder.as_str(), target.vnum?))).collect();
        let mut drawing = Drawing { catalog, event: None, wanted_step: None };
        egui::ScrollArea::vertical().id_salt(("quest_steps", &self.name)).auto_shrink(false).show(ui, |ui| {
            ui.set_width(ui.available_width() - spacing::MEDIUM);
            for problem in detail.contents.problems.iter().chain(text_problems) {
                widgets::notice(ui, Tone::Warning, &format!("Okunamadı: {problem}"));
                ui.add_space(spacing::SMALL);
            }
            let steps = &detail.contents.steps;
            // The first steps that have something in them.
            let first_steps: Vec<&str> = steps.iter().filter(|step| !step.handlers.is_empty()).take(UNFOLDED_STEPS).map(|step| step.name.as_str()).collect();
            for (position, step) in steps.iter().enumerate() {
                let is_unfolded = self.folding.get(&step.name).copied().unwrap_or_else(|| first_steps.contains(&step.name.as_str()));
                widgets::card(ui, |ui| {
                    let heading = step_heading(ui, step, position, is_unfolded);
                    if heading.clicked() {
                        self.folding.insert(step.name.clone(), !is_unfolded);
                    }
                    if self.wanted_step.as_ref() == Some(&step.name) {
                        heading.scroll_to_me(Some(egui::Align::TOP));
                        self.wanted_step = None;
                    }
                    if !is_unfolded {
                        return;
                    }
                    if step.handlers.is_empty() {
                        ui.label(RichText::new("Bu adımda görevin yaptığı bir şey yok.").color(Palette::of(ui).text_faint));
                    }
                    for (handler_position, handler) in step.handlers.iter().enumerate() {
                        if handler_position > 0 {
                            ui.add_space(spacing::SMALL);
                            widgets::divider(ui);
                        }
                        ui.push_id(handler_position, |ui| drawing.handler(ui, handler, &vnum_of));
                    }
                });
                ui.add_space(spacing::SMALL);
            }
            ui.label(RichText::new("‹…› içindekileri görev oyun sırasında hesaplar. Görevin kendi kayıtları gösterilmez; tamamı Betik sekmesindedir.").font(theme::regular(text_size::SMALL)).color(Palette::of(ui).text_faint));
            ui.add_space(spacing::GIANT);
        });
        if let Some(step) = drawing.wanted_step {
            self.folding.insert(step.clone(), true);
            self.wanted_step = Some(step);
            ui.ctx().request_repaint();
        }
        drawing.event
    }
}

/// The author's file with line numbers.
fn show_source(ui: &mut egui::Ui, detail: &QuestDetail) {
    let palette = Palette::of(ui);
    let Some(source) = &detail.source else {
        widgets::empty_state(ui, "Betik bulunamadı", "quest_list dosyasındaki kaynakların hiçbiri bu görevi tanımlamıyor.");
        return;
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("quest/{}", source.list_path)).monospace().color(palette.text_muted));
        if widgets::icon_button(ui, Icon::Copy, "Betiği kopyala").clicked() {
            ui.ctx().copy_text(source.text.clone());
        }
    });
    let lines: Vec<&str> = source.text.lines().collect();
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let row_height = ui.text_style_height(&egui::TextStyle::Monospace);
    ui.spacing_mut().item_spacing.y = 4.0;
    egui::ScrollArea::both().id_salt(("quest_source", &source.list_path)).auto_shrink(false).show_rows(ui, row_height, lines.len(), |ui, rows| {
        for row in rows {
            let mut line = egui::text::LayoutJob::default();
            line.append(&format!("{:>5}   ", row + 1), 0.0, egui::TextFormat::simple(font.clone(), palette.text_faint));
            line.append(&lines[row].replace('\t', "    "), 0.0, egui::TextFormat::simple(font.clone(), palette.text));
            ui.add(egui::Label::new(line).wrap_mode(egui::TextWrapMode::Extend));
        }
    });
}
