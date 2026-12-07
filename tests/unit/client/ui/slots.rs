//! Unit tests of `src/client/ui/src/slots.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::structure::Structure;
use crate::stylesheet::StyleSheet;

fn grid_style(declarations: &str) -> SlotGridStyle {
    let structure = Structure::parse("slots#bag").unwrap();
    let styles = StyleSheet::parse(&format!("#bag {{ {declarations} }}")).unwrap().computed_styles(&structure, &[]);
    SlotGridStyle::from_style(&styles[0])
}

#[test]
fn cells_are_found_by_number_and_by_point() {
    let style = grid_style("columns: 5; rows: 9; cell-size: 32; gap: 2 4;");
    assert_eq!(style.content_size(), Some([5.0 * 32.0 + 4.0 * 4.0, 9.0 * 32.0 + 8.0 * 2.0]));
    let grid = style.resolve(LayoutRectangle { left: 100.0, top: 50.0, width: 0.0, height: 0.0 }, 2.0);
    assert_eq!(grid.cell_rectangle(6), Some(LayoutRectangle { left: 100.0 + 72.0, top: 50.0 + 68.0, width: 64.0, height: 64.0 }));
    assert_eq!(grid.item_rectangle(6, 3).unwrap().height, 3.0 * 64.0 + 2.0 * 4.0);
    assert_eq!(grid.cell_rectangle(45), None);
    assert_eq!(grid.cell_at([100.0 + 72.0 + 1.0, 50.0 + 68.0 + 63.0]), Some(6));
    assert_eq!(grid.cell_at([100.0 + 66.0, 50.0 + 10.0]), None, "between two columns");
    assert_eq!(grid.cell_at([99.0, 60.0]), None);
    assert_eq!(grid.cell_at([100.0 + 5.0 * 72.0, 60.0]), None);
}

#[test]
fn cells_without_a_size_share_the_rectangle() {
    let single = grid_style("left: 3;").resolve(LayoutRectangle { left: 10.0, top: 20.0, width: 32.0, height: 96.0 }, 1.0);
    assert_eq!((single.cell_count(), single.cell_rectangle(0)), (1, Some(LayoutRectangle { left: 10.0, top: 20.0, width: 32.0, height: 96.0 })));
    assert_eq!(single.cell_at([20.0, 100.0]), Some(0));
    let shared = grid_style("columns: 2; rows: 2;").resolve(LayoutRectangle { left: 0.0, top: 0.0, width: 100.0, height: 60.0 }, 1.0);
    assert_eq!(shared.cell_rectangle(3), Some(LayoutRectangle { left: 50.0, top: 30.0, width: 50.0, height: 30.0 }));
}

#[test]
fn a_high_item_covers_the_cells_below_its_own() {
    let items = [SlotItem { height_cells: 3, ..SlotItem::new(1, "sword.tga") }, SlotItem::new(4, "potion.tga")];
    let icon_at = |cell: usize| item_covering(&items, cell, 5).map(|item| item.icon.as_str());
    assert_eq!([icon_at(1), icon_at(6), icon_at(11), icon_at(16), icon_at(2), icon_at(4), icon_at(9)], [Some("sword.tga"), Some("sword.tga"), Some("sword.tga"), None, None, Some("potion.tga"), None]);
}
