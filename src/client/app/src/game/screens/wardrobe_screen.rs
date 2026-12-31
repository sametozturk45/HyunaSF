//! The wardrobe window: the looks the player keeps, the ones that are shown, and the presets. HyunaSF's own; the rules and
//! the lines it is asked with are in [`crate::game::wardrobe`].
//!
//! | The user | What happens |
//! |---|---|
//! | clicks a look (either button) | it is shown; one that is shown already is taken off |
//! | clicks one of the places of the shown looks | that look is taken off |
//! | clicks the break button | the pointer becomes the pincers: the next costume clicked in the inventory is to be broken |
//! | clicks a preset | all its looks are shown at once, and no others |
//! | types a name and clicks the save button (or presses Enter) | the shown looks are kept as a preset |
//!
//! What a theme has to give it: a button for each category ([`CATEGORY_BUTTONS`]), the cells of the looks
//! ([`LOOKS_ID`], 10 columns and 6 rows) with the buttons that turn their pages, a slot for the shown look of each category
//! ([`SHOWN_LOOK_SLOTS`]), [`BREAK_BUTTON_ID`] (its style's `pointer-image` is the pincers) and for the presets the list
//! [`PRESETS_ID`], [`PRESET_NAME_ID`] and [`SAVE_PRESET_BUTTON_ID`]. The list's row template is [`PRESET_TEMPLATE`], a button
//! with the text [`PRESET_TITLE_CLASS`] and a button [`DELETE_CLASS`] in it.
//!
//! The screen changes nothing by itself: what the user wants comes back as a [`WardrobeRequest`].

use anyhow::Result;
use hyunasf_assets::formats::motion::player_motion_table::PlayerRace;
use hyunasf_ui::{CellAddress, ElementId, InputRule, InterfaceEvent, ListRow, ScreenHandle, ScreenRole, ScrollBarParts, SlotItem, TooltipLine};

use super::ThemedScreen;
use super::item_cells::mark_chosen;
use crate::game::item_tooltip::line_class;
use crate::game::wardrobe::{CostumeTraits, LookSlot, MAXIMUM_PRESET_NAME_LENGTH, NAMELESS_PRESET_TEXT, UNKNOWN_WARDROBE_TEXT, WRONG_WEARER_TEXT, Wardrobe, WardrobeCategory, WardrobeNotice, WardrobeWish, preset_name};
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// Name of the screen's theme files.
pub const SCREEN_NAME: &str = "wardrobe";
/// The buttons that choose the category, in the order of [`WardrobeCategory::ALL`].
const CATEGORY_BUTTONS: [&str; WardrobeCategory::ALL.len()] = ["category-body", "category-hair", "category-weapon", "category-sash", "category-mount", "category-pet"];
/// The places of the looks that are shown, in the same order.
const SHOWN_LOOK_SLOTS: [&str; WardrobeCategory::ALL.len()] = ["look-body", "look-hair", "look-weapon", "look-sash", "look-mount", "look-pet"];
/// The looks of the open category, one page of them.
const LOOKS_ID: &str = "looks";
const PREVIOUS_PAGE_BUTTON_ID: &str = "previous-page-button";
const NEXT_PAGE_BUTTON_ID: &str = "next-page-button";
/// Begins and ends the breaking; selected in between.
const BREAK_BUTTON_ID: &str = "break-button";
const PRESETS_ID: &str = "presets";
const PRESET_NAME_ID: &str = "preset-name";
const SAVE_PRESET_BUTTON_ID: &str = "save-preset-button";
/// A theme may leave these out: "2 / 5", not shown while there is one page; how many looks there are; takes every look off;
/// says why there is nothing to see; there only while a costume is to be broken; the scroll bar of the presets.
const PAGE_NUMBER_ID: &str = "page-number";
const LOOK_COUNT_ID: &str = "look-count";
const TAKE_ALL_OFF_BUTTON_ID: &str = "take-all-off-button";
const EMPTY_TEXT_ID: &str = "empty-text";
const BREAK_HINT_ID: &str = "break-hint";
const PRESET_SCROLL_BAR: ScrollBarParts<'static> = ScrollBarParts { bar: "preset-scroll-bar", handle: "preset-scroll-bar-handle", up_button: Some("preset-scroll-bar-up"), down_button: Some("preset-scroll-bar-down") };

/// The first class of the presets' row template, and the classes of the parts in it.
const PRESET_TEMPLATE: &str = "preset";
const PRESET_TITLE_CLASS: &str = "title";
const DELETE_CLASS: &str = "delete";
/// On the row of the preset whose looks are shown.
const SHOWN_CLASS: &str = "shown";

const EMPTY_CATEGORY_TEXT: &str = "Burada henüz görünüm yok. Bir kostüm kırarak ekleyebilirsin.";

/// What has to happen for something the user did in the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WardrobeRequest {
    Ask(WardrobeWish),
    /// Nothing is asked of the server; the player is told why.
    Tell(&'static str),
    /// The pointer became the pincers: the player has to see the costumes now.
    ChooseCostume,
}

/// What the window has to know about the character.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WardrobeWearer {
    pub race: Option<PlayerRace>,
    /// The kind of the weapon in hand (`WEAPON_*`).
    pub held_weapon: Option<u32>,
}

pub struct WardrobeScreen {
    handle: ScreenHandle,
    wardrobe: Wardrobe,
    wearer: WardrobeWearer,
    category: WardrobeCategory,
    page: usize,
    is_breaking: bool,
    /// What stands in the input, so that another theme shows it too.
    typed_name: String,
}

impl WardrobeScreen {
    /// What a theme has to give this screen.
    pub fn contract() -> ScreenContract {
        let others = [LOOKS_ID, PREVIOUS_PAGE_BUTTON_ID, NEXT_PAGE_BUTTON_ID, BREAK_BUTTON_ID, PRESETS_ID, PRESET_NAME_ID, SAVE_PRESET_BUTTON_ID];
        ScreenContract { screen_name: SCREEN_NAME, required_ids: CATEGORY_BUTTONS.into_iter().chain(SHOWN_LOOK_SLOTS).chain(others).collect() }
    }

    /// Reads the screen from the theme in use; it starts hidden.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Window)?;
        host.desktop.set_shown(handle, false);
        let screen = Self { handle, wardrobe: Wardrobe::default(), wearer: WardrobeWearer::default(), category: WardrobeCategory::default(), page: 0, is_breaking: false, typed_name: String::new() };
        screen.refresh(host);
        Ok(screen)
    }

    pub fn wardrobe(&self) -> &Wardrobe {
        &self.wardrobe
    }

    pub fn is_shown(&self, host: &InterfaceHost) -> bool {
        host.desktop.is_shown(self.handle)
    }

    /// Shows the window when it is hidden, hides it when it is shown.
    pub fn toggle(&mut self, host: &mut InterfaceHost) {
        let is_shown = self.is_shown(host);
        host.desktop.set_shown(self.handle, !is_shown);
        self.set_breaking(host, false);
    }

    /// Whether the next costume clicked is to be broken.
    pub fn is_breaking(&self) -> bool {
        self.is_breaking
    }

    /// Makes the pointer the pincers, or gives it its own look back.
    pub fn set_breaking(&mut self, host: &mut InterfaceHost, is_breaking: bool) {
        if self.is_breaking != is_breaking {
            self.is_breaking = is_breaking;
            self.refresh(host);
        }
    }

    /// Takes in what the server said ([`Wardrobe::apply`]).
    pub fn apply(&mut self, host: &mut InterfaceHost, notice: &WardrobeNotice, traits_of: impl Fn(u32) -> Option<CostumeTraits>) -> Vec<u32> {
        self.remember_typed_name(host);
        let unknown = self.wardrobe.apply(notice, traits_of);
        // A costume that was just broken is shown where it went.
        if let WardrobeNotice::Added(vnum) = notice
            && let Some(category) = self.wardrobe.traits(*vnum).map(|traits| traits.slot.category())
        {
            self.category = category;
            let page_count = self.wardrobe.page_count(category);
            self.page = (0..page_count).find(|page| self.wardrobe.page(category, *page).iter().any(|look| look.vnum == *vnum)).unwrap_or_default();
        }
        self.refresh(host);
        unknown
    }

    /// Forgets the wardrobe of a character that left and closes the window; the server tells it anew.
    pub fn withdraw(&mut self, host: &mut InterfaceHost) {
        host.desktop.set_shown(self.handle, false);
        (self.wardrobe, self.is_breaking, self.typed_name) = (Wardrobe::default(), false, String::new());
        self.refresh(host);
    }

    /// Keeps the window up to date: called every frame. Returns what picking a look up means (it is chosen, not carried).
    pub fn update(&mut self, host: &mut InterfaceHost, wearer: WardrobeWearer) -> Option<WardrobeRequest> {
        self.remember_typed_name(host);
        if self.wearer != wearer {
            self.wearer = wearer;
            self.refresh(host);
        }
        let picked = host.desktop.carried_item().map(|carried| carried.from).filter(|from| from.screen == self.handle)?;
        host.desktop.let_go_of_carried_item();
        self.request_of_look(host, picked)
    }

    /// Before anything is written into the parts: what the user typed since the last time must not be written over.
    fn remember_typed_name(&mut self, host: &InterfaceHost) {
        if let Some(typed) = host.desktop.view(self.handle).and_then(|view| view.text(PRESET_NAME_ID))
            && typed != self.typed_name
        {
            self.typed_name = typed.to_owned();
        }
    }

    /// What a click on the look at `address` means.
    fn request_of_look(&self, host: &InterfaceHost, address: CellAddress) -> Option<WardrobeRequest> {
        let id = host.desktop.view((address.screen == self.handle).then_some(self.handle)?)?.id_of(address.slots)?;
        let take_off = |slot: LookSlot| WardrobeRequest::Ask(WardrobeWish::TakeOff { slot: Some(slot) });
        if let Some(index) = SHOWN_LOOK_SLOTS.iter().position(|slot_id| *slot_id == id) {
            return self.wardrobe.look_of(WardrobeCategory::ALL[index], self.wearer.held_weapon).map(|(slot, _)| take_off(slot));
        }
        let look = self.wardrobe.page(self.category, self.page).into_iter().find(|look| id == LOOKS_ID && look.cell == address.cell)?;
        Some(if self.wardrobe.is_shown(look.vnum) {
            take_off(look.traits.slot)
        } else if look.traits.suits(self.wearer.race) {
            WardrobeRequest::Ask(WardrobeWish::Wear { vnum: look.vnum })
        } else {
            WardrobeRequest::Tell(WRONG_WEARER_TEXT)
        })
    }

    /// The looks shown now are to be kept under the name in the input.
    fn save_preset(&mut self, host: &mut InterfaceHost) -> WardrobeRequest {
        let Some(name) = preset_name(&self.typed_name) else { return WardrobeRequest::Tell(NAMELESS_PRESET_TEXT) };
        self.typed_name = String::new();
        host.desktop.release_keyboard(self.handle);
        self.refresh(host);
        WardrobeRequest::Ask(WardrobeWish::SavePreset { name })
    }

    /// What a click on a part of a row of the presets means.
    fn request_of_preset(&self, host: &InterfaceHost, button: ElementId) -> Option<WardrobeRequest> {
        let view = host.desktop.view(self.handle)?;
        let (_, row_number) = view.list_row_of(button).filter(|(list_id, _)| *list_id == PRESETS_ID)?;
        let number = self.wardrobe.presets().nth(row_number)?.number;
        Some(WardrobeRequest::Ask(if view.is_inside_class(button, DELETE_CLASS) { WardrobeWish::DeletePreset { number } } else { WardrobeWish::WearPreset { number } }))
    }

    /// Acts on something the user did; events of other screens are ignored. Returns what has to happen for it, if anything.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<WardrobeRequest> {
        if event.screen() != self.handle {
            return None;
        }
        self.remember_typed_name(host);
        match event {
            InterfaceEvent::ScreenHidden { .. } => {
                self.set_breaking(host, false);
                None
            }
            InterfaceEvent::ItemUsed(address) | InterfaceEvent::ItemLookRequested(address) => self.request_of_look(host, *address),
            InterfaceEvent::InputAccepted { .. } => Some(self.save_preset(host)),
            InterfaceEvent::ButtonClicked { button, .. } => {
                let Some(id) = host.desktop.view(self.handle)?.id_of(*button).map(str::to_owned) else { return self.request_of_preset(host, *button) };
                match id.as_str() {
                    SAVE_PRESET_BUTTON_ID => return Some(self.save_preset(host)),
                    TAKE_ALL_OFF_BUTTON_ID => return (!self.wardrobe.looks().is_empty()).then_some(WardrobeRequest::Ask(WardrobeWish::TakeOff { slot: None })),
                    BREAK_BUTTON_ID => {
                        self.set_breaking(host, !self.is_breaking);
                        return self.is_breaking.then_some(WardrobeRequest::ChooseCostume);
                    }
                    PREVIOUS_PAGE_BUTTON_ID => self.page = self.page.saturating_sub(1),
                    NEXT_PAGE_BUTTON_ID => self.page = (self.page + 1).min(self.wardrobe.page_count(self.category) - 1),
                    id => {
                        let index = CATEGORY_BUTTONS.iter().position(|button_id| *button_id == id)?;
                        (self.category, self.page) = (WardrobeCategory::ALL[index], 0);
                    }
                }
                self.refresh(host);
                None
            }
            _ => None,
        }
    }

    /// What the tooltip says about a look: its name and what a click does. The bonuses of the costume it came from are left
    /// out, for the look gives none.
    fn tooltip(&self, vnum: u32, traits: &CostumeTraits) -> Vec<TooltipLine> {
        let click = if self.wardrobe.is_shown(vnum) {
            TooltipLine::classed("Kuşanıldı; çıkarmak için tıkla", line_class::POSITIVE)
        } else if traits.suits(self.wearer.race) {
            TooltipLine::classed("Kuşanmak için tıkla", line_class::NORMAL)
        } else {
            TooltipLine::classed(WRONG_WEARER_TEXT, line_class::NEGATIVE)
        };
        vec![TooltipLine::classed(traits.name.clone(), line_class::TITLE), click, TooltipLine::classed("Yalnız görünüm, bonus vermez", line_class::DESCRIPTION)]
    }

    fn slot_item(&self, cell: usize, vnum: u32, traits: &CostumeTraits) -> SlotItem {
        SlotItem { height_cells: traits.height_cells as u32, tooltip: self.tooltip(vnum, traits), ..SlotItem::new(cell, traits.icon_path.clone()) }
    }

    /// The window in words, for runs without one.
    pub fn summary(&self, host: &InterfaceHost) -> String {
        if !self.wardrobe.is_known() {
            return format!("{} · sunucudan bilgi gelmedi", if self.is_shown(host) { "açık" } else { "kapalı" });
        }
        let looks: Vec<String> = self.wardrobe.looks().iter().map(|(slot, vnum)| format!("{slot:?} {vnum}")).collect();
        let presets: Vec<&str> = self.wardrobe.presets().map(|preset| preset.name.as_str()).collect();
        format!("{} · {:?} sayfa {}/{} · {} görünüm · kuşanılan [{}] · şablonlar [{}]{}", if self.is_shown(host) { "açık" } else { "kapalı" }, self.category, self.page + 1, self.wardrobe.page_count(self.category), self.wardrobe.collected_count(), looks.join(", "), presets.join(", "), if self.is_breaking { " · kerpeten" } else { "" })
    }
}

impl ThemedScreen for WardrobeScreen {
    fn refresh(&self, host: &mut InterfaceHost) {
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        let category_index = WardrobeCategory::ALL.iter().position(|category| *category == self.category).unwrap_or_default();
        mark_chosen(view, &CATEGORY_BUTTONS, category_index);
        let page = self.wardrobe.page(self.category, self.page);
        let empty_text = if self.wardrobe.is_known() { EMPTY_CATEGORY_TEXT } else { UNKNOWN_WARDROBE_TEXT };
        view.set_text(EMPTY_TEXT_ID, empty_text);
        view.set_hidden(EMPTY_TEXT_ID, !page.is_empty());
        view.set_slot_items(LOOKS_ID, page.iter().map(|look| SlotItem { is_marked: self.wardrobe.is_shown(look.vnum), is_dimmed: !look.traits.suits(self.wearer.race), ..self.slot_item(look.cell, look.vnum, look.traits) }).collect());
        let page_count = self.wardrobe.page_count(self.category);
        for id in [PREVIOUS_PAGE_BUTTON_ID, NEXT_PAGE_BUTTON_ID, PAGE_NUMBER_ID] {
            view.set_hidden(id, page_count <= 1);
        }
        view.set_disabled(PREVIOUS_PAGE_BUTTON_ID, self.page == 0);
        view.set_disabled(NEXT_PAGE_BUTTON_ID, self.page + 1 >= page_count);
        view.set_text(PAGE_NUMBER_ID, format!("{} / {page_count}", self.page + 1));
        view.set_text(LOOK_COUNT_ID, format!("{} görünüm", self.wardrobe.collected_count()));
        for (category, id) in WardrobeCategory::ALL.into_iter().zip(SHOWN_LOOK_SLOTS) {
            let look = self.wardrobe.look_of(category, self.wearer.held_weapon).and_then(|(_, vnum)| Some(self.slot_item(0, vnum, self.wardrobe.traits(vnum)?)));
            view.set_slot_items(id, look.into_iter().collect());
        }
        view.set_disabled(TAKE_ALL_OFF_BUTTON_ID, self.wardrobe.looks().is_empty());
        view.set_selected(BREAK_BUTTON_ID, self.is_breaking);
        view.set_hidden(BREAK_HINT_ID, !self.is_breaking);
        view.set_input_rule(PRESET_NAME_ID, InputRule { maximum_length: MAXIMUM_PRESET_NAME_LENGTH, ..InputRule::default() });
        view.set_text(PRESET_NAME_ID, self.typed_name.clone());
        view.bind_scroll_bar(PRESETS_ID, PRESET_SCROLL_BAR);
        view.set_list_rows(PRESETS_ID, self.wardrobe.presets().map(|preset| ListRow::new(PRESET_TEMPLATE).with_text(PRESET_TITLE_CLASS, preset.name.clone()).with_class(SHOWN_CLASS, self.wardrobe.is_preset_shown(preset))).collect());
        if self.is_breaking {
            host.desktop.set_pointer_look(Some((self.handle, BREAK_BUTTON_ID)));
        } else {
            host.desktop.set_pointer_look(None);
        }
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/wardrobe_screen.rs"]
mod tests;
