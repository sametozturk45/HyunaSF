//! Items in their cells, as the game's inventory shows them: a sunken cell, the icon over as many rows as the item is
//! high, the count in the corner and the tooltip with centred lines.

use eframe::egui::{self, Align2, Color32, CornerRadius, Rect, Response, RichText, Sense, Stroke, StrokeKind};
use hyunasf_tools::management::item_pages::ItemPage;
use hyunasf_tools::management::items::OwnedItem;

use super::asset_service::AssetService;
use super::pages::items::paint_item_icon;
use super::theme::{self, Palette, text_size};
use super::widgets::{self, Interaction};
use crate::catalog::labels::apply_label;
use crate::catalog::loader::Catalog;

/// Side of one cell on screen.
pub const CELL_SIDE: f32 = 44.0;

pub fn item_name(catalog: Option<&Catalog>, vnum: u32) -> String {
    catalog.and_then(|catalog| catalog.item(vnum)).map_or_else(|| format!("Eşya {vnum}"), |item| item.name.clone())
}

/// "+2.000" style values with the bonus's name: "Maks. HP +2000".
pub fn bonus_line(apply: &str, value: i64) -> String {
    format!("{} {value:+}", apply_label(apply))
}

/// The names of the stones in an item's sockets (sockets of other items hold times and states, not stones).
pub fn stone_names(catalog: Option<&Catalog>, item: &OwnedItem) -> Vec<String> {
    let Some(catalog) = catalog else { return Vec::new() };
    item.possible_stones().filter_map(|vnum| catalog.item(vnum)).filter(|stone| stone.item_type == "ITEM_METIN").map(|stone| stone.name.clone()).collect()
}

fn tooltip(ui: &mut egui::Ui, catalog: Option<&Catalog>, item: &OwnedItem, place: &str) {
    let palette = Palette::of(ui);
    ui.set_max_width(300.0);
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        let line = |ui: &mut egui::Ui, text: String, color: Color32| ui.label(RichText::new(text).font(theme::regular(text_size::SMALL)).color(color));
        ui.label(RichText::new(item_name(catalog, item.vnum)).font(theme::semibold(text_size::BODY)).color(palette.warning));
        line(ui, place.to_string(), palette.text_muted);
        for bonus in &item.random_bonuses {
            line(ui, bonus_line(&bonus.apply, i64::from(bonus.value)), palette.accent);
        }
        for bonus in &item.bonuses {
            line(ui, bonus_line(&bonus.apply, i64::from(bonus.value)), if bonus.value < 0 { palette.danger } else { palette.success });
        }
        for stone in stone_names(catalog, item) {
            line(ui, stone, palette.text);
        }
        line(ui, format!("No. {} · eşya no {}", item.vnum, item.id), palette.text_faint);
    });
}

/// An empty cell.
pub fn paint_cell(ui: &egui::Ui, rect: Rect) {
    widgets::paint_well(ui, rect);
}

/// An item over its cells; the caller painted those. Returns the response for the click.
pub fn show_item(ui: &mut egui::Ui, rect: Rect, item: &OwnedItem, place: &str, selected: bool, catalog: Option<&Catalog>, assets: &mut AssetService) -> Response {
    let palette = Palette::of(ui);
    let response = ui.interact(rect, ui.scope_id().with(("owned_item", item.id)), Sense::click());
    let interaction = Interaction::of(ui, &response);
    let ground = if selected { palette.selected } else { widgets::lerp_color(palette.well, palette.surface_raised, 0.35 + 0.65 * interaction.hover) };
    let border = if selected { palette.ember } else { widgets::lerp_color(palette.border, palette.accent, interaction.hover) };
    ui.painter().rect(rect, CornerRadius::ZERO, ground, Stroke::new(1.0, border), StrokeKind::Inside);
    match catalog.and_then(|catalog| catalog.item(item.vnum)) {
        Some(record) => paint_item_icon(ui, rect.shrink(3.0), record, assets, 1.5),
        None => {
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, "?", theme::semibold(text_size::SECTION_TITLE), palette.warning);
        }
    }
    if item.count > 1 {
        let corner = rect.right_bottom() - egui::vec2(4.0, 2.0);
        let galley = ui.painter().layout_no_wrap(item.count.to_string(), theme::semibold(text_size::TINY), palette.text_bright);
        let text_rect = Rect::from_min_max(corner - galley.size(), corner);
        ui.painter().rect_filled(text_rect.expand2(egui::vec2(2.0, 0.0)), 0.0, palette.well.gamma_multiply(0.85));
        ui.painter().galley(text_rect.min, galley, palette.text_bright);
    }
    interaction.paint_focus_ring(ui, rect);
    interaction.finish(response).on_hover_ui(|ui| tooltip(ui, catalog, item, place))
}

/// How many rows an item covers (1 for one the item table does not know).
fn rows_of(catalog: Option<&Catalog>, vnum: u32) -> u16 {
    catalog.and_then(|catalog| catalog.item(vnum)).map_or(1, |item| item.size.clamp(1, 3) as u16)
}

/// Rows an item can take on `page` from `row` on: its own height, cut at the page's end.
fn visible_rows(page: &ItemPage, row: u16, wanted: u16) -> u16 {
    wanted.min(page.rows - row).max(1)
}

/// One page of cells with the items on it; returns the id of the clicked item.
pub fn show_page(ui: &mut egui::Ui, page: &ItemPage, items: &[OwnedItem], selected: Option<u32>, catalog: Option<&Catalog>, assets: &mut AssetService) -> Option<u32> {
    let size = egui::vec2(f32::from(page.columns), f32::from(page.rows)) * CELL_SIDE;
    let (area, _) = ui.allocate_exact_size(size, Sense::hover());
    let cell_rect = |column: u16, row: u16, rows: u16| Rect::from_min_size(area.min + egui::vec2(f32::from(column), f32::from(row)) * CELL_SIDE, egui::vec2(CELL_SIDE, CELL_SIDE * f32::from(rows))).shrink(1.0);
    for row in 0..page.rows {
        for column in 0..page.columns {
            paint_cell(ui, cell_rect(column, row, 1));
        }
    }
    let mut clicked = None;
    for item in items.iter().filter(|item| page.holds(item)) {
        let (column, row) = page.position(item.cell);
        let rect = cell_rect(column, row, visible_rows(page, row, rows_of(catalog, item.vnum)));
        if show_item(ui, rect, item, &page.label, selected == Some(item.id), catalog, assets).clicked() {
            clicked = Some(item.id);
        }
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyunasf_tools::management::item_pages::bag_pages;

    #[test]
    fn an_item_never_leaves_its_page() {
        let page = &bag_pages()[0];
        assert_eq!((visible_rows(page, 0, 3), visible_rows(page, 7, 3), visible_rows(page, 8, 3)), (3, 2, 1));
    }

    #[test]
    fn unknown_items_keep_their_number() {
        assert_eq!(item_name(None, 42), "Eşya 42");
        assert_eq!(bonus_line("APPLY_MAX_HP", 2000), "Maks. HP +2000");
        assert_eq!(rows_of(None, 42), 1);
    }
}
