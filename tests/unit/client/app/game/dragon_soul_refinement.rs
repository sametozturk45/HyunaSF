//! Unit tests of `src/client/app/src/game/dragon_soul_refinement.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::game::dragon_soul::stone_inventory_place;

/// The stone `vnum` in this cell of the stone inventory.
fn stone(cell: u16, vnum: u32) -> RefinementItem {
    RefinementItem { place: stone_inventory_place(cell), vnum, role: AlchemyRole::Stone { stone: DragonStone::from_vnum(vnum).unwrap(), has_time_left: true } }
}

fn material(cell: u16, material: StrengthMaterial) -> RefinementItem {
    RefinementItem { place: ItemPlace { window: 1, cell }, vnum: 100_300, role: AlchemyRole::StrengthMaterial(material) }
}

fn other(cell: u16) -> RefinementItem {
    RefinementItem { place: ItemPlace { window: 1, cell }, vnum: 19, role: AlchemyRole::Other }
}

fn filled(refinement: DragonSoulRefinement, items: &[RefinementItem]) -> StoneRefinement {
    let mut contents = StoneRefinement::new(refinement);
    for item in items {
        assert_eq!(contents.put(*item), Ok(true), "{item:?}");
    }
    contents
}

#[test]
fn a_grade_takes_two_stones_of_a_kind_and_grade() {
    let mut contents = StoneRefinement::new(DragonSoulRefinement::Grade);
    assert_eq!((contents.usable_cell_count(), contents.fee(), contents.complete_cells()), (1, 0, None));
    assert_eq!(contents.put(other(3)), Err(PlacementRefusal::NotAStone));
    assert_eq!(contents.put(material(3, StrengthMaterial::Normal)), Err(PlacementRefusal::NotAStone));
    assert_eq!(contents.put(stone(0, 115_000)), Err(PlacementRefusal::NothingAbove), "the highest grade");
    assert_eq!(contents.put(stone(0, 111_000)), Ok(true));
    assert_eq!((contents.usable_cell_count(), contents.fee(), contents.complete_cells()), (2, 50_000, None));
    assert_eq!(contents.put(stone(0, 111_000)), Ok(false), "the same stone cannot lie there twice");
    assert_eq!(contents.put(stone(1, 121_000)), Err(PlacementRefusal::UnlikeStone), "another kind");
    assert_eq!(contents.put(stone(1, 112_000)), Err(PlacementRefusal::UnlikeStone), "another grade");
    assert_eq!(contents.put(stone(1, 111_340)), Ok(true), "step and strength do not matter");
    assert_eq!(contents.put(stone(2, 111_000)), Ok(false), "no room");
    let cells = contents.complete_cells().unwrap();
    assert_eq!((cells[0], cells[1], cells[2]), (Some(stone_inventory_place(0)), Some(stone_inventory_place(1)), None));
}

#[test]
fn a_step_takes_stones_of_the_same_step() {
    let mut contents = StoneRefinement::new(DragonSoulRefinement::Step);
    assert_eq!(contents.put(stone(0, 110_400)), Err(PlacementRefusal::NothingAbove), "the highest step");
    assert_eq!(contents.put(stone(0, 115_200)), Ok(true), "the highest grade still has steps");
    assert_eq!((contents.usable_cell_count(), contents.fee()), (2, 40_000));
    assert_eq!(contents.put(stone(1, 115_100)), Err(PlacementRefusal::UnlikeStone));
    assert_eq!(contents.put(stone(1, 115_230)), Ok(true));
}

#[test]
fn a_strength_takes_a_material_and_a_stone_in_cells_of_their_own() {
    let mut contents = StoneRefinement::new(DragonSoulRefinement::Strength);
    assert_eq!((contents.usable_cell_count(), contents.fee()), (2, 0));
    assert_eq!(contents.put(other(3)), Err(PlacementRefusal::NotAMaterial));
    assert_eq!(contents.put(stone(0, 110_020)), Err(PlacementRefusal::StrongestAlready), "a raw, matt stone ends at +2");
    assert_eq!(contents.put(stone(0, 110_010)), Ok(true));
    assert_eq!(contents.item_in(STONE_CELL), Some(stone(0, 110_010)));
    assert_eq!((contents.put(stone(1, 110_000)), contents.complete_cells()), (Ok(false), None));
    for (sort, fee) in [(StrengthMaterial::Normal, 10_000), (StrengthMaterial::Blessed, 20_000), (StrengthMaterial::Holy, 30_000)] {
        assert_eq!(contents.put(material(7, sort)), Ok(true));
        assert_eq!((contents.fee(), contents.complete_cells().map(|cells| cells[MATERIAL_CELL])), (fee, Some(Some(ItemPlace { window: 1, cell: 7 }))));
        assert_eq!(contents.put(material(8, sort)), Ok(false));
        assert!(contents.take_out(MATERIAL_CELL));
    }
    assert_eq!(StoneRefinement::new(DragonSoulRefinement::Strength).put(stone(0, 165_450)), Ok(true), "the best stones go up to +6");
    assert_eq!(StoneRefinement::new(DragonSoulRefinement::Strength).put(stone(0, 165_460)), Err(PlacementRefusal::StrongestAlready));
}

#[test]
fn what_leaves_the_inventory_leaves_the_window() {
    let mut contents = filled(DragonSoulRefinement::Grade, &[stone(0, 110_000), stone(1, 110_000)]);
    assert!(!contents.keep_present(|_, _| true));
    assert!(contents.keep_present(|place, vnum| place.cell == 1 && vnum == 110_000));
    assert_eq!((contents.item_in(0), contents.item_in(1)), (None, Some(stone(1, 110_000))));
    assert_eq!((contents.usable_cell_count(), contents.fee()), (2, 30_000), "the stone that is left still decides");
    // The free cell is filled again.
    assert_eq!(contents.put(stone(5, 110_000)), Ok(true));
    assert_eq!(contents.item_in(0), Some(stone(5, 110_000)));
    assert!(!contents.take_out(9) && contents.take_out(0) && contents.take_out(1) && contents.is_empty());
    assert_eq!(contents.usable_cell_count(), 1);
}

#[test]
fn the_automatic_refining_sends_one_batch_after_the_other() {
    let mut automatic = AutomaticRefinement::default();
    let grade = DragonSoulRefinement::Grade;
    let items = [stone(0, 110_000), stone(1, 110_100), stone(2, 110_000)];
    assert_eq!(automatic.advance(10.0, grade, 0, &items), AutomaticStep::Refine(Box::new(filled(grade, &items[..2]))));
    assert_eq!(automatic.advance(11.0, grade, 0, &items), AutomaticStep::Wait, "the server has not answered yet");
    automatic.was_answered();
    assert_eq!(automatic.advance(10.1, grade, 0, &items), AutomaticStep::Wait, "too soon");
    assert_eq!(automatic.advance(10.3, grade, 0, &items[1..]), AutomaticStep::Refine(Box::new(filled(grade, &items[1..]))));
    automatic.was_answered();
    assert_eq!(automatic.advance(12.0, grade, 0, &items[2..]), AutomaticStep::Stop { text_key: None }, "one stone is no batch");
}

#[test]
fn the_automatic_refining_picks_stones_that_go_together_and_knows_when_to_stop() {
    let step = DragonSoulRefinement::Step;
    let items = [stone(0, 110_400), stone(1, 110_000), stone(2, 110_100), stone(3, 110_110), stone(4, 110_000)];
    assert_eq!(AutomaticRefinement::default().advance(0.0, step, 0, &items), AutomaticStep::Refine(Box::new(filled(step, &[items[1], items[4]]))));
    assert_eq!(AutomaticRefinement::default().advance(0.0, step, 3, &items), AutomaticStep::Stop { text_key: Some("SIMYA_REFINE_UYARI") }, "dear stones are refined by hand");
    assert_eq!(AutomaticRefinement::default().advance(0.0, DragonSoulRefinement::Strength, 0, &items), AutomaticStep::Stop { text_key: None });
    let mut unanswered = AutomaticRefinement::default();
    unanswered.advance(0.0, step, 0, &items);
    assert_eq!(unanswered.advance(5.1, step, 0, &items), AutomaticStep::Stop { text_key: None }, "nobody answers");
}
