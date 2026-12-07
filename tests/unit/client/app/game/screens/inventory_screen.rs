//! Unit tests of `src/client/app/src/game/screens/inventory_screen.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::interface_texts::InterfaceTexts;
use hyunasf_ui::{ContentMeasurer, InterfaceSurface};

use super::*;
use crate::interface_theme::ThemeLibrary;

/// Sizes for texts and pictures without a renderer: enough for parts to get places.
struct RoughSizes;

impl ContentMeasurer for RoughSizes {
    fn text_size(&self, text: &str, size_pixels: f32) -> [f32; 2] {
        [text.chars().count() as f32 * size_pixels * 0.5, size_pixels]
    }

    fn picture_size(&self, _path: &str) -> Option<[f32; 2]> {
        Some([32.0, 32.0])
    }
}

const SURFACE: InterfaceSurface = InterfaceSurface { viewport_size: [1280.0, 800.0], scale: 1.0 };

/// The inventory of the repository's classic theme, shown and laid out.
fn classic_inventory() -> (InterfaceHost, InventoryScreen) {
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory("classic"), InterfaceTexts::default());
    let inventory = InventoryScreen::open(&mut host).unwrap();
    inventory.toggle(&mut host);
    (host, inventory)
}

fn item(cell: u16, name: &str, count: u16) -> InventoryItem {
    InventoryItem { cell, vnum: u32::from(cell) + 1000, icon_path: format!("icon/{name}.tga"), height_cells: 1, count, tooltip: TooltipLine::lines_of(name), effect_on_items: EffectOnItems::None, is_switched_on: false }
}

fn address(host: &InterfaceHost, inventory: &InventoryScreen, id: &str, cell: usize) -> CellAddress {
    CellAddress { screen: inventory.handle, slots: host.desktop.view(inventory.handle).unwrap().structure().find(id).unwrap(), cell }
}

/// What lies on `cell` of the part `id`: (icon, count text).
fn shown(host: &mut InterfaceHost, inventory: &InventoryScreen, id: &str, cell: usize) -> Option<(String, Option<String>)> {
    host.desktop.layout(SURFACE, &RoughSizes);
    let view = host.desktop.view(inventory.handle).unwrap();
    view.item_at((view.structure().find(id).unwrap(), cell)).map(|slot_item| (slot_item.icon.clone(), slot_item.count_text.clone()))
}

fn click(host: &mut InterfaceHost, inventory: &mut InventoryScreen, button_id: &str) {
    let button = host.desktop.view(inventory.handle).unwrap().structure().find(button_id).unwrap();
    assert_eq!(inventory.handle_event(host, &InterfaceEvent::ButtonClicked { screen: inventory.handle, button }), None);
}

#[test]
fn carried_items_lie_on_their_page_of_the_bag_and_worn_ones_in_their_slots() {
    let (mut host, mut inventory) = classic_inventory();
    let sword_cell = FIRST_WORN_CELL + WEAR_WEAPON as u16;
    inventory.set_items(&mut host, vec![item(3, "potion", 20), item(BAG_PAGE_CELL_COUNT + 3, "stone", 1), item(sword_cell, "sword", 1)]);
    assert_eq!(shown(&mut host, &inventory, BAG_ID, 3), Some(("icon/potion.tga".to_owned(), Some("20".to_owned()))));
    assert_eq!(shown(&mut host, &inventory, "weapon", 0), Some(("icon/sword.tga".to_owned(), None)));
    assert_eq!(shown(&mut host, &inventory, "head", 0), None);
    click(&mut host, &mut inventory, BAG_PAGE_BUTTON_IDS[1]);
    assert_eq!(shown(&mut host, &inventory, BAG_ID, 3), Some(("icon/stone.tga".to_owned(), None)), "a single item shows no number");
    assert_eq!(shown(&mut host, &inventory, "weapon", 0).map(|(icon, _)| icon).as_deref(), Some("icon/sword.tga"));
    // Another theme's look, read anew, gets the same items on the same page.
    host.reload_theme().unwrap();
    inventory.refresh(&mut host);
    assert_eq!(shown(&mut host, &inventory, BAG_ID, 3).map(|(icon, _)| icon).as_deref(), Some("icon/stone.tga"));
    inventory.set_items(&mut host, Vec::new());
    assert_eq!(shown(&mut host, &inventory, "weapon", 0), None);
}

#[test]
fn what_the_user_does_with_an_item_names_cells_of_the_inventory_window() {
    let (mut host, mut inventory) = classic_inventory();
    let sword_cell = FIRST_WORN_CELL + WEAR_WEAPON as u16;
    click(&mut host, &mut inventory, BAG_PAGE_BUTTON_IDS[2]);
    let page_start = 2 * BAG_PAGE_CELL_COUNT;
    let at = |id: &str, cell: usize| address(&host, &inventory, id, cell);
    let (bag_item, other_bag_cell, weapon, head) = (at(BAG_ID, 7), at(BAG_ID, 44), at("weapon", 0), at("head", 0));
    let mut act = |event: InterfaceEvent| inventory.handle_event(&mut host, &event);
    let asked = |action: InventoryAction| Some(InventoryRequest::Act(action));
    assert_eq!(act(InterfaceEvent::ItemUsed(bag_item)), asked(InventoryAction::UseItem { cell: page_start + 7 }));
    assert_eq!(act(InterfaceEvent::ItemUsed(weapon)), asked(InventoryAction::UseItem { cell: sword_cell }));
    assert_eq!(act(InterfaceEvent::ItemMoved { from: bag_item, to: other_bag_cell, count: None }), asked(InventoryAction::MoveItem { from: page_start + 7, to: page_start + 44, count: 0 }));
    assert_eq!(act(InterfaceEvent::ItemMoved { from: bag_item, to: weapon, count: None }), asked(InventoryAction::UseItem { cell: page_start + 7 }), "put on a worn slot, an item is worn");
    assert_eq!(act(InterfaceEvent::ItemMoved { from: weapon, to: bag_item, count: None }), asked(InventoryAction::MoveItem { from: sword_cell, to: page_start + 7, count: 0 }));
    assert_eq!(act(InterfaceEvent::ItemMoved { from: weapon, to: head, count: None }), None);
    assert_eq!(act(InterfaceEvent::ItemDroppedOutside { from: bag_item, count: None }), Some(InventoryRequest::ConfirmDrop { cell: page_start + 7, count: None }), "nothing is thrown away before the user has confirmed it");
    assert_eq!(act(InterfaceEvent::ItemDroppedOutside { from: weapon, count: None }), Some(InventoryRequest::RefuseWornDrop));
    assert_eq!(act(InterfaceEvent::ItemUsed(CellAddress { cell: 45, ..bag_item })), None, "the bag has no such cell");
}

#[test]
fn a_part_of_a_stack_is_asked_for_carried_and_put_down() {
    let (mut host, mut inventory) = classic_inventory();
    let sword_cell = FIRST_WORN_CELL + WEAR_WEAPON as u16;
    inventory.set_items(&mut host, vec![item(3, "potion", 20), item(4, "stone", 1), item(9, "herb", 5), item(sword_cell, "sword", 1)]);
    host.desktop.layout(SURFACE, &RoughSizes);
    let at = |id: &str, cell: usize| address(&host, &inventory, id, cell);
    let (potions, stone, herbs, empty, weapon) = (at(BAG_ID, 3), at(BAG_ID, 4), at(BAG_ID, 9), at(BAG_ID, 20), at("weapon", 0));
    let mut act = |event: InterfaceEvent| inventory.handle_event(&mut host, &event);
    // Only a carried stack of more than one can be parted.
    assert_eq!(act(InterfaceEvent::ItemSplitRequested(potions)), Some(InventoryRequest::AskStackPart { address: potions, cell: 3 }));
    assert_eq!(act(InterfaceEvent::ItemSplitRequested(stone)), None);
    assert_eq!(act(InterfaceEvent::ItemSplitRequested(empty)), None);
    assert_eq!(act(InterfaceEvent::ItemSplitRequested(weapon)), None);
    // The part goes to an empty cell; onto another item the whole stack goes, as in the old client.
    let moved = |to: u16, count: u16| Some(InventoryRequest::Act(InventoryAction::MoveItem { from: 3, to, count }));
    assert_eq!(act(InterfaceEvent::ItemMoved { from: potions, to: empty, count: Some(7) }), moved(20, 7));
    assert_eq!(act(InterfaceEvent::ItemMoved { from: potions, to: herbs, count: Some(7) }), moved(9, 0));
    assert_eq!(act(InterfaceEvent::ItemDroppedOutside { from: potions, count: Some(7) }), Some(InventoryRequest::ConfirmDrop { cell: 3, count: Some(7) }));
}

#[test]
fn an_item_that_works_on_items_is_used_on_the_one_it_is_put_down_on() {
    let (mut host, mut inventory) = classic_inventory();
    let sword_cell = FIRST_WORN_CELL + WEAR_WEAPON as u16;
    let with_effect = |cell: u16, name: &str, vnum: u32, effect_on_items: EffectOnItems| InventoryItem { vnum, effect_on_items, ..item(cell, name, 1) };
    let armor = InventoryItem { height_cells: 2, ..item(10, "armor", 1) };
    inventory.set_items(
        &mut host,
        vec![
            with_effect(0, "scroll", 25040, EffectOnItems::Refines),
            with_effect(1, "scroll", 25040, EffectOnItems::Refines),
            with_effect(2, "stone", 28030, EffectOnItems::SetsStone),
            with_effect(3, "remover", 25100, EffectOnItems::RemovesStones),
            with_effect(4, "changer", 71084, EffectOnItems::Applies),
            armor,
            item(sword_cell, "sword", 1),
        ],
    );
    host.desktop.layout(SURFACE, &RoughSizes);
    let at = |id: &str, cell: usize| address(&host, &inventory, id, cell);
    let (scroll, other_scroll, stone, remover, changer, armor_top, armor_lower_half, empty, weapon) = (at(BAG_ID, 0), at(BAG_ID, 1), at(BAG_ID, 2), at(BAG_ID, 3), at(BAG_ID, 4), at(BAG_ID, 10), at(BAG_ID, 15), at(BAG_ID, 30), at("weapon", 0));
    let mut put = |from: CellAddress, to: CellAddress| inventory.handle_event(&mut host, &InterfaceEvent::ItemMoved { from, to, count: None });
    let used_on = |from: u16, to: u16| Some(InventoryRequest::Act(InventoryAction::UseItemOnItem { from, to }));
    // The armor is addressed by its top cell, wherever on it the item is put down.
    assert_eq!(put(scroll, armor_lower_half), used_on(0, 10));
    assert_eq!(put(scroll, weapon), used_on(0, sword_cell), "a worn item can be refined too");
    assert_eq!(put(scroll, other_scroll), Some(InventoryRequest::Act(InventoryAction::MoveItem { from: 0, to: 1, count: 0 })), "a scroll joins its like");
    assert_eq!(put(changer, armor_lower_half), used_on(4, 10));
    // What cannot be undone is asked first.
    assert_eq!(put(stone, armor_lower_half), Some(InventoryRequest::ConfirmUseOnItem { from: 2, to: 10, question: ItemUseQuestionKind::SetStone }));
    assert_eq!(put(remover, armor_lower_half), Some(InventoryRequest::ConfirmUseOnItem { from: 3, to: 10, question: ItemUseQuestionKind::RemoveStones }));
    // Onto an empty cell everything is simply moved; an ordinary item put on another is moved there too.
    assert_eq!(put(stone, empty), Some(InventoryRequest::Act(InventoryAction::MoveItem { from: 2, to: 30, count: 0 })));
    assert_eq!(put(armor_top, scroll), Some(InventoryRequest::Act(InventoryAction::MoveItem { from: 10, to: 0, count: 0 })));
}

#[test]
fn new_items_and_switched_on_ones_stand_out_until_the_pointer_was_on_them() {
    let (mut host, mut inventory) = classic_inventory();
    let marked = |host: &mut InterfaceHost, inventory: &InventoryScreen, cell: usize| {
        host.desktop.layout(SURFACE, &RoughSizes);
        let view = host.desktop.view(inventory.handle).unwrap();
        view.item_at((view.structure().find(BAG_ID).unwrap(), cell)).map(|slot_item| slot_item.is_marked)
    };
    inventory.mark_new_item(&mut host, 3);
    inventory.set_items(&mut host, vec![item(3, "potion", 20), InventoryItem { is_switched_on: true, ..item(4, "auto-potion", 1) }, item(5, "herb", 1)]);
    assert_eq!((marked(&mut host, &inventory, 3), marked(&mut host, &inventory, 4), marked(&mut host, &inventory, 5)), (Some(true), Some(true), Some(false)));
    // Looking at another item changes nothing; looking at the new one makes it an ordinary one.
    let herb = address(&host, &inventory, BAG_ID, 5);
    inventory.pointer_is_on_item(&mut host, Some(herb));
    inventory.pointer_is_on_item(&mut host, None);
    assert_eq!(marked(&mut host, &inventory, 3), Some(true));
    let potion = address(&host, &inventory, BAG_ID, 3);
    inventory.pointer_is_on_item(&mut host, Some(potion));
    assert_eq!((marked(&mut host, &inventory, 3), marked(&mut host, &inventory, 4)), (Some(false), Some(true)), "what is switched on stays marked");
    // A new item that left its cell does not hand its newness to the next one there.
    inventory.mark_new_item(&mut host, 5);
    inventory.set_items(&mut host, vec![item(3, "potion", 20)]);
    inventory.set_items(&mut host, vec![item(3, "potion", 20), item(5, "herb", 1)]);
    assert_eq!(marked(&mut host, &inventory, 5), Some(false));
}
