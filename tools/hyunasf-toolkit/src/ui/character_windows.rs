//! The windows that change one character: its item ("Eşyayı düzenle"), the EP of its account and its progress with the
//! biologist. Each draws one frame and says what the user wants ([`WindowOutcome`]).

use eframe::egui::{self, RichText, Sense};
use hyunasf_tools::management::biologist::{BiologistChange, BiologistMission, BiologistProgress};
use hyunasf_tools::management::items::OwnedItem;
use hyunasf_tools::management::placement::ItemEdit;

use super::asset_service::AssetService;
use super::icons::Icon;
use super::item_form::{self, field_label};
use super::item_slots::item_name;
use super::management::Change;
use super::pages::items::paint_item_icon;
use super::theme::{self, Palette, spacing, text_size};
use super::widgets::{self, CheckState};
use crate::catalog::gift::{accepts_bonuses, maximum_count};
use crate::catalog::item_edit::ItemEditForm;
use crate::catalog::labels::grouped_number;
use crate::catalog::loader::Catalog;
use crate::catalog::players::{CashMode, cash_change};

/// What a window wants after a frame.
pub enum WindowOutcome {
    KeepOpen,
    Close,
    Apply(Change),
}

/// The buttons at the bottom of a window.
fn footer(ui: &mut egui::Ui, action: &str, enabled: bool) -> Option<bool> {
    let mut answer = None;
    ui.horizontal(|ui| {
        ui.add_enabled_ui(enabled, |ui| {
            if widgets::primary_button(ui, Some(Icon::Check), action).clicked() {
                answer = Some(true);
            }
        });
        if widgets::ghost_button(ui, None, "Vazgeç").clicked() {
            answer = Some(false);
        }
    });
    answer
}

/// The outcome of a frame: the pressed button counts before the closing of the window.
fn outcome(answer: Option<bool>, still_open: bool, change: impl FnOnce() -> Option<Change>) -> WindowOutcome {
    match answer {
        Some(true) => change().map_or(WindowOutcome::KeepOpen, WindowOutcome::Apply),
        Some(false) => WindowOutcome::Close,
        None if still_open => WindowOutcome::KeepOpen,
        None => WindowOutcome::Close,
    }
}

pub struct ItemWindow {
    character_id: u32,
    item_id: u32,
    vnum: u32,
    form: ItemEditForm,
    applies: Vec<(&'static str, String)>,
}

impl ItemWindow {
    pub fn new(character_id: u32, item: &OwnedItem) -> Self {
        Self { character_id, item_id: item.id, vnum: item.vnum, form: ItemEditForm::new(item), applies: item_form::labelled_applies() }
    }

    pub fn show(&mut self, ctx: &egui::Context, catalog: &Catalog, assets: &mut AssetService) -> WindowOutcome {
        let Some(record) = catalog.item(self.vnum) else { return WindowOutcome::Close };
        let has_details = accepts_bonuses(record) || self.form.socket_count(record) > 0;
        let height = if has_details { (ctx.content_rect().height() - 130.0).min(560.0) } else { 260.0 };
        let mut answer = None;
        let mut edit = Ok(ItemEdit::default());
        let still_open = widgets::modal(ctx, "item_window", "Eşyayı düzenle", egui::vec2(440.0, height), |ui| {
            let palette = Palette::of(ui);
            ui.horizontal(|ui| {
                let (well, _) = ui.allocate_exact_size(egui::vec2(52.0, 60.0), Sense::hover());
                widgets::paint_well(ui, well);
                paint_item_icon(ui, well.shrink(4.0), record, assets, 1.5);
                ui.label(RichText::new(&record.name).font(theme::semibold(text_size::SECTION_TITLE)).color(palette.text_bright));
            });
            ui.add_space(spacing::SMALL);
            let fields_height = ui.available_height() - 74.0;
            egui::ScrollArea::vertical().id_salt("item_window_fields").auto_shrink(false).max_height(fields_height).show(ui, |ui| {
                ui.set_width(ui.available_width() - spacing::MEDIUM);
                let most = maximum_count(record);
                if most > 1 {
                    item_form::count_field(ui, &mut self.form.count, most);
                }
                if accepts_bonuses(record) {
                    field_label(ui, "Efsunlar");
                    item_form::bonus_fields(ui, &mut self.form.bonuses, &self.applies);
                    ui.add_space(spacing::SMALL);
                }
                let sockets = self.form.socket_count(record);
                if sockets > 0 {
                    field_label(ui, "Taşlar");
                    item_form::stone_fields(ui, &mut self.form.stones[..sockets], catalog);
                }
            });
            edit = self.form.edit(record);
            widgets::divider(ui);
            answer = footer(ui, "Kaydet", edit.as_ref().is_ok_and(|edit| *edit != ItemEdit::default()));
        });
        outcome(answer, still_open, || Some(Change::EditItem { character_id: self.character_id, item_id: self.item_id, edit: edit.ok()?, item_name: record.name.clone() }))
    }
}

pub struct CashWindow {
    character_id: u32,
    balance: i64,
    mode: usize,
    amount: String,
}

impl CashWindow {
    pub fn new(character_id: u32, balance: i64) -> Self {
        Self { character_id, balance, mode: 0, amount: String::new() }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> WindowOutcome {
        let mut answer = None;
        let mut wanted = None;
        let still_open = widgets::modal(ctx, "cash_window", "EP ver", egui::vec2(380.0, 230.0), |ui| {
            let palette = Palette::of(ui);
            widgets::segmented(ui, &CashMode::LABELS, &mut self.mode);
            ui.add_space(spacing::SMALL);
            ui.add(egui::TextEdit::singleline(&mut self.amount).id_salt("cash_amount").hint_text(widgets::placeholder(ui, "Miktar", theme::regular(text_size::BODY))).desired_width(f32::INFINITY).margin(egui::Margin::symmetric(10, 7)));
            wanted = cash_change(CashMode::ALL[self.mode], &self.amount, self.balance);
            let line = match wanted {
                Some((_, new)) => format!("{} EP → {} EP", grouped_number(self.balance), grouped_number(new)),
                None => format!("Şu an {} EP", grouped_number(self.balance)),
            };
            ui.label(RichText::new(line).color(palette.text));
            ui.label(RichText::new("EP hesaba aittir, bütün karakterleri kullanır.").font(theme::regular(text_size::SMALL)).color(palette.text_faint));
            ui.add_space(spacing::SMALL);
            answer = footer(ui, "Kaydet", wanted.is_some());
        });
        outcome(answer, still_open, || Some(Change::SetCash { character_id: self.character_id, change: wanted?.0 }))
    }
}

pub struct BiologistWindow {
    character_id: u32,
    old: BiologistProgress,
    missions: Vec<BiologistMission>,
    mission: u8,
    collected: u16,
    end_wait: bool,
}

impl BiologistWindow {
    pub fn new(character_id: u32, old: BiologistProgress, missions: &[BiologistMission]) -> Self {
        Self { character_id, old, missions: missions.to_vec(), mission: old.mission, collected: old.collected, end_wait: false }
    }

    fn change(&self) -> BiologistChange {
        BiologistChange { mission: (self.mission != self.old.mission).then_some(self.mission), collected: Some(self.collected), end_wait: self.end_wait }
    }

    pub fn show(&mut self, ctx: &egui::Context, catalog: &Catalog) -> WindowOutcome {
        let mut answer = None;
        let still_open = widgets::modal(ctx, "biologist_window", "Biyoloğu düzenle", egui::vec2(420.0, 300.0), |ui| {
            let palette = Palette::of(ui);
            let label = |mission: Option<&BiologistMission>| mission.map_or("Bütün görevler bitti".to_string(), |mission| format!("{}. {}", u32::from(mission.number) + 1, item_name(Some(catalog), mission.item_vnum)));
            let all_done = u8::try_from(self.missions.len()).unwrap_or(u8::MAX);
            let current = self.missions.iter().find(|mission| mission.number == self.mission);
            field_label(ui, "Yapacağı görev");
            let mut chosen = self.mission;
            widgets::dropdown(ui, "biologist_mission", &label(current), 300.0, |ui| {
                for mission in &self.missions {
                    if widgets::dropdown_choice(ui, &label(Some(mission)), mission.number == self.mission) {
                        chosen = mission.number;
                    }
                }
                if widgets::dropdown_choice(ui, &label(None), self.mission == all_done) {
                    chosen = all_done;
                }
            });
            if chosen != self.mission {
                // Another mission starts from nothing.
                (self.mission, self.collected) = (chosen, if chosen == self.old.mission { self.old.collected } else { 0 });
            }
            ui.add_space(spacing::SMALL);
            if let Some(mission) = self.missions.iter().find(|mission| mission.number == self.mission) {
                field_label(ui, &format!("Teslim edilen eşya ({} gerekli)", mission.item_count));
                ui.add_sized([110.0, 32.0], egui::DragValue::new(&mut self.collected).range(0..=mission.item_count.saturating_sub(1)));
            }
            if self.old.ready_at != 0 && self.mission == self.old.mission && widgets::checkbox(ui, if self.end_wait { CheckState::On } else { CheckState::Off }, "Bekleme süresini sıfırla", None).clicked() {
                self.end_wait = !self.end_wait;
            }
            ui.label(RichText::new("Atlanan görevlerin kalıcı bonusları verilmez.").font(theme::regular(text_size::SMALL)).color(palette.text_faint));
            ui.add_space(spacing::SMALL);
            let is_changed = self.change().apply(self.old, &self.missions).is_ok_and(|new| new != self.old);
            answer = footer(ui, "Kaydet", is_changed);
        });
        outcome(answer, still_open, || Some(Change::SetBiologist { character_id: self.character_id, change: self.change() }))
    }
}
