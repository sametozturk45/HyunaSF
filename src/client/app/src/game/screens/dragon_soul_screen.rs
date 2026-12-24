//! The window of the dragon stones: the stones the character carries, box by box, the two decks it wears stones in, and
//! the button that puts a deck to work.
//!
//! This is the old client's `DragonSoulWindow` (`uidragonsoul.py`). A stone is worn and taken off only after a
//! question ([`super::dragon_soul_question`]); while the refining window is open a click on a stone puts it there
//! instead. Whether a deck is at work the server says (an effect on the character); the window shows that and nothing
//! it guessed itself.

use std::collections::HashSet;

use anyhow::Result;
use hyunasf_client::events::ItemPlace;
use hyunasf_protocol::generated::constants::{DRAGON_SOUL_INVENTORY, INVENTORY};
use hyunasf_ui::{CellAddress, InterfaceEvent, ScreenHandle, ScreenRole};

use super::ThemedScreen;
use super::alchemy_items::AlchemyItems;
use super::item_cells::{ItemPart, ShownItems, mark_chosen};
use crate::game::dragon_soul::{AlchemyRole, BOX_CELL_COUNT, DEACTIVATE_COMMAND, DECK_COUNT, FIRST_WORN_STONE_CELL, GRADE_COUNT, KIND_COUNT, STONE_INVENTORY_CELL_COUNT, activate_line, first_box_cell, stone_inventory_place, worn_stone_place};
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// Name of the screen's theme files.
pub const SCREEN_NAME: &str = "dragon-soul";
/// The part that holds the stones of the open box.
const BAG_ID: &str = "bag";
/// The buttons that choose a kind of stones, a grade of the kind, and a deck.
const KIND_BUTTON_IDS: [&str; KIND_COUNT] = ["kind-1", "kind-2", "kind-3", "kind-4", "kind-5", "kind-6"];
const GRADE_BUTTON_IDS: [&str; GRADE_COUNT] = ["grade-1", "grade-2", "grade-3", "grade-4", "grade-5", "grade-6"];
const DECK_BUTTON_IDS: [&str; DECK_COUNT] = ["deck-1", "deck-2"];
/// The slots of the open deck, one for each kind.
const WORN_STONE_IDS: [&str; KIND_COUNT] = ["stone-1", "stone-2", "stone-3", "stone-4", "stone-5", "stone-6"];
/// Puts the open deck to work and lets it rest; `:selected` while a deck is at work.
const ACTIVATE_BUTTON_ID: &str = "activate-button";
/// The name of the open kind. A theme may leave it out.
const KIND_TITLE_ID: &str = "kind-title";
const KIND_TITLE_KEYS: [&str; KIND_COUNT] = ["DRAGONSOUL_TAP_TITLE_1", "DRAGONSOUL_TAP_TITLE_2", "DRAGONSOUL_TAP_TITLE_3", "DRAGONSOUL_TAP_TITLE_4", "DRAGONSOUL_TAP_TITLE_5", "DRAGONSOUL_TAP_TITLE_6"];
/// What the popup says about a stone whose time is over and about a slot for another kind.
const EXPIRED_KEY: &str = "DRAGON_SOUL_EXPIRED";
const WRONG_SLOT_KEY: &str = "DRAGON_SOUL_UNMATCHED_SLOT";
/// Where a stone is taken off to when the user names no cell. It is no cell for stones, so the server looks for a free
/// one itself (the old client's `(1, 1)`).
const ANY_FREE_CELL: ItemPlace = ItemPlace { window: INVENTORY as u8, cell: 1 };

/// What has to happen for something the user did in the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragonSoulRequest {
    MoveItem { from: ItemPlace, to: ItemPlace },
    UseItemOnItem { from: ItemPlace, to: ItemPlace },
    /// The user has to agree before the stone is worn, or taken off.
    AskToWear { from: ItemPlace, to: ItemPlace },
    AskToTakeOff { from: ItemPlace, to: ItemPlace },
    /// The stone in this cell of the stone inventory was put down on the world: throw it away?
    AskToDrop { cell: u16 },
    /// A worn stone was put down on the world.
    RefuseWornDrop,
    /// The stone goes into the refining window.
    Refine { place: ItemPlace },
    /// The popup tells the user the text of this key.
    Tell { text_key: &'static str },
    /// The server is asked to put this deck to work.
    ActivateDeck { deck: usize },
    /// The server is asked to let the working deck rest.
    DeactivateDeck,
}

impl DragonSoulRequest {
    /// The chat line the server is asked with, for what is asked that way.
    pub fn chat_line(self) -> Option<String> {
        match self {
            Self::ActivateDeck { deck } => Some(activate_line(deck)),
            Self::DeactivateDeck => Some(DEACTIVATE_COMMAND.to_owned()),
            _ => None,
        }
    }
}

pub struct DragonSoulScreen {
    handle: ScreenHandle,
    kind: usize,
    grade: usize,
    deck: usize,
    /// The deck at work, as the server said.
    active_deck: Option<usize>,
    stones: ShownItems,
    worn_stones: ShownItems,
    /// The stones that are shown as held back: their time is over, or they lie in the refining window.
    expired_places: HashSet<ItemPlace>,
    refined_places: HashSet<ItemPlace>,
}

impl DragonSoulScreen {
    /// What a theme has to give this screen.
    pub fn contract() -> ScreenContract {
        ScreenContract { screen_name: SCREEN_NAME, required_ids: KIND_BUTTON_IDS.into_iter().chain(GRADE_BUTTON_IDS).chain(DECK_BUTTON_IDS).chain(WORN_STONE_IDS).chain([BAG_ID, ACTIVATE_BUTTON_ID]).collect() }
    }

    /// Reads the screen from the theme in use; it starts hidden, on the lowest grade of the first kind.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Window)?;
        host.desktop.set_shown(handle, false);
        let screen = Self { handle, kind: 0, grade: 0, deck: 0, active_deck: None, stones: ShownItems::default(), worn_stones: ShownItems::default(), expired_places: HashSet::new(), refined_places: HashSet::new() };
        screen.refresh(host);
        Ok(screen)
    }

    pub fn is_shown(&self, host: &InterfaceHost) -> bool {
        host.desktop.is_shown(self.handle)
    }

    pub fn show(&self, host: &mut InterfaceHost) {
        host.desktop.set_shown(self.handle, true);
    }

    /// Shows the window when it is hidden, hides it when it is shown.
    pub fn toggle(&self, host: &mut InterfaceHost) {
        host.desktop.set_shown(self.handle, !self.is_shown(host));
    }

    /// The grade of the open box, and the box's places in their order.
    pub fn open_box(&self) -> (usize, impl Iterator<Item = ItemPlace>) {
        let first_cell = first_box_cell(self.kind, self.grade);
        (self.grade, (first_cell..first_cell + BOX_CELL_COUNT).map(stone_inventory_place))
    }

    /// Shows these items' stones, and no others.
    pub fn set_items(&mut self, host: &mut InterfaceHost, items: &AlchemyItems) {
        let stones_in = |holds: &dyn Fn(ItemPlace) -> bool| items.iter().filter(|item| matches!(item.role, AlchemyRole::Stone { .. }) && holds(item.place)).map(|item| item.shown.clone()).collect::<Vec<_>>();
        let has_changed = self.stones.set(stones_in(&|place| u32::from(place.window) == DRAGON_SOUL_INVENTORY));
        let have_worn_changed = self.worn_stones.set(stones_in(&|place| u32::from(place.window) == INVENTORY && place.cell >= FIRST_WORN_STONE_CELL));
        let expired_places = items.iter().filter(|item| matches!(item.role, AlchemyRole::Stone { has_time_left: false, .. })).map(|item| item.place).collect();
        let have_expired_changed = self.expired_places != expired_places;
        self.expired_places = expired_places;
        if has_changed || have_worn_changed || have_expired_changed {
            self.refresh(host);
        }
    }

    /// The stones that lie in the refining window now: they are shown as held back.
    pub fn set_refined_places(&mut self, host: &mut InterfaceHost, places: HashSet<ItemPlace>) {
        if self.refined_places != places {
            self.refined_places = places;
            self.refresh(host);
        }
    }

    /// The deck the server says is at work. A deck that begins to work is opened (`ActivateDragonSoulByExtern`).
    pub fn set_active_deck(&mut self, host: &mut InterfaceHost, active_deck: Option<usize>) {
        if self.active_deck == active_deck {
            return;
        }
        self.active_deck = active_deck;
        self.deck = active_deck.unwrap_or(self.deck);
        self.refresh(host);
    }

    /// Makes the stone in `cell` of the stone inventory stand out as new to the character.
    pub fn mark_new_item(&mut self, host: &mut InterfaceHost, cell: u16) {
        if self.stones.mark_new(cell) {
            self.refresh(host);
        }
    }

    /// The pointer is on the item at `address` (or on none): a stone the user has looked at is no longer new.
    pub fn pointer_is_on_item(&mut self, host: &mut InterfaceHost, address: Option<CellAddress>) {
        let hovered = address.and_then(|address| self.place_at(host, address)).filter(|place| u32::from(place.window) == DRAGON_SOUL_INVENTORY);
        if hovered.is_some_and(|place| self.stones.look_at(place.cell)) {
            self.refresh(host);
        }
    }

    /// The cells of all boxes, open at the open one.
    fn bag_part(&self) -> ItemPart {
        ItemPart { id: BAG_ID, first_cell: 0, cell_count: STONE_INVENTORY_CELL_COUNT, first_shown_cell: first_box_cell(self.kind, self.grade) }
    }

    /// The slots of the open deck.
    fn worn_parts(&self) -> [ItemPart; KIND_COUNT] {
        std::array::from_fn(|slot| {
            let cell = worn_stone_place(self.deck, slot).cell;
            ItemPart { id: WORN_STONE_IDS[slot], first_cell: cell, cell_count: 1, first_shown_cell: cell }
        })
    }

    /// The place that lies at `address`; `None` when that is no cell of this window.
    pub fn place_at(&self, host: &InterfaceHost, address: CellAddress) -> Option<ItemPlace> {
        let id = host.desktop.view((address.screen == self.handle).then_some(self.handle)?)?.id_of(address.slots)?;
        if id == BAG_ID {
            return u16::try_from(address.cell).ok().filter(|cell| *cell < STONE_INVENTORY_CELL_COUNT).map(stone_inventory_place);
        }
        WORN_STONE_IDS.iter().position(|worn_id| *worn_id == id).map(|slot| worn_stone_place(self.deck, slot))
    }

    /// Acts on what the user did with the window's own buttons. Returns what has to happen for it, if anything.
    pub fn handle_own_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent, items: &AlchemyItems) -> Option<DragonSoulRequest> {
        let InterfaceEvent::ButtonClicked { screen, button } = event else { return None };
        let id = host.desktop.view((*screen == self.handle).then_some(self.handle)?).and_then(|view| view.id_of(*button)).map(str::to_owned)?;
        let chosen_of = |button_ids: &[&str]| button_ids.iter().position(|button_id| *button_id == id);
        let mut request = None;
        if id == ACTIVATE_BUTTON_ID {
            return self.toggle_activation(items);
        } else if let Some(kind) = chosen_of(&KIND_BUTTON_IDS) {
            self.kind = kind;
        } else if let Some(grade) = chosen_of(&GRADE_BUTTON_IDS) {
            self.grade = grade;
        } else if let Some(deck) = chosen_of(&DECK_BUTTON_IDS).filter(|deck| *deck != self.deck) {
            // The deck at work rests before the user goes to the other one (`SetDeckPage`).
            request = self.active_deck.map(|_| DragonSoulRequest::DeactivateDeck);
            self.deck = deck;
        }
        self.refresh(host);
        request
    }

    /// What the button that puts the open deck to work (and its key) asks for. A deck without a stone that still works
    /// is not put to work.
    pub fn toggle_activation(&self, items: &AlchemyItems) -> Option<DragonSoulRequest> {
        if self.active_deck.is_some() {
            return Some(DragonSoulRequest::DeactivateDeck);
        }
        let can_work = (0..KIND_COUNT).any(|slot| matches!(items.role_at(worn_stone_place(self.deck, slot)), AlchemyRole::Stone { has_time_left: true, .. }));
        can_work.then_some(DragonSoulRequest::ActivateDeck { deck: self.deck })
    }

    /// What an item put down on a cell of this window means. `from` is where it came from.
    fn request_of_move(&self, from: ItemPlace, to: ItemPlace, items: &AlchemyItems) -> Option<DragonSoulRequest> {
        let is_bag = |place: ItemPlace| u32::from(place.window) == DRAGON_SOUL_INVENTORY;
        let is_worn = |place: ItemPlace| u32::from(place.window) == INVENTORY && place.cell >= FIRST_WORN_STONE_CELL;
        let is_free = items.at(to).is_none();
        match items.role_at(from) {
            AlchemyRole::StoneTool if !is_free => Some(DragonSoulRequest::UseItemOnItem { from, to }),
            AlchemyRole::Stone { .. } if is_worn(from) && is_bag(to) => Some(DragonSoulRequest::AskToTakeOff { from, to }),
            AlchemyRole::Stone { .. } if is_bag(from) && is_bag(to) && is_free => Some(DragonSoulRequest::MoveItem { from, to }),
            AlchemyRole::Stone { stone, has_time_left } if is_bag(from) && is_worn(to) && is_free => Some(if !has_time_left {
                DragonSoulRequest::Tell { text_key: EXPIRED_KEY }
            } else if stone.worn_place(self.deck) != to {
                DragonSoulRequest::Tell { text_key: WRONG_SLOT_KEY }
            } else {
                DragonSoulRequest::AskToWear { from, to }
            }),
            _ => None,
        }
    }

    /// What has to happen for something the user did with an item in this window. `inventory_place_of` says which place
    /// an address of another window is, for what is carried from there; `is_refining` that the refining window is open.
    pub fn request_of(&self, host: &InterfaceHost, event: &InterfaceEvent, items: &AlchemyItems, inventory_place_of: impl Fn(CellAddress) -> Option<ItemPlace>, is_refining: bool) -> Option<DragonSoulRequest> {
        match event {
            InterfaceEvent::ItemMoved { from, to, .. } => {
                let to = self.place_at(host, *to)?;
                self.request_of_move(self.place_at(host, *from).or_else(|| inventory_place_of(*from))?, to, items)
            }
            InterfaceEvent::ItemUsed(address) => {
                let place = self.place_at(host, *address)?;
                let AlchemyRole::Stone { stone, has_time_left } = items.role_at(place) else { return None };
                Some(if u32::from(place.window) == INVENTORY {
                    DragonSoulRequest::AskToTakeOff { from: place, to: ANY_FREE_CELL }
                } else if is_refining {
                    DragonSoulRequest::Refine { place }
                } else if has_time_left {
                    DragonSoulRequest::AskToWear { from: place, to: stone.worn_place(self.deck) }
                } else {
                    DragonSoulRequest::Tell { text_key: EXPIRED_KEY }
                })
            }
            InterfaceEvent::ItemDroppedOutside { from, .. } => self.place_at(host, *from).map(|place| if u32::from(place.window) == INVENTORY { DragonSoulRequest::RefuseWornDrop } else { DragonSoulRequest::AskToDrop { cell: place.cell } }),
            _ => None,
        }
    }

    /// What the window shows, in words (for runs without a window).
    pub fn summary(&self, host: &InterfaceHost) -> String {
        let active = self.active_deck.map_or_else(|| "etkin deste yok".to_owned(), |deck| format!("deste {} etkin", deck + 1));
        format!("{} · tür {} · sınıf {} · deste {} · {active}", if self.is_shown(host) { "açık" } else { "kapalı" }, self.kind + 1, self.grade + 1, self.deck + 1)
    }
}

impl ThemedScreen for DragonSoulScreen {
    fn refresh(&self, host: &mut InterfaceHost) {
        let title_key = KIND_TITLE_KEYS[self.kind];
        let kind_title = host.texts().get(title_key).unwrap_or(title_key).to_owned();
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        mark_chosen(view, &KIND_BUTTON_IDS, self.kind);
        mark_chosen(view, &GRADE_BUTTON_IDS, self.grade);
        mark_chosen(view, &DECK_BUTTON_IDS, self.deck);
        view.set_selected(ACTIVATE_BUTTON_ID, self.active_deck.is_some());
        view.set_text(KIND_TITLE_ID, kind_title);
        let is_held_back = |place: ItemPlace| self.expired_places.contains(&place) || self.refined_places.contains(&place);
        self.stones.write_part_dimming(view, self.bag_part(), |cell| is_held_back(stone_inventory_place(cell)));
        for part in self.worn_parts() {
            self.worn_stones.write_part_dimming(view, part, |cell| is_held_back(ItemPlace { window: INVENTORY as u8, cell }));
        }
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/dragon_soul_screen.rs"]
mod tests;
