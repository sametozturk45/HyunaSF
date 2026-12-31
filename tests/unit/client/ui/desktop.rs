//! Unit tests of `src/client/ui/src/desktop.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::slots::SlotItem;
use crate::paint::PaintContent;
use crate::view::InputRule;
use crate::view::tests::{FixedSizes, SURFACE, view_of};

const STRUCTURE: &str = "window#inventory { panel#board { button#close button#sort { text \"Sort\" } button#locked slots#bag } }";
/// At interface scale 2 the window is at (200, 100) and 352 x 400 physical pixels; the bag starts at (216, 180)
/// with cells of 64.
const STYLE: &str = "* { position: absolute; }\n#inventory { left: 100; top: 50; width: 176; height: 200; }\n#board { left: 0; top: 0; width: 176; height: 200; drag: window; }\n#close { right: 4; top: 4; width: 16; height: 16; }\n#sort { left: 4; top: 4; width: 40; height: 16; }\n#locked { left: 50; top: 4; width: 16; height: 16; }\n#bag { left: 8; top: 40; columns: 5; rows: 2; cell-size: 32; }";

const ON_BOARD: [f32; 2] = [300.0, 160.0];
const ON_SORT: [f32; 2] = [212.0, 112.0];
const ON_CLOSE: [f32; 2] = [530.0, 120.0];
const OUTSIDE: [f32; 2] = [700.0, 500.0];

fn cell_center(cell: usize) -> [f32; 2] {
    [216.0 + (cell % 5) as f32 * 64.0 + 32.0, 180.0 + (cell / 5) as f32 * 64.0 + 32.0]
}

fn inventory_view() -> ScreenView {
    let mut view = view_of(STRUCTURE, STYLE);
    view.set_slot_items("bag", vec![SlotItem { height_cells: 2, ..SlotItem::new(1, "sword.tga") }, SlotItem::new(3, "potion.tga")]);
    view.set_disabled("locked", true);
    view
}

fn desktop_with_inventory() -> (Desktop, ScreenHandle) {
    let mut desktop = Desktop::new();
    let inventory = desktop.open(inventory_view(), ScreenRole::Window);
    desktop.layout(SURFACE, &FixedSizes);
    (desktop, inventory)
}

fn click(desktop: &mut Desktop, button: PointerButton, position: [f32; 2]) -> (bool, bool) {
    desktop.pointer_moved(Some(position));
    (desktop.pointer_button_changed(button, true), desktop.pointer_button_changed(button, false))
}

fn bag_cell(desktop: &Desktop, screen: ScreenHandle, cell: usize) -> CellAddress {
    CellAddress { screen, slots: desktop.view(screen).unwrap().structure().find("bag").unwrap(), cell }
}

#[test]
fn the_world_gets_only_what_misses_every_screen() {
    let (mut desktop, _) = desktop_with_inventory();
    assert!(!desktop.pointer_moved(Some(OUTSIDE)));
    assert_eq!(click(&mut desktop, PointerButton::Primary, OUTSIDE), (false, false));
    assert_eq!(click(&mut desktop, PointerButton::Secondary, OUTSIDE), (false, false));
    assert!(desktop.pointer_moved(Some(ON_BOARD)));
    assert_eq!(click(&mut desktop, PointerButton::Primary, ON_BOARD), (true, true));
    // A press on a screen keeps its release even when that happens over the world.
    desktop.pointer_moved(Some(cell_center(0)));
    assert!(desktop.pointer_button_changed(PointerButton::Primary, true));
    assert!(desktop.pointer_moved(Some(OUTSIDE)));
    assert!(desktop.pointer_button_changed(PointerButton::Primary, false));
    assert!(!desktop.pointer_moved(Some(OUTSIDE)));
    assert!(desktop.take_events().is_empty());
}

#[test]
fn a_button_is_clicked_by_a_press_and_a_release_on_it() {
    let (mut desktop, inventory) = desktop_with_inventory();
    let part = |desktop: &Desktop, id: &str| desktop.view(inventory).unwrap().structure().find(id).unwrap();
    click(&mut desktop, PointerButton::Primary, ON_SORT);
    assert_eq!(desktop.take_events(), [InterfaceEvent::ButtonClicked { screen: inventory, button: part(&desktop, "sort") }]);
    // Released somewhere else: no click. The board does not move either, the press began on a button.
    desktop.pointer_moved(Some(ON_SORT));
    desktop.pointer_button_changed(PointerButton::Primary, true);
    desktop.pointer_moved(Some(ON_BOARD));
    desktop.pointer_button_changed(PointerButton::Primary, false);
    click(&mut desktop, PointerButton::Primary, [200.0 + 104.0, 112.0]);
    assert!(desktop.take_events().is_empty(), "neither the abandoned press nor the disabled button clicks");
    assert_eq!(desktop.view(inventory).unwrap().offset(), [0.0, 0.0]);
}

#[test]
fn the_close_button_and_the_escape_key_hide_a_window() {
    let (mut desktop, inventory) = desktop_with_inventory();
    click(&mut desktop, PointerButton::Primary, ON_CLOSE);
    assert_eq!(desktop.take_events(), [InterfaceEvent::ScreenHidden { screen: inventory }]);
    assert!(!desktop.is_shown(inventory) && !desktop.holds_pointer());
    assert_eq!(click(&mut desktop, PointerButton::Primary, ON_BOARD), (false, false), "a hidden screen is not there");
    assert!(!desktop.escape_pressed());
    desktop.set_shown(inventory, true);
    let bar = desktop.open(view_of("panel#bar", "#bar { position: absolute; left: 0; bottom: 0; width: 100; height: 20; }"), ScreenRole::Fixture);
    assert!(desktop.escape_pressed());
    assert_eq!(desktop.take_events(), [InterfaceEvent::ScreenHidden { screen: inventory }]);
    assert!(!desktop.escape_pressed() && desktop.is_shown(bar), "fixtures stay");
}

#[test]
fn dragging_its_handle_moves_a_window_and_a_press_brings_it_to_the_front() {
    let (mut desktop, inventory) = desktop_with_inventory();
    let second = desktop.open(inventory_view(), ScreenRole::Window);
    desktop.layout(SURFACE, &FixedSizes);
    let order = |desktop: &Desktop| desktop.shown_screens().map(|(handle, _)| handle).collect::<Vec<_>>();
    assert_eq!(order(&desktop), [inventory, second]);
    // Both are at the same place: the press goes to the one on top.
    desktop.pointer_moved(Some(ON_BOARD));
    desktop.pointer_button_changed(PointerButton::Primary, true);
    desktop.pointer_moved(Some([ON_BOARD[0] + 300.0, ON_BOARD[1] + 40.0]));
    desktop.pointer_button_changed(PointerButton::Primary, false);
    assert_eq!(desktop.view(second).unwrap().offset(), [150.0, 20.0], "physical pixels become theme pixels");
    assert_eq!(desktop.view(inventory).unwrap().offset(), [0.0, 0.0]);
    // Where only the first one is now.
    click(&mut desktop, PointerButton::Primary, [205.0, 300.0]);
    assert_eq!(order(&desktop), [second, inventory]);
    desktop.pointer_moved(Some([205.0, 300.0]));
    desktop.pointer_moved(Some([215.0, 300.0]));
    assert_eq!(desktop.view(inventory).unwrap().offset(), [0.0, 0.0], "moving without a press moves nothing");
}

#[test]
fn an_item_is_carried_by_a_click_or_a_drag_and_put_down_on_a_cell() {
    let (mut desktop, inventory) = desktop_with_inventory();
    let cell = |desktop: &Desktop, cell: usize| bag_cell(desktop, inventory, cell);
    // A click on the lower half of the sword picks the sword up; the next click puts it down.
    assert_eq!(click(&mut desktop, PointerButton::Primary, cell_center(6)), (true, true));
    assert_eq!(desktop.carried_item(), Some(&CarriedItem { from: cell(&desktop, 1), icon: "sword.tga".to_owned(), count: None }));
    assert!(desktop.pointer_moved(Some(OUTSIDE)), "a carried item keeps the pointer");
    assert_eq!(click(&mut desktop, PointerButton::Primary, cell_center(4)), (true, true));
    assert_eq!(desktop.take_events(), [InterfaceEvent::ItemMoved { from: cell(&desktop, 1), to: cell(&desktop, 4), count: None }]);
    assert_eq!(desktop.carried_item(), None);
    // A drag carries while the button is down and puts down where it comes up.
    desktop.pointer_moved(Some(cell_center(3)));
    desktop.pointer_button_changed(PointerButton::Primary, true);
    desktop.pointer_moved(Some([cell_center(3)[0] + 2.0, cell_center(3)[1]]));
    assert_eq!(desktop.carried_item(), None, "not far enough to be a drag");
    desktop.pointer_moved(Some(cell_center(9)));
    assert_eq!(desktop.carried_item().map(|carried| carried.icon.as_str()), Some("potion.tga"));
    desktop.pointer_button_changed(PointerButton::Primary, false);
    assert_eq!(desktop.take_events(), [InterfaceEvent::ItemMoved { from: cell(&desktop, 3), to: cell(&desktop, 9), count: None }]);
    // An empty cell picks nothing up.
    click(&mut desktop, PointerButton::Primary, cell_center(0));
    assert_eq!(desktop.carried_item(), None);
}

#[test]
fn a_carried_item_can_be_dropped_on_the_world_or_let_go() {
    let (mut desktop, inventory) = desktop_with_inventory();
    let sword = bag_cell(&desktop, inventory, 1);
    click(&mut desktop, PointerButton::Primary, cell_center(1));
    assert_eq!(click(&mut desktop, PointerButton::Primary, OUTSIDE), (true, true), "the world must not see the drop as a click");
    assert_eq!(desktop.take_events(), [InterfaceEvent::ItemDroppedOutside { from: sword, count: None }]);
    // Put back on itself, on the board, a secondary click, the Escape key: nothing happens.
    click(&mut desktop, PointerButton::Primary, cell_center(1));
    click(&mut desktop, PointerButton::Primary, cell_center(6));
    click(&mut desktop, PointerButton::Primary, cell_center(1));
    click(&mut desktop, PointerButton::Primary, ON_BOARD);
    click(&mut desktop, PointerButton::Primary, cell_center(1));
    click(&mut desktop, PointerButton::Secondary, cell_center(4));
    click(&mut desktop, PointerButton::Primary, cell_center(1));
    assert!(desktop.escape_pressed());
    assert_eq!(desktop.carried_item(), None);
    assert_eq!(desktop.take_events(), Vec::new());
    assert!(desktop.is_shown(inventory), "the Escape key let go of the item, it did not hide the window");
}

#[test]
fn the_logic_can_let_go_of_an_item_in_the_middle_of_a_drag() {
    let (mut desktop, _) = desktop_with_inventory();
    assert!(!desktop.let_go_of_carried_item(), "nothing is carried");
    desktop.pointer_moved(Some(cell_center(3)));
    desktop.pointer_button_changed(PointerButton::Primary, true);
    desktop.pointer_moved(Some(cell_center(9)));
    assert!(desktop.let_go_of_carried_item());
    assert!(desktop.pointer_button_changed(PointerButton::Primary, false), "the release is still the interface's");
    assert_eq!(desktop.carried_item(), None);
    assert_eq!(desktop.take_events(), Vec::new());
}

#[test]
fn a_replaced_screen_keeps_its_handle_place_and_drag_and_lets_go_of_the_pointer() {
    let (mut desktop, inventory) = desktop_with_inventory();
    let second = desktop.open(inventory_view(), ScreenRole::Window);
    desktop.layout(SURFACE, &FixedSizes);
    desktop.view_mut(inventory).unwrap().set_offset([-90.0, 10.0]);
    // The user has just clicked the sort button of the first screen and carries its sword when the theme changes.
    click(&mut desktop, PointerButton::Primary, [ON_SORT[0] - 180.0, ON_SORT[1] + 20.0]);
    click(&mut desktop, PointerButton::Primary, [cell_center(1)[0] - 180.0, cell_center(1)[1] + 20.0]);
    assert_eq!(desktop.carried_item().map(|carried| carried.from.screen), Some(inventory));
    assert_eq!(desktop.events.len(), 1);
    // The other theme has no sort button and a bag elsewhere.
    let other_theme = view_of("window#inventory { slots#bag button#close }", "* { position: absolute; }\n#inventory { left: 100; top: 50; width: 176; height: 200; }\n#bag { left: 0; top: 0; columns: 5; rows: 2; cell-size: 32; }\n#close { left: 0; top: 100; width: 16; height: 16; }\n#close:hover { width: 20; }");
    assert!(desktop.replace_view(inventory, other_theme));
    assert_eq!(desktop.carried_item(), None);
    assert!(desktop.take_events().is_empty(), "the click on the old sort button is forgotten with the button");
    assert!(!desktop.holds_pointer(), "the new parts have no places yet");
    // The pointer has not moved and now rests on the new theme's close button.
    desktop.pointer = Some([20.0 + 10.0, 120.0 + 200.0 + 10.0]);
    desktop.layout(SURFACE, &FixedSizes);
    let view = desktop.view(inventory).unwrap();
    assert_eq!(view.offset(), [-90.0, 10.0]);
    let close = view.structure().find("close").unwrap();
    assert_eq!((view.rectangle(close).left, view.rectangle(close).width), (20.0, 40.0), "dragged as before, hovered without a move");
    assert_eq!(desktop.shown_screens().map(|(handle, _)| handle).collect::<Vec<_>>(), [second, inventory], "still in front, where the press brought it");
    assert!(!desktop.replace_view(ScreenHandle(99), view_of("panel", "")));
}

#[test]
fn a_secondary_click_uses_an_item() {
    let (mut desktop, inventory) = desktop_with_inventory();
    assert_eq!(click(&mut desktop, PointerButton::Secondary, cell_center(6)), (true, true));
    assert_eq!(desktop.take_events(), [InterfaceEvent::ItemUsed(bag_cell(&desktop, inventory, 1))]);
    click(&mut desktop, PointerButton::Secondary, cell_center(0));
    assert!(desktop.take_events().is_empty());
}

#[test]
fn the_overlay_shows_the_carried_item_at_the_pointer() {
    let (mut desktop, _) = desktop_with_inventory();
    assert!(desktop.paint_overlay(&FixedSizes).is_empty());
    click(&mut desktop, PointerButton::Primary, cell_center(3));
    desktop.pointer_moved(Some(OUTSIDE));
    let overlay = desktop.paint_overlay(&FixedSizes);
    assert_eq!(overlay.len(), 1);
    assert_eq!(overlay[0].rectangle, LayoutRectangle { left: OUTSIDE[0] - 32.0, top: OUTSIDE[1] - 32.0, width: 64.0, height: 64.0 });
}

#[test]
fn the_pointer_takes_the_look_a_part_lends_it_as_long_as_its_screen_is_there() {
    let mut desktop = Desktop::new();
    let style = format!("{STYLE}\n#sort {{ pointer-image: \"pincers.png\"; pointer-hotspot: 3 5; }}");
    let inventory = desktop.open(view_of(STRUCTURE, &style), ScreenRole::Window);
    desktop.layout(SURFACE, &FixedSizes);
    desktop.pointer_moved(Some(OUTSIDE));
    assert!(!desktop.draws_pointer() && desktop.paint_overlay(&FixedSizes).is_empty());
    // A part without a picture leaves the pointer as it is.
    desktop.set_pointer_look(Some((inventory, "locked")));
    assert!(!desktop.draws_pointer());

    desktop.set_pointer_look(Some((inventory, "sort")));
    let overlay = desktop.paint_overlay(&FixedSizes);
    assert!(desktop.draws_pointer());
    assert_eq!(overlay.len(), 1);
    assert!(matches!(&overlay[0].content, PaintContent::Picture { path, .. } if path == "pincers.png"));
    // At interface scale 2 the place that points is 6 and 10 pixels inside the picture.
    assert_eq!([overlay[0].rectangle.left, overlay[0].rectangle.top], [OUTSIDE[0] - 6.0, OUTSIDE[1] - 10.0]);

    desktop.set_shown(inventory, false);
    assert!(!desktop.draws_pointer(), "a hidden screen lends nothing");
    desktop.set_shown(inventory, true);
    assert!(desktop.draws_pointer());
    // The parts of another theme have to be asked for anew.
    desktop.replace_view(inventory, view_of(STRUCTURE, &style));
    desktop.layout(SURFACE, &FixedSizes);
    assert!(!desktop.draws_pointer());
}

#[test]
fn a_click_with_the_split_key_asks_for_a_part_of_a_stack_which_is_then_carried() {
    let (mut desktop, inventory) = desktop_with_inventory();
    let potion = bag_cell(&desktop, inventory, 3);
    desktop.set_split_key_held(true);
    click(&mut desktop, PointerButton::Primary, cell_center(3));
    assert_eq!(desktop.take_events(), [InterfaceEvent::ItemSplitRequested(potion)]);
    assert_eq!(desktop.carried_item(), None, "the item is not picked up");
    click(&mut desktop, PointerButton::Primary, cell_center(0));
    assert!(desktop.take_events().is_empty(), "no item, nothing to split");
    desktop.set_split_key_held(false);
    // The logic asked how many and puts that many at the pointer; they are put down like a carried item.
    desktop.carry_item(potion, Some(7));
    assert_eq!(desktop.carried_item(), Some(&CarriedItem { from: potion, icon: "potion.tga".to_owned(), count: Some(7) }));
    click(&mut desktop, PointerButton::Primary, cell_center(9));
    assert_eq!(desktop.take_events(), [InterfaceEvent::ItemMoved { from: potion, to: bag_cell(&desktop, inventory, 9), count: Some(7) }]);
    desktop.carry_item(potion, Some(2));
    click(&mut desktop, PointerButton::Primary, OUTSIDE);
    assert_eq!(desktop.take_events(), [InterfaceEvent::ItemDroppedOutside { from: potion, count: Some(2) }]);
    desktop.carry_item(bag_cell(&desktop, inventory, 0), None);
    assert_eq!(desktop.carried_item(), None, "an empty cell has nothing to carry");
    desktop.pointer_moved(Some(cell_center(6)));
    assert_eq!(desktop.hovered_item_cell(), Some(bag_cell(&desktop, inventory, 1)), "the sword covers the cell under its own");
}

const DIALOG_STRUCTURE: &str = "window#count { panel#board { input#amount \"1\" button#accept } }";
/// At interface scale 2 the dialog is 200 x 100 physical pixels; the input is at (20, 20) in it, 100 x 40.
const DIALOG_STYLE: &str = "* { position: absolute; }\n#count { left: 0; top: 0; width: 100; height: 50; }\n#board { left: 0; top: 0; width: 100; height: 50; }\n#amount { left: 10; top: 10; width: 50; height: 20; font-size: 10; }\n#amount:focus { text-color: #ff0000; }\n#accept { left: 70; top: 10; width: 20; height: 20; }";

fn amount(desktop: &Desktop, dialog: ScreenHandle) -> String {
    desktop.view(dialog).unwrap().text("amount").unwrap_or_default().to_owned()
}

#[test]
fn an_input_takes_what_is_typed_while_it_has_the_keyboard() {
    let (mut desktop, inventory) = desktop_with_inventory();
    let mut view = view_of(DIALOG_STRUCTURE, DIALOG_STYLE);
    view.set_input_rule("amount", InputRule { maximum_length: 3, digits_only: true, ..InputRule::default() });
    let dialog = desktop.open(view, ScreenRole::Window);
    desktop.layout(SURFACE, &FixedSizes);
    assert!(!desktop.holds_keyboard());
    assert!(!desktop.text_typed("5") && !desktop.edit_key_pressed(TextEditKey::Backspace) && !desktop.enter_pressed(), "without an input the keyboard is the game's");
    // A press on the input gives it the keyboard, the caret after its text.
    click(&mut desktop, PointerButton::Primary, [60.0, 40.0]);
    assert!(desktop.holds_keyboard());
    assert!(desktop.text_typed("2x7"));
    assert_eq!(amount(&desktop, dialog), "127", "letters are not digits");
    assert!(desktop.text_typed("99"));
    assert_eq!(amount(&desktop, dialog), "127", "three characters at most");
    // The caret moves and editing happens at it.
    for key in [TextEditKey::Left, TextEditKey::Backspace, TextEditKey::Home, TextEditKey::Delete] {
        assert!(desktop.edit_key_pressed(key));
    }
    assert_eq!(amount(&desktop, dialog), "7");
    desktop.text_typed("4");
    desktop.edit_key_pressed(TextEditKey::End);
    desktop.text_typed("0");
    assert_eq!(amount(&desktop, dialog), "470");
    let input = desktop.view(dialog).unwrap().structure().find("amount").unwrap();
    assert!(desktop.enter_pressed());
    assert_eq!(desktop.take_events(), [InterfaceEvent::InputAccepted { screen: dialog, input }]);
    // The focused input draws its caret (after "470": 3 letters of 10 px at scale 2) and matches `:focus`.
    let caret_of = |desktop: &Desktop| desktop.view(dialog).unwrap().paint(&FixedSizes).into_iter().filter(|command| command.element == input).filter_map(|command| if let PaintContent::Fill { color, .. } = command.content { Some((command.rectangle.left, command.rectangle.width, color)) } else { None }).next();
    desktop.layout(SURFACE, &FixedSizes);
    assert_eq!(caret_of(&desktop), Some((20.0 + 30.0, 2.0, [1.0, 0.0, 0.0, 1.0])));
    desktop.set_caret_shown(false);
    assert_eq!(caret_of(&desktop), None, "the caret blinks");
    desktop.set_caret_shown(true);
    // A press anywhere else takes the keyboard away; so does hiding the screen.
    click(&mut desktop, PointerButton::Primary, cell_center(0));
    assert!(!desktop.holds_keyboard());
    desktop.focus_input(dialog, "amount");
    assert!(desktop.holds_keyboard());
    desktop.focus_input(dialog, "accept");
    assert!(!desktop.holds_keyboard(), "a button is no input");
    desktop.focus_input(dialog, "amount");
    desktop.set_shown(dialog, false);
    assert!(!desktop.holds_keyboard());
    assert!(desktop.is_shown(inventory));
}

#[test]
fn a_screen_can_be_shown_above_the_pointer() {
    let mut desktop = Desktop::new();
    let dialog = desktop.open(view_of(DIALOG_STRUCTURE, DIALOG_STYLE), ScreenRole::Window);
    desktop.set_shown(dialog, false);
    let place = |desktop: &Desktop| {
        let view = desktop.view(dialog).unwrap();
        let rectangle = view.rectangle(view.structure().find("count").unwrap());
        (rectangle.left, rectangle.top)
    };
    desktop.pointer_moved(Some([400.0, 300.0]));
    desktop.show_at_pointer(dialog);
    desktop.layout(SURFACE, &FixedSizes);
    // 200 x 100 pixels, centered on the pointer and ending 20 theme pixels (40 physical) above it.
    assert_eq!(place(&desktop), (300.0, 160.0));
    assert!(desktop.is_shown(dialog));
    // Near an edge it stays on the surface.
    desktop.pointer_moved(Some([790.0, 50.0]));
    desktop.show_at_pointer(dialog);
    desktop.layout(SURFACE, &FixedSizes);
    assert_eq!(place(&desktop), (600.0, 0.0));
}

#[test]
fn the_pointer_inside_a_part_is_known_only_on_the_screen_under_it() {
    let (mut desktop, inventory) = desktop_with_inventory();
    assert_eq!(desktop.pointer_inside(inventory, "board"), None, "no pointer yet");
    let board = { let view = desktop.view(inventory).unwrap(); view.rectangle(view.structure().find("board").unwrap()) };
    desktop.pointer_moved(Some([board.left + 20.0, board.top + 10.0]));
    // The surface is drawn at scale 2: 20 x 10 physical pixels are 10 x 5 of the part's own.
    assert_eq!(desktop.pointer_inside(inventory, "board"), Some([10.0, 5.0]));
    assert_eq!(desktop.pointer_inside(inventory, "no-such-part"), None);
    // Off every screen the pointer is inside nothing.
    desktop.pointer_moved(Some([board.left - 50.0, board.top - 40.0]));
    assert_eq!(desktop.pointer_inside(inventory, "board"), None);
}

#[test]
fn a_button_is_clicked_with_the_carried_item_still_at_the_pointer() {
    let (mut desktop, inventory) = desktop_with_inventory();
    let sword = bag_cell(&desktop, inventory, 1);
    let sort = desktop.view(inventory).unwrap().structure().find("sort").unwrap();
    click(&mut desktop, PointerButton::Primary, cell_center(1));
    assert_eq!(click(&mut desktop, PointerButton::Primary, ON_SORT), (true, true));
    assert_eq!(desktop.take_events(), [InterfaceEvent::ButtonClicked { screen: inventory, button: sort }]);
    assert_eq!(desktop.carried_item().map(|carried| carried.from), Some(sword), "the click was the button's, the item is still carried");
    // A button that cannot be clicked is like the board around it: the user changed their mind.
    desktop.pointer_moved(Some([306.0, 114.0]));
    desktop.pointer_button_changed(PointerButton::Primary, true);
    desktop.pointer_button_changed(PointerButton::Primary, false);
    assert_eq!(desktop.carried_item(), None);
    assert_eq!(desktop.take_events(), Vec::new());
}

#[test]
fn a_carried_item_stays_the_same_item_when_the_page_is_turned_under_it() {
    let (mut desktop, inventory) = desktop_with_inventory();
    // The bag has two pages of ten cells; the second one holds a stone where the first one holds the potion.
    let mut items = vec![SlotItem::new(3, "potion.tga"), SlotItem::new(13, "stone.tga")];
    desktop.view_mut(inventory).unwrap().set_slot_items("bag", items.clone());
    let potion = bag_cell(&desktop, inventory, 3);
    click(&mut desktop, PointerButton::Primary, cell_center(3));
    assert_eq!(desktop.carried_item().map(|carried| carried.from), Some(potion));
    desktop.view_mut(inventory).unwrap().set_first_shown_cell("bag", 10);
    desktop.layout(SURFACE, &FixedSizes);
    // The cells under the pointer are the second page's now: where the potion lay is another cell, with the stone.
    assert_eq!(desktop.carried_item(), Some(&CarriedItem { from: potion, icon: "potion.tga".to_owned(), count: None }));
    click(&mut desktop, PointerButton::Primary, cell_center(3));
    assert_eq!(desktop.take_events(), [InterfaceEvent::ItemMoved { from: potion, to: bag_cell(&desktop, inventory, 13), count: None }]);
    click(&mut desktop, PointerButton::Primary, cell_center(3));
    assert_eq!(desktop.carried_item().map(|carried| (carried.from, carried.icon.as_str())), Some((bag_cell(&desktop, inventory, 13), "stone.tga")), "the item of the open page is the one picked up");
    assert!(desktop.escape_pressed());
    // Only the open page is painted and can be pointed at.
    items.push(SlotItem::new(0, "herb.tga"));
    desktop.view_mut(inventory).unwrap().set_slot_items("bag", items);
    let painted_icons = |desktop: &Desktop| -> Vec<String> {
        desktop.view(inventory).unwrap().paint(&FixedSizes).into_iter().filter_map(|command| match command.content { PaintContent::Picture { path, .. } if path.ends_with(".tga") => Some(path), _ => None }).collect()
    };
    assert_eq!(painted_icons(&desktop), ["stone.tga"]);
    desktop.view_mut(inventory).unwrap().set_first_shown_cell("bag", 0);
    desktop.layout(SURFACE, &FixedSizes);
    assert_eq!(painted_icons(&desktop), ["potion.tga", "herb.tga"]);
}

#[test]
fn a_part_that_is_dragged_by_itself_tells_the_logic_how_far() {
    let mut desktop = Desktop::new();
    let screen = desktop.open(view_of("window#chat { panel#grip }", "* { position: absolute; }\n#chat { left: 0; top: 0; width: 100; height: 100; }\n#grip { left: 0; top: 0; width: 100; height: 10; drag: part; }"), ScreenRole::Fixture);
    desktop.layout(SURFACE, &FixedSizes);
    let part = desktop.view(screen).unwrap().structure().find("grip").unwrap();
    desktop.pointer_moved(Some([20.0, 10.0]));
    assert!(desktop.pointer_button_changed(PointerButton::Primary, true));
    desktop.pointer_moved(Some([24.0, -30.0]));
    desktop.pointer_button_changed(PointerButton::Primary, false);
    desktop.pointer_moved(Some([0.0, 0.0]));
    // Theme pixels: the surface's scale is 2.
    assert_eq!(desktop.take_events(), [InterfaceEvent::PartDragged { screen, part, distance: [2.0, -20.0] }]);
    assert_eq!(desktop.view(screen).unwrap().offset(), [0.0, 0.0]);
}

#[test]
fn a_secret_input_shows_stars_and_the_tab_key_goes_around_the_shown_inputs() {
    let mut view = view_of("window#dialog { input#first input#hidden input#second }", "* { position: absolute; }\n#dialog { left: 0; top: 0; width: 100; height: 50; }\ninput { left: 0; top: 0; width: 50; height: 20; }\n#hidden { display: none; }");
    view.set_input_rule("second", InputRule { is_secret: true, ..InputRule::default() });
    let mut desktop = Desktop::new();
    let dialog = desktop.open(view, ScreenRole::Window);
    desktop.layout(SURFACE, &FixedSizes);
    assert!(!desktop.focus_next_input(), "no input has the keyboard");
    desktop.focus_input(dialog, "first");
    desktop.text_typed("ad");
    assert!(desktop.focus_next_input());
    desktop.text_typed("şey");
    desktop.layout(SURFACE, &FixedSizes);
    let view = desktop.view(dialog).unwrap();
    let texts: Vec<String> = view.paint(&FixedSizes).into_iter().filter_map(|command| if let PaintContent::Text { text, .. } = command.content { Some(text) } else { None }).collect();
    assert_eq!(texts, ["ad", "***"]);
    assert_eq!(view.text("second"), Some("şey"), "the logic reads what was typed");
    desktop.focus_next_input();
    desktop.text_typed("!");
    assert_eq!(desktop.view(dialog).unwrap().text("first"), Some("ad!"));
}

/// The surface's scale is 2: the track lies at (20, 20) and is 200 wide, its handle 40; the handle's way is 160.
fn desktop_with_slider() -> (Desktop, ScreenHandle, ElementId) {
    let mut desktop = Desktop::new();
    let style = "* { position: absolute; }\n#chest { left: 0; top: 0; width: 200; height: 50; drag: window; }\n#amount { left: 10; top: 10; width: 100; height: 10; }\n.handle { left: 7; top: 0; width: 20; height: 10; }";
    let screen = desktop.open(view_of("window#chest { slider#amount { panel#grip.handle } }", style), ScreenRole::Window);
    desktop.layout(SURFACE, &FixedSizes);
    let slider = desktop.view(screen).unwrap().structure().find("amount").unwrap();
    (desktop, screen, slider)
}

fn grip_left(desktop: &mut Desktop, screen: ScreenHandle) -> f32 {
    desktop.layout(SURFACE, &FixedSizes);
    let view = desktop.view(screen).unwrap();
    view.rectangle(view.structure().find("grip").unwrap()).left
}

#[test]
fn a_slider_follows_the_pointer_along_its_track_and_tells_the_logic() {
    let (mut desktop, screen, slider) = desktop_with_slider();
    assert_eq!(grip_left(&mut desktop, screen), 20.0, "at the track's left end, whatever the style says");
    // Taken hold of 10 pixels from its left edge, it stays under the pointer there.
    desktop.pointer_moved(Some([30.0, 30.0]));
    assert!(desktop.pointer_button_changed(PointerButton::Primary, true));
    assert_eq!(desktop.take_events(), [], "taking hold of it moves nothing");
    desktop.pointer_moved(Some([70.0, 300.0]));
    assert_eq!(desktop.take_events(), [InterfaceEvent::SliderMoved { screen, slider, share: 0.25 }]);
    assert_eq!(grip_left(&mut desktop, screen), 60.0);
    // It ends with its track, and a pointer that goes on moves nothing more.
    desktop.pointer_moved(Some([700.0, 30.0]));
    desktop.pointer_moved(Some([750.0, 30.0]));
    assert_eq!(desktop.take_events(), [InterfaceEvent::SliderMoved { screen, slider, share: 1.0 }]);
    assert_eq!(grip_left(&mut desktop, screen), 180.0);
    desktop.pointer_button_changed(PointerButton::Primary, false);
    desktop.pointer_moved(Some([30.0, 30.0]));
    assert_eq!((desktop.take_events(), desktop.view(screen).unwrap().offset()), (vec![], [0.0, 0.0]), "let go of, and the window never moved");
}

#[test]
fn a_press_beside_the_handle_brings_it_there_unless_the_slider_is_disabled() {
    let (mut desktop, screen, slider) = desktop_with_slider();
    click(&mut desktop, PointerButton::Primary, [120.0, 30.0]);
    assert_eq!(desktop.take_events(), [InterfaceEvent::SliderMoved { screen, slider, share: 0.5 }]);
    let view = desktop.view_mut(screen).unwrap();
    view.set_slider_share("amount", 2.0);
    view.set_disabled("amount", true);
    assert_eq!(grip_left(&mut desktop, screen), 180.0, "the logic moves it too, within the track");
    click(&mut desktop, PointerButton::Primary, [40.0, 30.0]);
    assert_eq!((desktop.take_events(), grip_left(&mut desktop, screen)), (vec![], 180.0));
}

#[test]
fn a_secondary_click_with_the_look_key_asks_for_a_look_into_the_item() {
    let (mut desktop, inventory) = desktop_with_inventory();
    desktop.set_look_key_held(true);
    click(&mut desktop, PointerButton::Secondary, cell_center(3));
    click(&mut desktop, PointerButton::Secondary, cell_center(0));
    desktop.set_look_key_held(false);
    click(&mut desktop, PointerButton::Secondary, cell_center(3));
    let item = bag_cell(&desktop, inventory, 3);
    assert_eq!(desktop.take_events(), [InterfaceEvent::ItemLookRequested(item), InterfaceEvent::ItemUsed(item)]);
}
