//! Unit tests of `src/client/app/src/game/screens/dragon_soul_refine_screen.rs`; compiled into that module as its
//! `tests` child.

use hyunasf_assets::formats::interface_texts::InterfaceTexts;

use super::*;
use crate::game::dragon_soul::{AlchemyRole, DragonStone, StrengthMaterial, stone_inventory_place};
use crate::game::item_on_item::EffectOnItems;
use crate::game::screens::item_cells::InventoryItem;
use crate::interface_theme::ThemeLibrary;

const MATERIAL_PLACE: ItemPlace = ItemPlace { window: 1, cell: 7 };

fn item(place: ItemPlace, vnum: u32, role: AlchemyRole) -> AlchemyItem {
    AlchemyItem { place, role, shown: InventoryItem { cell: place.cell, vnum, icon_path: format!("icon/{vnum}.tga"), height_cells: 1, count: 1, tooltip: Vec::new(), effect_on_items: EffectOnItems::None, is_switched_on: false } }
}

fn stone(cell: u16, vnum: u32) -> AlchemyItem {
    item(stone_inventory_place(cell), vnum, AlchemyRole::Stone { stone: DragonStone::from_vnum(vnum).unwrap(), has_time_left: true })
}

/// The refining window as the alchemist opens it, for a character with these items.
fn opened(items: Vec<AlchemyItem>) -> (InterfaceHost, DragonSoulRefineScreen) {
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory("modern"), InterfaceTexts::default());
    let mut screen = DragonSoulRefineScreen::open(&mut host).unwrap();
    assert!(!screen.is_shown(&host));
    screen.set_items(&mut host, &AlchemyItems::new(items));
    screen.handle_answer(&mut host, DragonSoulRefineAnswer::Opened);
    assert!(screen.is_shown(&host));
    (host, screen)
}

fn click(host: &mut InterfaceHost, screen: &mut DragonSoulRefineScreen, id: &str) -> Option<RefineRequest> {
    let button = host.desktop.view(screen.handle).unwrap().structure().find(id).unwrap();
    screen.handle_event(host, &InterfaceEvent::ButtonClicked { screen: screen.handle, button })
}

fn cell_address(host: &InterfaceHost, screen: &DragonSoulRefineScreen, id: &str, cell: usize) -> CellAddress {
    CellAddress { screen: screen.handle, slots: host.desktop.view(screen.handle).unwrap().structure().find(id).unwrap(), cell }
}

/// The icon in this cell and whether it is only a hint.
fn shown(host: &mut InterfaceHost, screen: &DragonSoulRefineScreen, id: &str, cell: usize) -> Option<(String, bool)> {
    struct NoSizes;
    impl hyunasf_ui::ContentMeasurer for NoSizes {
        fn text_size(&self, _text: &str, size_pixels: f32) -> [f32; 2] {
            [size_pixels, size_pixels]
        }
        fn picture_size(&self, _path: &str) -> Option<[f32; 2]> {
            Some([32.0, 32.0])
        }
    }
    host.desktop.layout(hyunasf_ui::InterfaceSurface { viewport_size: [1280.0, 800.0], scale: 1.0 }, &NoSizes);
    let address = cell_address(host, screen, id, cell);
    host.desktop.view(screen.handle).unwrap().item_at((address.slots, address.cell)).map(|item| (item.icon.clone(), item.is_dimmed))
}

fn fee(host: &InterfaceHost, screen: &DragonSoulRefineScreen) -> String {
    host.desktop.view(screen.handle).unwrap().text(FEE_ID).unwrap().to_owned()
}

#[test]
fn two_stones_are_refined_and_what_came_out_is_shown() {
    let (mut host, mut screen) = opened(vec![stone(0, 110_000), stone(1, 110_100), stone(2, 120_000)]);
    assert_eq!(click(&mut host, &mut screen, REFINE_BUTTON_ID), Some(RefineRequest::Tell { text_key: NOT_ENOUGH_MATERIAL_KEY }));
    assert_eq!(screen.put_item(&mut host, stone_inventory_place(0)), None);
    assert_eq!((shown(&mut host, &screen, MATERIALS_ID, 0), shown(&mut host, &screen, MATERIALS_ID, 1), shown(&mut host, &screen, MATERIALS_ID, 2)), (Some(("icon/110000.tga".to_owned(), false)), Some(("icon/110000.tga".to_owned(), true)), None), "the second cell shows what belongs there");
    assert_eq!(fee(&host, &screen), "30.000 Yang");
    assert_eq!(screen.put_item(&mut host, stone_inventory_place(2)), Some(RefineRequest::Tell { text_key: "DRAGON_SOUL_INVALID_DRAGON_SOUL" }));
    assert_eq!(screen.put_item(&mut host, ItemPlace { window: 1, cell: 50 }), Some(RefineRequest::Tell { text_key: "DRAGON_SOUL_IS_NOT_DRAGON_SOUL" }), "an item the alchemy does not know");
    assert_eq!(screen.put_item(&mut host, stone_inventory_place(1)), None);
    assert_eq!(screen.held_places(), HashSet::from([stone_inventory_place(0), stone_inventory_place(1)]));
    let Some(RefineRequest::Refine { refinement: DragonSoulRefinement::Grade, cells }) = click(&mut host, &mut screen, REFINE_BUTTON_ID) else { panic!("not refined") };
    assert_eq!(cells.iter().flatten().copied().collect::<Vec<_>>(), [stone_inventory_place(0), stone_inventory_place(1)]);
    // The server takes the stones and gives a new one, then says so.
    screen.set_items(&mut host, &AlchemyItems::new(vec![stone(32, 111_000), stone(2, 120_000)]));
    screen.handle_answer(&mut host, DragonSoulRefineAnswer::Succeeded(stone_inventory_place(32)));
    assert_eq!((shown(&mut host, &screen, RESULT_ID, 0), screen.held_places().len(), fee(&host, &screen)), (Some(("icon/111000.tga".to_owned(), false)), 0, "0 Yang".to_owned()));
    // The next stone makes room for the next result.
    assert_eq!(screen.put_item(&mut host, stone_inventory_place(2)), None);
    assert_eq!(shown(&mut host, &screen, RESULT_ID, 0), None);
}

#[test]
fn a_refusal_leaves_the_stones_where_they_are() {
    let (mut host, mut screen) = opened(vec![stone(0, 110_000), stone(1, 110_000)]);
    screen.put_item(&mut host, stone_inventory_place(0));
    screen.put_item(&mut host, stone_inventory_place(1));
    screen.handle_answer(&mut host, DragonSoulRefineAnswer::Refused);
    assert_eq!(screen.held_places().len(), 2);
    // A failure uses them up, and nothing may be left of them.
    screen.handle_answer(&mut host, DragonSoulRefineAnswer::Failed(ItemPlace { window: 0, cell: u16::MAX }));
    assert_eq!((screen.held_places().len(), shown(&mut host, &screen, RESULT_ID, 0)), (0, None));
}

#[test]
fn an_item_is_taken_out_by_a_click_or_by_carrying_it_away() {
    let (mut host, mut screen) = opened(vec![stone(0, 110_000), stone(1, 110_000)]);
    let (first, second) = (cell_address(&host, &screen, MATERIALS_ID, 0), cell_address(&host, &screen, MATERIALS_ID, 1));
    let result = cell_address(&host, &screen, RESULT_ID, 0);
    screen.put_item(&mut host, stone_inventory_place(0));
    screen.put_item(&mut host, stone_inventory_place(1));
    assert_eq!(screen.handle_event(&mut host, &InterfaceEvent::ItemUsed(result)), None);
    assert_eq!(screen.held_places().len(), 2, "the cell of the result holds no stone to take out");
    screen.handle_event(&mut host, &InterfaceEvent::ItemMoved { from: first, to: second, count: None });
    assert_eq!(screen.held_places().len(), 2, "within the window nothing changes");
    screen.handle_event(&mut host, &InterfaceEvent::ItemUsed(first));
    assert_eq!(screen.held_places(), HashSet::from([stone_inventory_place(1)]));
    screen.handle_event(&mut host, &InterfaceEvent::ItemDroppedOutside { from: second, count: None });
    assert!(screen.held_places().is_empty());
}

#[test]
fn another_way_of_refining_starts_with_an_empty_window_and_closing_it_is_told() {
    let (mut host, mut screen) = opened(vec![stone(0, 110_000), item(MATERIAL_PLACE, 100_400, AlchemyRole::StrengthMaterial(StrengthMaterial::Blessed))]);
    screen.put_item(&mut host, stone_inventory_place(0));
    assert_eq!(click(&mut host, &mut screen, "grade-mode"), None);
    assert_eq!(screen.held_places().len(), 1, "the way it is in already");
    assert_eq!(click(&mut host, &mut screen, "strength-mode"), None);
    assert!(screen.held_places().is_empty());
    assert_eq!(shown(&mut host, &screen, MATERIALS_ID, 0), Some((MATERIAL_HINT_ICON.to_owned(), true)));
    screen.put_item(&mut host, stone_inventory_place(0));
    screen.put_item(&mut host, MATERIAL_PLACE);
    assert_eq!((shown(&mut host, &screen, MATERIALS_ID, 0), shown(&mut host, &screen, MATERIALS_ID, 1), fee(&host, &screen)), (Some(("icon/100400.tga".to_owned(), false)), Some(("icon/110000.tga".to_owned(), false)), "20.000 Yang".to_owned()));
    // The look read anew shows the same.
    host.reload_theme().unwrap();
    screen.refresh(&mut host);
    assert_eq!(shown(&mut host, &screen, MATERIALS_ID, 0), Some(("icon/100400.tga".to_owned(), false)));
    assert!(host.desktop.escape_pressed());
    let events = host.desktop.take_events();
    assert_eq!(events.iter().filter_map(|event| screen.handle_event(&mut host, event)).collect::<Vec<_>>(), [RefineRequest::Close]);
    assert!(screen.held_places().is_empty());
}

#[test]
fn the_automatic_refining_goes_through_the_open_box_until_something_stops_it() {
    let (mut host, mut screen) = opened(vec![stone(0, 110_000), stone(3, 110_000), stone(4, 110_000)]);
    let open_box = |grade: usize| Some((grade, (0..32).map(stone_inventory_place).collect::<Vec<_>>()));
    assert_eq!(screen.advance_automatic(&mut host, 1.0, open_box(0)), None, "it is off");
    click(&mut host, &mut screen, AUTOMATIC_BUTTON_ID);
    let Some(RefineRequest::Refine { cells, .. }) = screen.advance_automatic(&mut host, 1.0, open_box(0)) else { panic!("not refined") };
    assert_eq!(cells.iter().flatten().map(|place| place.cell).collect::<Vec<_>>(), [0, 3]);
    assert_eq!(screen.advance_automatic(&mut host, 1.5, open_box(0)), None, "it waits for the answer");
    // The server refuses (no yang): it does not ask again.
    screen.handle_answer(&mut host, DragonSoulRefineAnswer::Refused);
    assert_eq!(screen.advance_automatic(&mut host, 2.0, open_box(0)), None);
    click(&mut host, &mut screen, AUTOMATIC_BUTTON_ID);
    assert_eq!(screen.advance_automatic(&mut host, 3.0, open_box(4)), Some(RefineRequest::Say { text_key: "SIMYA_REFINE_UYARI" }));
    click(&mut host, &mut screen, AUTOMATIC_BUTTON_ID);
    assert_eq!(screen.advance_automatic(&mut host, 4.0, None), None, "the stone window is closed");
    assert_eq!(screen.advance_automatic(&mut host, 5.0, open_box(0)), None, "which ended it");
}
