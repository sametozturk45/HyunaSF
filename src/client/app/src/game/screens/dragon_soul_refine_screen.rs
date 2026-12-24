//! The window in which dragon stones are refined: what is refined (grade, step or strength), the stones and the
//! material that lie in it, what it costs, and what came out.
//!
//! This is the old client's `DragonSoulRefineWindow` (`uidragonsoul.py`). The alchemist opens it (a quest, over the
//! server); what may lie in it and what that means is [`crate::game::dragon_soul_refinement`]'s business. The items
//! stay in the inventory all the while: the window only names their places to the server.

use std::collections::HashSet;

use anyhow::Result;
use hyunasf_client::events::{DragonSoulRefineAnswer, ItemPlace};
use hyunasf_client::session::{DRAGON_SOUL_REFINE_CELL_COUNT, DragonSoulRefinement};
use hyunasf_ui::{CellAddress, InterfaceEvent, ScreenHandle, ScreenRole, SlotItem};

use super::ThemedScreen;
use super::alchemy_items::{AlchemyItem, AlchemyItems};
use super::item_cells::mark_chosen;
use super::money_screen::grouped_amount;
use crate::game::dragon_soul_refinement::{AutomaticRefinement, AutomaticStep, MATERIAL_CELL, StoneRefinement};
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// Name of the screen's theme files.
pub const SCREEN_NAME: &str = "dragon-soul-refine";
/// The cells the stones and the material are put into, and the one that shows what came out.
const MATERIALS_ID: &str = "materials";
const RESULT_ID: &str = "result";
/// The buttons that choose what is refined.
const MODE_BUTTON_IDS: [&str; 3] = ["grade-mode", "step-mode", "strength-mode"];
const MODES: [DragonSoulRefinement; 3] = [DragonSoulRefinement::Grade, DragonSoulRefinement::Step, DragonSoulRefinement::Strength];
/// What the refining costs.
const FEE_ID: &str = "fee";
const REFINE_BUTTON_ID: &str = "refine-button";
/// Refines the open box of the stone window batch by batch; `:selected` while it does. A theme may leave it out.
const AUTOMATIC_BUTTON_ID: &str = "automatic-button";
/// What the popup says when a cell that needs an item is empty.
const NOT_ENOUGH_MATERIAL_KEY: &str = "DRAGON_SOUL_NOT_ENOUGH_MATERIAL";
/// The icon that shows where the material of a strength goes.
const MATERIAL_HINT_ICON: &str = "icon/item/100300.tga";

/// What has to happen for something the user did in the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefineRequest {
    Refine { refinement: DragonSoulRefinement, cells: [Option<ItemPlace>; DRAGON_SOUL_REFINE_CELL_COUNT] },
    /// The user closed the window: the server has to know.
    Close,
    /// The popup tells the user the text of this key.
    Tell { text_key: &'static str },
    /// The chat tells the user the text of this key.
    Say { text_key: &'static str },
}

pub struct DragonSoulRefineScreen {
    handle: ScreenHandle,
    contents: StoneRefinement,
    /// The item that came out of the last refining, by its place and vnum.
    result: Option<(ItemPlace, u32)>,
    /// `None` while the user refines by hand.
    automatic: Option<AutomaticRefinement>,
    /// The items of the character, for the icons and tooltips of those that lie in the window.
    items: AlchemyItems,
    /// How many refinings the server has answered with a success and with a failure, for runs without a window.
    success_count: u32,
    failure_count: u32,
}

impl DragonSoulRefineScreen {
    /// What a theme has to give this screen.
    pub fn contract() -> ScreenContract {
        ScreenContract { screen_name: SCREEN_NAME, required_ids: MODE_BUTTON_IDS.into_iter().chain([MATERIALS_ID, RESULT_ID, FEE_ID, REFINE_BUTTON_ID]).collect() }
    }

    /// Reads the screen from the theme in use; it starts hidden and empty.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Window)?;
        host.desktop.set_shown(handle, false);
        let screen = Self { handle, contents: StoneRefinement::new(DragonSoulRefinement::Grade), result: None, automatic: None, items: AlchemyItems::default(), success_count: 0, failure_count: 0 };
        screen.refresh(host);
        Ok(screen)
    }

    pub fn is_shown(&self, host: &InterfaceHost) -> bool {
        host.desktop.is_shown(self.handle)
    }

    /// The places of the items that lie in the window.
    pub fn held_places(&self) -> HashSet<ItemPlace> {
        (0..DRAGON_SOUL_REFINE_CELL_COUNT).filter_map(|cell| self.contents.item_in(cell)).map(|item| item.place).collect()
    }

    /// Whether `address` is a cell of this window.
    pub fn is_cell_of_window(&self, address: CellAddress) -> bool {
        address.screen == self.handle
    }

    /// Empties the window and goes to `refinement`.
    fn start(&mut self, host: &mut InterfaceHost, refinement: DragonSoulRefinement) {
        (self.contents, self.result, self.automatic) = (StoneRefinement::new(refinement), None, None);
        self.refresh(host);
    }

    /// Hides the window without telling the server: the character has left the place it was opened at.
    pub fn withdraw(&mut self, host: &mut InterfaceHost) {
        self.start(host, DragonSoulRefinement::Grade);
        host.desktop.set_shown(self.handle, false);
    }

    /// Takes the character's items in: what has left its place in the inventory leaves the window, too.
    pub fn set_items(&mut self, host: &mut InterfaceHost, items: &AlchemyItems) {
        if self.items == *items {
            return;
        }
        self.items = items.clone();
        let is_there = |place: ItemPlace, vnum: u32| items.at(place).is_some_and(|item| item.shown.vnum == vnum);
        self.contents.keep_present(is_there);
        self.result = self.result.filter(|(place, vnum)| is_there(*place, *vnum));
        self.refresh(host);
    }

    /// What the server said about the refining.
    pub fn handle_answer(&mut self, host: &mut InterfaceHost, answer: DragonSoulRefineAnswer) {
        if answer == DragonSoulRefineAnswer::Opened {
            self.start(host, DragonSoulRefinement::Grade);
            host.desktop.set_shown(self.handle, true);
            return;
        }
        match answer {
            DragonSoulRefineAnswer::Succeeded(place) | DragonSoulRefineAnswer::Failed(place) => {
                if matches!(answer, DragonSoulRefineAnswer::Succeeded(_)) { self.success_count += 1 } else { self.failure_count += 1 }
                self.contents.clear();
                self.result = self.items.at(place).map(|item| (place, item.shown.vnum));
                if let Some(automatic) = &mut self.automatic {
                    automatic.was_answered();
                }
            }
            // Nothing was used up; going on by itself would only be refused again.
            DragonSoulRefineAnswer::Refused => (self.result, self.automatic) = (None, None),
            DragonSoulRefineAnswer::Opened => {}
        }
        self.refresh(host);
    }

    /// Puts the item at `place` into the window. Returns what the user has to be told when it does not belong there.
    pub fn put_item(&mut self, host: &mut InterfaceHost, place: ItemPlace) -> Option<RefineRequest> {
        match self.contents.put(self.items.refinement_item(place)) {
            Ok(is_put) => {
                if is_put {
                    self.result = None;
                    self.refresh(host);
                }
                None
            }
            Err(refusal) => Some(RefineRequest::Tell { text_key: refusal.text_key() }),
        }
    }

    /// Takes the item at `address` of this window out again.
    fn take_out(&mut self, host: &mut InterfaceHost, address: CellAddress) {
        let is_material = host.desktop.view(self.handle).and_then(|view| view.id_of(address.slots)) == Some(MATERIALS_ID);
        if is_material && self.contents.take_out(address.cell) {
            self.result = None;
            self.refresh(host);
        }
    }

    /// Asks for what lies in the window to be refined.
    fn refine(&self) -> RefineRequest {
        self.contents.complete_cells().map_or(RefineRequest::Tell { text_key: NOT_ENOUGH_MATERIAL_KEY }, |cells| RefineRequest::Refine { refinement: self.contents.refinement(), cells })
    }

    /// Acts on something the user did with the window itself: its buttons, closing it, taking an item out of it (a
    /// secondary click on it, or carrying it away). Events of other screens are ignored.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<RefineRequest> {
        match event {
            InterfaceEvent::ScreenHidden { screen } if *screen == self.handle => {
                self.start(host, DragonSoulRefinement::Grade);
                Some(RefineRequest::Close)
            }
            InterfaceEvent::ButtonClicked { screen, button } if *screen == self.handle => {
                let id = host.desktop.view(self.handle)?.id_of(*button)?.to_owned();
                if id == REFINE_BUTTON_ID {
                    return Some(self.refine());
                }
                if id == AUTOMATIC_BUTTON_ID {
                    self.automatic = if self.automatic.is_some() { None } else { Some(AutomaticRefinement::default()) };
                    self.refresh(host);
                } else if let Some(mode) = MODE_BUTTON_IDS.iter().position(|button_id| *button_id == id).map(|index| MODES[index]).filter(|mode| *mode != self.contents.refinement()) {
                    self.start(host, mode);
                }
                None
            }
            InterfaceEvent::ItemUsed(address) if address.screen == self.handle => {
                self.take_out(host, *address);
                None
            }
            InterfaceEvent::ItemMoved { from, to, .. } if from.screen == self.handle && to.screen != self.handle => {
                self.take_out(host, *from);
                None
            }
            InterfaceEvent::ItemDroppedOutside { from, .. } if from.screen == self.handle => {
                self.take_out(host, *from);
                None
            }
            _ => None,
        }
    }

    /// Goes on with the automatic refining, if it is on: the next batch of the open box of the stone window (`None`
    /// when that window is closed, which ends it).
    pub fn advance_automatic(&mut self, host: &mut InterfaceHost, now: f64, open_box: Option<(usize, Vec<ItemPlace>)>) -> Option<RefineRequest> {
        let automatic = self.automatic.as_mut()?;
        let step = match open_box {
            Some((grade, places)) => {
                let box_items: Vec<_> = places.into_iter().filter(|place| self.items.at(*place).is_some()).map(|place| self.items.refinement_item(place)).collect();
                automatic.advance(now, self.contents.refinement(), grade, &box_items)
            }
            None => AutomaticStep::Stop { text_key: None },
        };
        match step {
            AutomaticStep::Wait => None,
            AutomaticStep::Refine(batch) => {
                (self.contents, self.result) = (*batch, None);
                self.refresh(host);
                Some(self.refine())
            }
            AutomaticStep::Stop { text_key } => {
                self.automatic = None;
                self.refresh(host);
                text_key.map(|text_key| RefineRequest::Say { text_key })
            }
        }
    }

    /// What the window shows, in words (for runs without a window).
    pub fn summary(&self, host: &InterfaceHost) -> String {
        format!("{} · {:?} · {} eşya · ücret {} · {} başarılı · {} başarısız{}", if self.is_shown(host) { "açık" } else { "kapalı" }, self.contents.refinement(), self.held_places().len(), self.contents.fee(), self.success_count, self.failure_count, if self.automatic.is_some() { " · otomatik" } else { "" })
    }

    /// An item of the inventory as a cell of this window shows it: one of it, whatever its stack holds.
    fn slot_item(cell: usize, item: &AlchemyItem) -> SlotItem {
        SlotItem { height_cells: item.shown.height_cells, tooltip: item.shown.tooltip.clone(), ..SlotItem::new(cell, item.shown.icon_path.clone()) }
    }

    /// The cells the stones are put into: what lies in them, and in the empty ones that need an item a pale picture of
    /// what belongs there.
    fn material_cells(&self) -> Vec<SlotItem> {
        let hint_icon = |cell: usize| match self.contents.refinement() {
            DragonSoulRefinement::Strength => (cell == MATERIAL_CELL).then(|| MATERIAL_HINT_ICON.to_owned()),
            _ => (0..DRAGON_SOUL_REFINE_CELL_COUNT).find_map(|cell| self.contents.item_in(cell)).and_then(|item| self.items.at(item.place)).map(|item| item.shown.icon_path.clone()),
        };
        (0..self.contents.usable_cell_count())
            .filter_map(|cell| match self.contents.item_in(cell) {
                Some(held) => self.items.at(held.place).map(|item| Self::slot_item(cell, item)),
                None => hint_icon(cell).map(|icon| SlotItem { is_dimmed: true, ..SlotItem::new(cell, icon) }),
            })
            .collect()
    }
}

impl ThemedScreen for DragonSoulRefineScreen {
    fn refresh(&self, host: &mut InterfaceHost) {
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        mark_chosen(view, &MODE_BUTTON_IDS, MODES.iter().position(|mode| *mode == self.contents.refinement()).unwrap_or(0));
        view.set_selected(AUTOMATIC_BUTTON_ID, self.automatic.is_some());
        view.set_text(FEE_ID, format!("{} Yang", grouped_amount(self.contents.fee())));
        view.set_slot_items(MATERIALS_ID, self.material_cells());
        view.set_usable_cell_count(MATERIALS_ID, Some(self.contents.usable_cell_count()));
        view.set_slot_items(RESULT_ID, self.result.and_then(|(place, _)| self.items.at(place)).map(|item| Self::slot_item(0, item)).into_iter().collect());
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/dragon_soul_refine_screen.rs"]
mod tests;
