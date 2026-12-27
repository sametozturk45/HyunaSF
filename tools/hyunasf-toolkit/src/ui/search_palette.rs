//! The global search palette (`Ctrl+K`): one field that finds items, mobs, characters and quests; arrow keys move, `Enter`
//! opens, `Esc` closes. The matching is `crate::catalog::query::global_search`.

use eframe::egui::{self, Align2, CornerRadius, Rect, RichText, Sense, Vec2};

use hyunasf_tools::management::players::CharacterSummary;

use super::asset_service::{AssetService, IconState};
use super::theme::{self, Palette, spacing, text_size};
use super::widgets::{self, Interaction};
use crate::catalog::labels::{item_type_label, mob_type_label};
use crate::catalog::loader::Catalog;
use crate::catalog::players::player_caption;
use crate::catalog::query::{SearchHit, global_search};
use crate::catalog::quests::QuestOverview;

/// Results shown per kind.
const HITS_PER_KIND: usize = 6;

#[derive(Default)]
pub struct SearchPalette {
    pub open: bool,
    text: String,
    /// What `hits` was computed for.
    searched_text: String,
    hits: Vec<SearchHit>,
    selected: usize,
    focus_requested: bool,
}

impl SearchPalette {
    pub fn open(&mut self) {
        self.open = true;
        self.text.clear();
        self.hits.clear();
        self.searched_text.clear();
        self.selected = 0;
        self.focus_requested = false;
    }

    /// Draws the palette while it is open; returns the hit the user chose.
    pub fn show(&mut self, ctx: &egui::Context, catalog: Option<&Catalog>, quests: Option<&QuestOverview>, characters: &[CharacterSummary], assets: &mut AssetService) -> Option<SearchHit> {
        if !self.open {
            return None;
        }
        let palette = Palette::for_mode(ctx.theme() == egui::Theme::Dark);
        if self.text != self.searched_text {
            let quest_names: Vec<&str> = quests.map(|overview| overview.quests.iter().map(|quest| quest.name.as_str()).collect()).unwrap_or_default();
            self.hits = catalog.map(|catalog| global_search(&catalog.items, &catalog.mobs, &quest_names, characters, &self.text, HITS_PER_KIND)).unwrap_or_default();
            self.searched_text = self.text.clone();
            self.selected = 0;
        }
        // The list is moved with the arrow keys while the text field keeps the focus.
        let (up, down, enter) = ctx.input_mut(|input| (input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp), input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown), input.consume_key(egui::Modifiers::NONE, egui::Key::Enter)));
        if !self.hits.is_empty() {
            if down {
                self.selected = (self.selected + 1) % self.hits.len();
            }
            if up {
                self.selected = (self.selected + self.hits.len() - 1) % self.hits.len();
            }
        }
        let mut chosen = (enter && !self.hits.is_empty()).then(|| self.hits[self.selected].clone());

        let screen = ctx.content_rect();
        let size = egui::vec2(640.0_f32.min(screen.width() - 80.0), 520.0_f32.min(screen.height() - 160.0));
        let keep_open = widgets::modal(ctx, "search_palette", "Her yerde ara", size, |ui| {
            let response = widgets::search_field(ui, &mut self.text, "Eşya, canavar, oyuncu ya da görev adı; numara da olur…", ui.available_width());
            if !self.focus_requested {
                response.request_focus();
                self.focus_requested = true;
            }
            ui.add_space(spacing::SMALL);
            if self.text.trim().is_empty() {
                widgets::empty_state(ui, "Aramaya başla", "↑ ↓ ile gez, Enter ile aç, Esc ile kapat.");
                return;
            }
            if self.hits.is_empty() {
                widgets::empty_state(ui, "Sonuç yok", "Başka bir ad ya da numara dene. Arama bütün dillerde yapılır.");
                return;
            }
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (position, hit) in self.hits.iter().enumerate() {
                    let (title, caption, kind) = match hit {
                        SearchHit::Item(vnum) => catalog.and_then(|catalog| catalog.item(*vnum)).map(|item| (item.name.clone(), format!("{} · #{vnum}", item_type_label(&item.item_type)), "Eşya")).unwrap_or_default(),
                        SearchHit::Mob(vnum) => catalog.and_then(|catalog| catalog.mob(*vnum)).map(|mob| (mob.name.clone(), format!("{} · Seviye {} · #{vnum}", mob_type_label(&mob.mob_type), mob.level), "Canavar")).unwrap_or_default(),
                        SearchHit::Player(id) => characters.iter().find(|character| character.id == *id).map(|character| (character.name.clone(), player_caption(character), "Oyuncu")).unwrap_or_default(),
                        SearchHit::Quest(name) => (name.clone(), "Görev".to_string(), "Görev"),
                    };
                    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width() - spacing::MEDIUM, 48.0), Sense::click());
                    let interaction = Interaction::of(ui, &response);
                    let is_selected = position == self.selected;
                    if is_selected || interaction.hover > 0.0 {
                        ui.painter().rect_filled(interaction.pressed_rect(rect), CornerRadius::ZERO, if is_selected { palette.selected } else { interaction.blend(palette.surface, palette.surface_raised, palette.surface_pressed) });
                    }
                    let well = Rect::from_center_size(egui::pos2(rect.left() + 26.0, rect.center().y), Vec2::splat(36.0));
                    widgets::paint_well(ui, well);
                    match hit {
                        SearchHit::Item(vnum) => {
                            if let IconState::Ready(texture) = assets.item_icon(*vnum) {
                                let scale = (30.0 / texture.size_vec2().x).min(30.0 / texture.size_vec2().y).min(1.0);
                                ui.painter().image(texture.id(), Rect::from_center_size(well.center(), texture.size_vec2() * scale), Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                            }
                        }
                        SearchHit::Mob(_) => super::icons::paint(ui.painter(), well.shrink(8.0), super::icons::Icon::Mobs, palette.danger),
                        SearchHit::Player(_) => super::icons::paint(ui.painter(), well.shrink(8.0), super::icons::Icon::Players, palette.accent),
                        SearchHit::Quest(_) => super::icons::paint(ui.painter(), well.shrink(8.0), super::icons::Icon::Quests, palette.accent),
                    }
                    ui.painter().text(egui::pos2(well.right() + 12.0, rect.top() + 14.0), Align2::LEFT_CENTER, &title, theme::medium(text_size::BODY), palette.text);
                    ui.painter().text(egui::pos2(well.right() + 12.0, rect.top() + 34.0), Align2::LEFT_CENTER, &caption, theme::regular(text_size::SMALL), palette.text_muted);
                    ui.painter().text(egui::pos2(rect.right() - 12.0, rect.center().y), Align2::RIGHT_CENTER, kind, theme::regular(text_size::TINY), palette.text_faint);
                    if is_selected && (up || down) {
                        ui.scroll_to_rect(rect, None);
                    }
                    if interaction.finish(response).clicked() {
                        chosen = Some(hit.clone());
                    }
                }
            });
            ui.label(RichText::new("↑ ↓ gez  ·  Enter aç  ·  Esc kapat").font(theme::regular(text_size::TINY)).color(palette.text_faint));
        });
        if !keep_open || chosen.is_some() {
            self.open = false;
        }
        chosen
    }
}
