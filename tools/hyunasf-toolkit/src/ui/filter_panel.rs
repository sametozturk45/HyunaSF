//! The filter panels of the gallery pages: a side panel of titled, collapsible sections with range sliders,
//! checkboxes, a checkbox tree and yes / no selectors. It only edits the pure filter state of
//! [`crate::catalog::filters`]; the pages recompute their results when that state changes.

use std::collections::BTreeSet;

use eframe::egui::{self, RichText};

use super::icons::Icon;
use super::theme::{self, Palette, spacing, text_size};
use super::widgets::{self, CheckState, SliderScale};
use crate::catalog::filters::{CharacterClass, FilterOption, ItemCategory, ItemFacets, ItemFilters, MobFacets, MobFilters, NumberRange, TriState};
use crate::catalog::labels::grouped_number;
use crate::catalog::query::fold_for_search;
use crate::catalog::relations::{map_label, yang_text};

/// Width of the panel next to a gallery.
pub const PANEL_WIDTH: f32 = 308.0;
/// Below this page width the panel opens as a window over the gallery instead of beside it.
pub const SIDE_BY_SIDE_MINIMUM_WIDTH: f32 = 980.0;
/// Lists longer than this get a search box.
const SEARCHABLE_LIST_LENGTH: usize = 10;

/// View state of the item panel that is not a filter.
#[derive(Default)]
pub struct ItemPanelState {
    category_search: String,
    expanded_categories: BTreeSet<ItemCategory>,
}

/// View state of the mob panel that is not a filter.
#[derive(Default)]
pub struct MobPanelState {
    map_search: String,
}

/// Where a page draws its gallery after [`show_panel`].
pub struct PanelOutcome {
    /// False when the user closed the window form of the panel.
    pub still_open: bool,
    /// The area left for the gallery when the panel sits beside it; `None` when the panel is a window over the page
    /// (the gallery then keeps the whole width).
    pub content_rect: Option<egui::Rect>,
}

/// Draws `add_sections` as the filter panel of a page: beside the gallery when there is room, otherwise as a window
/// over it.
///
/// Beside the gallery, the remaining page area is split explicitly: the panel gets a fixed column on the left and the
/// gallery gets the rectangle to its right ([`PanelOutcome::content_rect`]), so the two can never overlap whatever the
/// window width is.
pub fn show_panel(ui: &mut egui::Ui, id_salt: &str, add_sections: impl FnOnce(&mut egui::Ui)) -> PanelOutcome {
    let palette = Palette::of(ui);
    let scrolling_sections = |ui: &mut egui::Ui| {
        egui::ScrollArea::vertical().id_salt((id_salt, "scroll")).auto_shrink(false).show(ui, |ui| {
            ui.set_width(ui.available_width() - spacing::MEDIUM);
            ui.spacing_mut().item_spacing.y = 2.0;
            add_sections(ui);
            ui.add_space(spacing::HUGE);
        });
    };
    if ui.available_width() < SIDE_BY_SIDE_MINIMUM_WIDTH {
        let screen = ui.ctx().content_rect();
        let still_open = widgets::modal(ui.ctx(), id_salt, "Filtreler", egui::vec2(PANEL_WIDTH + 20.0, screen.height() - 160.0), scrolling_sections);
        return PanelOutcome { still_open, content_rect: None };
    }

    let available = ui.available_rect_before_wrap();
    let panel_rect = egui::Rect::from_min_size(available.min, egui::vec2(PANEL_WIDTH, available.height() - spacing::LARGE));
    let content_rect = egui::Rect::from_min_max(egui::pos2(panel_rect.right() + spacing::LARGE, available.top()), available.max);

    let frame = widgets::card_frame(&palette).inner_margin(egui::Margin { left: 14, right: 4, top: 12, bottom: 0 });
    // No clip to `panel_rect`: the card's shadow and border reach a little past it into the gap; the sections clip
    // themselves inside their scroll area.
    ui.scope_builder(egui::UiBuilder::new().max_rect(panel_rect).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
        frame.show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.horizontal(|ui| {
                let icon_rect = ui.allocate_exact_size(egui::Vec2::splat(18.0), egui::Sense::hover()).0;
                super::icons::paint(ui.painter(), icon_rect, Icon::Filter, palette.text_muted);
                ui.label(RichText::new("Filtreler").font(theme::semibold(text_size::SECTION_TITLE - 2.0)).color(palette.text));
            });
            ui.add_space(spacing::SMALL);
            scrolling_sections(ui);
        });
    });
    PanelOutcome { still_open: true, content_rect: Some(content_rect) }
}

/// Runs `add_content` inside `content_rect` (from [`show_panel`]) or, without one, in the rest of the page, and moves
/// the page cursor past the whole area.
pub fn in_content_area<R>(ui: &mut egui::Ui, content_rect: Option<egui::Rect>, add_content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let available = ui.available_rect_before_wrap();
    let rect = content_rect.unwrap_or(available);
    // `max_rect` keeps the content inside the area; its scroll area clips the cards, so card shadows are not cut here.
    let inner = ui.scope_builder(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)), add_content);
    ui.advance_cursor_after_rect(available);
    inner.inner
}

/// A range slider that stores `None` while the range covers everything.
fn range_filter(ui: &mut egui::Ui, id_salt: &str, bounds: NumberRange, range: &mut Option<NumberRange>, scale: SliderScale, format: impl Fn(i64) -> String) {
    if bounds.1 <= bounds.0 {
        ui.label(RichText::new("Veride bu değer yok.").font(theme::regular(text_size::SMALL)).color(Palette::of(ui).text_faint));
        return;
    }
    let mut value = range.map_or(bounds, |(low, high)| (low.clamp(bounds.0, bounds.1), high.clamp(bounds.0, bounds.1)));
    if widgets::range_slider(ui, id_salt, bounds, &mut value, scale, format) {
        *range = (value != bounds).then_some(value);
    }
}

fn tri_state_row(ui: &mut egui::Ui, label: &str, state: &mut TriState, hint: &str) {
    let palette = Palette::of(ui);
    ui.add_space(spacing::TINY);
    let response = ui.label(RichText::new(label).font(theme::regular(text_size::SMALL)).color(if state.is_set() { palette.text } else { palette.text_muted }));
    if !hint.is_empty() {
        response.on_hover_text(hint);
    }
    let mut selected = TriState::ALL.iter().position(|choice| choice == state).unwrap_or(0);
    let labels: Vec<&str> = TriState::ALL.iter().map(|choice| choice.label()).collect();
    if widgets::segmented(ui, &labels, &mut selected) {
        *state = TriState::ALL[selected];
    }
    ui.add_space(spacing::TINY);
}

/// A list of checkboxes over a set of string values, with a "Tümü" header and a search box for long lists.
fn checkbox_list(ui: &mut egui::Ui, options: &[FilterOption<String>], chosen: &mut BTreeSet<String>, search: Option<&mut String>) {
    let palette = Palette::of(ui);
    let header_state = if chosen.is_empty() { CheckState::Off } else if options.iter().all(|option| chosen.contains(&option.value)) { CheckState::On } else { CheckState::Mixed };
    if widgets::checkbox(ui, header_state, "Tümü", None).on_hover_text("Hiçbiri seçili değilken filtre uygulanmaz.").clicked() {
        if header_state == CheckState::Off {
            chosen.extend(options.iter().map(|option| option.value.clone()));
        } else {
            chosen.clear();
        }
    }
    let wanted = match search {
        Some(text) if options.len() > SEARCHABLE_LIST_LENGTH => {
            ui.add(egui::TextEdit::singleline(text).hint_text(widgets::placeholder(ui, "Listede ara…", theme::regular(text_size::SMALL))).desired_width(f32::INFINITY).font(theme::regular(text_size::SMALL)));
            fold_for_search(text.trim())
        }
        _ => String::new(),
    };
    let mut shown = 0;
    for option in options {
        if !wanted.is_empty() && !fold_for_search(&option.label).contains(&wanted) && !fold_for_search(&option.value).contains(&wanted) {
            continue;
        }
        shown += 1;
        let is_chosen = chosen.contains(&option.value);
        if widgets::checkbox(ui, if is_chosen { CheckState::On } else { CheckState::Off }, &option.label, Some(option.count)).clicked() {
            if is_chosen {
                chosen.remove(&option.value);
            } else {
                chosen.insert(option.value.clone());
            }
        }
    }
    if shown == 0 {
        ui.label(RichText::new("Eşleşen seçenek yok.").font(theme::regular(text_size::SMALL)).color(palette.text_faint));
    }
}

/// The category tree: categories with their sub types one level below.
fn category_tree(ui: &mut egui::Ui, filters: &mut ItemFilters, facets: &ItemFacets, state: &mut ItemPanelState) {
    let palette = Palette::of(ui);
    ui.add(egui::TextEdit::singleline(&mut state.category_search).hint_text(widgets::placeholder(ui, "Türlerde ara…", theme::regular(text_size::SMALL))).desired_width(f32::INFINITY).font(theme::regular(text_size::SMALL)));
    let wanted = fold_for_search(state.category_search.trim());
    let mut shown = 0;
    for option in &facets.categories {
        let category = option.category;
        let category_matches = wanted.is_empty() || fold_for_search(category.label()).contains(&wanted);
        let matching_subs: Vec<&FilterOption<String>> = option.sub_categories.iter().filter(|sub| category_matches || fold_for_search(&sub.label).contains(&wanted)).collect();
        if !category_matches && matching_subs.is_empty() {
            continue;
        }
        shown += 1;
        let whole = filters.categories.contains(&category);
        let some = option.sub_categories.iter().any(|sub| filters.sub_categories.contains(&sub.value));
        let expanded = !option.sub_categories.is_empty() && (state.expanded_categories.contains(&category) || !wanted.is_empty() || some);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if option.sub_categories.is_empty() {
                ui.add_space(22.0);
            } else {
                let (rect, response) = ui.allocate_exact_size(egui::vec2(22.0, 30.0), egui::Sense::click());
                let interaction = widgets::Interaction::of(ui, &response);
                super::icons::paint(ui.painter(), egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(11.0)), if expanded { Icon::ChevronDown } else { Icon::ChevronRight }, widgets::lerp_color(palette.text_faint, palette.text, interaction.hover));
                if interaction.finish(response).on_hover_text("Alt türleri göster / gizle").clicked() && !state.expanded_categories.remove(&category) {
                    state.expanded_categories.insert(category);
                }
            }
            let check_state = if whole { CheckState::On } else if some { CheckState::Mixed } else { CheckState::Off };
            if widgets::checkbox(ui, check_state, category.label(), Some(option.count)).clicked() {
                for sub in &option.sub_categories {
                    filters.sub_categories.remove(&sub.value);
                }
                if check_state == CheckState::Off {
                    filters.categories.insert(category);
                } else {
                    filters.categories.remove(&category);
                }
            }
        });
        if expanded {
            for sub in matching_subs {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(44.0);
                    let is_chosen = whole || filters.sub_categories.contains(&sub.value);
                    if widgets::checkbox(ui, if is_chosen { CheckState::On } else { CheckState::Off }, &sub.label, Some(sub.count)).clicked() {
                        if whole {
                            // The whole category was chosen: keep every other sub type instead.
                            filters.categories.remove(&category);
                            filters.sub_categories.extend(option.sub_categories.iter().filter(|other| other.value != sub.value).map(|other| other.value.clone()));
                        } else if is_chosen {
                            filters.sub_categories.remove(&sub.value);
                        } else {
                            filters.sub_categories.insert(sub.value.clone());
                        }
                    }
                });
            }
        }
    }
    if shown == 0 {
        ui.label(RichText::new("Eşleşen tür yok.").font(theme::regular(text_size::SMALL)).color(palette.text_faint));
    }
}

/// The sections of the item filter panel. `relations_loaded` tells whether the relation filters can work yet.
pub fn item_sections(ui: &mut egui::Ui, filters: &mut ItemFilters, facets: &ItemFacets, state: &mut ItemPanelState, relations_loaded: bool) {
    let palette = Palette::of(ui);
    widgets::filter_section(ui, "item_class", "Karakter sınıfı", !filters.classes.is_empty(), true, |ui| {
        let header_state = match filters.classes.len() {
            0 => CheckState::Off,
            count if count == CharacterClass::ALL.len() => CheckState::On,
            _ => CheckState::Mixed,
        };
        if widgets::checkbox(ui, header_state, "Tümü", None).on_hover_text("Seçilen sınıflardan en az birinin kullanabildiği ekipmanlar listelenir. Hiçbiri seçili değilken filtre uygulanmaz.").clicked() {
            if header_state == CheckState::Off {
                filters.classes.extend(CharacterClass::ALL);
            } else {
                filters.classes.clear();
            }
        }
        for (class, count) in &facets.class_counts {
            let is_chosen = filters.classes.contains(class);
            if widgets::checkbox(ui, if is_chosen { CheckState::On } else { CheckState::Off }, class.label(), Some(*count)).clicked() && !filters.classes.remove(class) {
                filters.classes.insert(*class);
            }
        }
    });

    widgets::filter_section(ui, "item_level", "Gereken seviye", filters.level.is_some(), true, |ui| {
        range_filter(ui, "item_level_range", (0, facets.highest_level), &mut filters.level, SliderScale::Linear, |level| level.to_string());
    });
    widgets::filter_section(ui, "item_shop_price", "Dükkan fiyatı", filters.shop_price.is_some(), true, |ui| {
        ui.label(RichText::new("NPC dükkanından alırken ödenen").font(theme::regular(text_size::TINY)).color(palette.text_faint));
        range_filter(ui, "item_shop_price_range", (0, facets.highest_shop_price), &mut filters.shop_price, SliderScale::Cubic, yang_text);
    });
    widgets::filter_section(ui, "item_category", "Tür", !filters.categories.is_empty() || !filters.sub_categories.is_empty(), true, |ui| category_tree(ui, filters, facets, state));

    widgets::filter_section(ui, "item_sell_price", "Satış değeri", filters.sell_price.is_some(), false, |ui| {
        ui.label(RichText::new("NPC'ye satınca alınan").font(theme::regular(text_size::TINY)).color(palette.text_faint));
        range_filter(ui, "item_sell_price_range", (0, facets.highest_sell_price), &mut filters.sell_price, SliderScale::Cubic, yang_text);
    });

    let any_property = [filters.quest_item, filters.droppable, filters.from_chest, filters.craftable, filters.sellable, filters.tradable, filters.upgradable].iter().any(|state| state.is_set());
    widgets::filter_section(ui, "item_properties", "Özellikler", any_property, true, |ui| {
        if !relations_loaded {
            widgets::notice(ui, widgets::Tone::Neutral, "Düşme, sandık ve üretim bilgileri yükleniyor…");
        }
        tri_state_row(ui, "Görev eşyası", &mut filters.quest_item, "Türü görev eşyası olan ya da bir görevin verdiği / istediği eşyalar.");
        tri_state_row(ui, "Canavardan düşebilir", &mut filters.droppable, "En az bir canavarın düşürme listesinde olan eşyalar.");
        tri_state_row(ui, "Sandıktan çıkar", &mut filters.from_chest, "En az bir sandığın içeriğinde olan eşyalar.");
        tri_state_row(ui, "Üretilebilir", &mut filters.craftable, "Bir üretim tarifinin (cube) ürünü olan eşyalar.");
        tri_state_row(ui, "Satılabilir", &mut filters.sellable, "NPC'ye satılabilen eşyalar.");
        tri_state_row(ui, "Takas edilebilir", &mut filters.tradable, "Başka oyuncuya verilebilen eşyalar.");
        tri_state_row(ui, "Yükseltilebilir", &mut filters.upgradable, "Bir üst seviyesi olan eşyalar.");
    });
}

/// The sections of the mob filter panel. `maps` lists the spawn maps with their mob counts (empty until loaded).
pub fn mob_sections(ui: &mut egui::Ui, filters: &mut MobFilters, facets: &MobFacets, maps: &[FilterOption<String>], state: &mut MobPanelState) {
    widgets::filter_section(ui, "mob_type", "Tür", !filters.types.is_empty(), true, |ui| checkbox_list(ui, &facets.types, &mut filters.types, None));
    widgets::filter_section(ui, "mob_rank", "Güç sınıfı", !filters.ranks.is_empty() || filters.boss.is_set(), true, |ui| {
        checkbox_list(ui, &facets.ranks, &mut filters.ranks, None);
        tri_state_row(ui, "Boss", &mut filters.boss, "Patron ve kral sınıfındaki canavarlar.");
    });
    widgets::filter_section(ui, "mob_level", "Seviye", filters.level.is_some(), true, |ui| {
        range_filter(ui, "mob_level_range", (0, facets.highest_level), &mut filters.level, SliderScale::Linear, |level| level.to_string());
    });
    widgets::filter_section(ui, "mob_health", "Can (HP)", filters.health.is_some(), false, |ui| {
        range_filter(ui, "mob_health_range", (0, facets.highest_health), &mut filters.health, SliderScale::Cubic, grouped_number);
    });
    widgets::filter_section(ui, "mob_experience", "Kazandırdığı tecrübe", filters.experience.is_some(), false, |ui| {
        range_filter(ui, "mob_experience_range", (0, facets.highest_experience), &mut filters.experience, SliderScale::Cubic, grouped_number);
    });
    widgets::filter_section(ui, "mob_behaviour", "Davranış", filters.aggressive.is_set(), true, |ui| {
        tri_state_row(ui, "Saldırgan", &mut filters.aggressive, "Oyuncuyu görünce kendiliğinden saldıran canavarlar.");
    });
    widgets::filter_section(ui, "mob_race", "Irk", !filters.races.is_empty(), false, |ui| checkbox_list(ui, &facets.races, &mut filters.races, None));
    widgets::filter_section(ui, "mob_map", "Doğduğu harita", !filters.maps.is_empty(), false, |ui| {
        if maps.is_empty() {
            widgets::notice(ui, widgets::Tone::Neutral, "Harita bilgileri yükleniyor…");
        } else {
            checkbox_list(ui, maps, &mut filters.maps, Some(&mut state.map_search));
        }
    });
}

/// The map options of the mob panel from the relation sets.
pub fn map_options(mobs_by_map: &std::collections::BTreeMap<String, BTreeSet<u32>>) -> Vec<FilterOption<String>> {
    let mut options: Vec<FilterOption<String>> = mobs_by_map.iter().map(|(name, mobs)| FilterOption { value: name.clone(), label: map_label(name), count: mobs.len() }).collect();
    options.sort_by(|left, right| left.label.cmp(&right.label));
    options
}

/// The line above a gallery: result count, the active filters as plain text, and the clear button. Returns true when
/// "Filtreleri temizle" was clicked.
pub fn result_line(ui: &mut egui::Ui, count_text: &str, summary: &[String], can_clear: bool) -> bool {
    let palette = Palette::of(ui);
    let mut clear = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(count_text).font(theme::medium(text_size::SMALL)).color(palette.text_muted));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_enabled_ui(can_clear, |ui| {
                clear = widgets::ghost_button(ui, Some(Icon::Cross), "Filtreleri temizle").clicked();
            });
            if !summary.is_empty() {
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new(format!("·  {}", summary.join("  ·  "))).font(theme::regular(text_size::SMALL)).color(palette.text_faint)).truncate());
                });
            }
        });
    });
    clear
}
