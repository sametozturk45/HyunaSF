//! How the cells of a character's windows are laid out for people: the pages of the bag, of the special pages, of the
//! dragon stone inventory and of the storage, and what each wear cell is called. Pure; the cell numbers are the game
//! server's own.

use hyunasf_game_service::dragon_soul;
use hyunasf_game_service::special_inventory::SpecialInventoryKind;
use hyunasf_protocol::generated::constants::*;

use super::items::{ItemPlace, OwnedItem, special_pages_label};

/// Columns of a storage page; the pages of the storage have the bag's measures.
const STORAGE_PAGE_COLUMNS: u16 = INVENTORY_PAGE_COLUMN as u16;
const STORAGE_PAGE_ROWS: u16 = INVENTORY_PAGE_ROW as u16;
/// Dragon stone types in the order of their item sub type, and the classes in the order of the vnum's digit.
const STONE_TYPES: [&str; DS_SLOT_MAX as usize] = ["Elmas", "Yakut", "Yeşim", "Safir", "Grena", "Oniks"];
const STONE_CLASSES: [&str; DRAGON_SOUL_GRADE_MAX as usize] = ["Normal", "Parlak", "Nadir", "Antik", "Efsanevi", "Mitik"];

/// One page: `columns * rows` cells of one window, from `first_cell` on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemPage {
    pub place: ItemPlace,
    pub label: String,
    pub first_cell: u16,
    pub columns: u16,
    pub rows: u16,
}

impl ItemPage {
    pub fn cells(&self) -> std::ops::Range<u16> {
        self.first_cell..self.first_cell + self.columns * self.rows
    }

    pub fn holds(&self, item: &OwnedItem) -> bool {
        item.place == self.place && self.cells().contains(&item.cell)
    }

    /// Column and row of a cell of this page.
    pub fn position(&self, cell: u16) -> (u16, u16) {
        let offset = cell - self.first_cell;
        (offset % self.columns, offset / self.columns)
    }
}

fn bag_page(label: String, first_cell: u16) -> ItemPage {
    ItemPage { place: ItemPlace::Inventory, label, first_cell, columns: INVENTORY_PAGE_COLUMN as u16, rows: INVENTORY_PAGE_ROW as u16 }
}

/// The four ordinary pages of the bag, always all of them.
pub fn bag_pages() -> Vec<ItemPage> {
    (0..INVENTORY_PAGE_COUNT as u16).map(|page| bag_page(format!("{}. sayfa", page + 1), page * INVENTORY_PAGE_SIZE as u16)).collect()
}

fn special_pages() -> impl Iterator<Item = ItemPage> {
    SpecialInventoryKind::ALL.into_iter().flat_map(|kind| kind.cells().step_by(INVENTORY_PAGE_SIZE as usize).enumerate().map(move |(page, first_cell)| bag_page(format!("{} {}", special_pages_label(kind), page + 1), first_cell)))
}

fn stone_pages() -> impl Iterator<Item = ItemPage> {
    STONE_TYPES.into_iter().enumerate().flat_map(|(kind, type_label)| {
        STONE_CLASSES.into_iter().enumerate().map(move |(class, class_label)| ItemPage {
            place: ItemPlace::DragonSoul,
            label: format!("{type_label} · {class_label}"),
            first_cell: ((kind * STONE_CLASSES.len() + class) as u32 * DRAGON_SOUL_BOX_SIZE) as u16,
            columns: DRAGON_SOUL_BOX_COLUMN_NUM as u16,
            rows: DRAGON_SOUL_BOX_ROW_NUM as u16,
        })
    })
}

/// Pages of a window without a fixed number of them, up to the last used cell.
fn pages_up_to_last(items: &[OwnedItem], place: ItemPlace, columns: u16, rows: u16) -> impl Iterator<Item = ItemPage> {
    let page_size = columns * rows;
    let last = items.iter().filter(|item| item.place == place).map(|item| item.cell / page_size).max();
    (0..last.map_or(0, |last| last + 1)).map(move |page| ItemPage { place, label: format!("{} {}", place.label(), page + 1), first_cell: page * page_size, columns, rows })
}

/// The pages behind the ordinary bag that hold something: special pages, dragon stones, belt, storage.
pub fn other_pages(items: &[OwnedItem]) -> Vec<ItemPage> {
    special_pages()
        .chain(stone_pages())
        .chain([ItemPage { place: ItemPlace::Belt, label: ItemPlace::Belt.label().to_string(), first_cell: 0, columns: BELT_INVENTORY_SLOT_WIDTH as u16, rows: BELT_INVENTORY_SLOT_HEIGHT as u16 }])
        .chain(pages_up_to_last(items, ItemPlace::SwitchBot, STORAGE_PAGE_COLUMNS, STORAGE_PAGE_ROWS))
        .chain(pages_up_to_last(items, ItemPlace::Safebox, STORAGE_PAGE_COLUMNS, STORAGE_PAGE_ROWS))
        .chain(pages_up_to_last(items, ItemPlace::Mall, STORAGE_PAGE_COLUMNS, STORAGE_PAGE_ROWS))
        .filter(|page| items.iter().any(|item| page.holds(item)))
        .collect()
}

/// What is worn in a wear cell.
pub fn wear_cell_label(cell: u16) -> String {
    if let Some(deck) = dragon_soul::deck_of_wear_cell(cell) {
        let stone = usize::from(cell - dragon_soul::deck_cells(deck).start);
        return format!("{}. deste {}", deck + 1, STONE_TYPES[stone]);
    }
    match u32::from(cell) {
        WEAR_BODY => "Zırh",
        WEAR_HEAD => "Kask",
        WEAR_FOOTS => "Ayakkabı",
        WEAR_WRIST => "Bilezik",
        WEAR_WEAPON => "Silah",
        WEAR_NECK => "Kolye",
        WEAR_EAR => "Küpe",
        WEAR_UNIQUE1 => "Özel eşya 1",
        WEAR_UNIQUE2 => "Özel eşya 2",
        WEAR_ARROW => "Ok",
        WEAR_SHIELD => "Kalkan",
        WEAR_COSTUME_BODY => "Kostüm",
        WEAR_COSTUME_HAIR => "Saç",
        WEAR_COSTUME_MOUNT => "Binek",
        WEAR_COSTUME_ACCE => "Kuşak",
        WEAR_COSTUME_WEAPON => "Silah kostümü",
        WEAR_BELT => "Kemer",
        WEAR_PENDANT => "Tılsım",
        WEAR_GLOVE => "Eldiven",
        WEAR_SHINING_WEAPON_1 | WEAR_SHINING_WEAPON_2 | WEAR_SHINING_WEAPON_3 => "Silah parıltısı",
        WEAR_SHINING_ARMOR_1 | WEAR_SHINING_ARMOR_2 => "Zırh parıltısı",
        WEAR_ABILITY1..=WEAR_ABILITY8 => "Yetenek",
        _ => return format!("Giyilen {cell}"),
    }
    .to_string()
}

/// The wear cells of both decks of dragon stones, deck by deck.
pub fn stone_wear_cells() -> [std::ops::Range<u16>; dragon_soul::DECK_COUNT] {
    std::array::from_fn(dragon_soul::deck_cells)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyunasf_protocol::generated::tables::{ItemTable, PlayerItem};

    fn item(window: u32, pos: u16) -> OwnedItem {
        OwnedItem::from_row(&PlayerItem { id: 1, vnum: 10, count: 1, window: window as u8, pos, ..PlayerItem::default() })
    }

    #[test]
    fn every_bag_cell_is_on_exactly_one_page() {
        let pages: Vec<ItemPage> = bag_pages().into_iter().chain(special_pages()).collect();
        for cell in 0..INVENTORY_MAX_NUM as u16 {
            assert_eq!(pages.iter().filter(|page| page.holds(&item(INVENTORY, cell))).count(), 1, "cell {cell}");
        }
        let pages: Vec<ItemPage> = stone_pages().collect();
        for cell in 0..DRAGON_SOUL_INVENTORY_MAX_NUM as u16 {
            assert_eq!(pages.iter().filter(|page| page.holds(&item(DRAGON_SOUL_INVENTORY, cell))).count(), 1, "stone cell {cell}");
        }
    }

    #[test]
    fn stone_pages_are_the_servers_boxes() {
        // A mythic (class 5) ruby: sub type 1, vnum 12_5_000.
        let proto = ItemTable { kind: ITEM_DS as u8, sub_type: 1, ..ItemTable::default() };
        let cells = dragon_soul::box_cells(&proto, 125_000).unwrap();
        let page = stone_pages().find(|page| page.first_cell == cells.start).unwrap();
        assert_eq!((page.label.as_str(), page.cells()), ("Yakut · Mitik", cells));
    }

    #[test]
    fn only_used_pages_are_listed_behind_the_bag() {
        let items = [item(INVENTORY, 0), item(INVENTORY, INVENTORY_STONE_START as u16 + 46), item(SAFEBOX, 50), item(BELT_INVENTORY, 3)];
        let labels: Vec<String> = other_pages(&items).into_iter().map(|page| page.label).collect();
        assert_eq!(labels, ["Taşlar 2", "Kemer envanteri", "Depo 2"]);
        assert_eq!(bag_pages()[1].position(INVENTORY_PAGE_SIZE as u16 + 6), (1, 1));
    }

    #[test]
    fn worn_things_have_names() {
        assert_eq!(wear_cell_label(WEAR_WEAPON as u16), "Silah");
        let [first, second] = stone_wear_cells();
        assert_eq!((wear_cell_label(first.start), wear_cell_label(second.end - 1)), ("1. deste Elmas".to_string(), "2. deste Oniks".to_string()));
        assert_eq!(wear_cell_label(200), "Giyilen 200");
    }
}
