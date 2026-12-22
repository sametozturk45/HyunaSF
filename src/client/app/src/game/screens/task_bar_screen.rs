//! The task bar along the bottom edge: the quick slot bar and the buttons that open the windows.
//!
//! This is the old client's `uitaskbar.py` (`TaskBar.py`), as far as the client has what its parts show. The
//! quick slot bar has eight slots, in two groups of four (the number keys and the first function keys), and four
//! pages of them. A slot points at an item of the inventory or at a skill: carrying one of those onto a slot
//! puts it there, a secondary click (or the slot's key) uses it, carrying it to another slot lets the two change
//! places, and putting it down on the world empties the slot. The bar itself changes nothing: everything comes
//! back as a [`TaskBarRequest`], and the slots show what the server answers.
//!
//! The gauges show how full the character's hit points and spell points are and how far it is on its way to the
//! next level: the logic says the share ([`TaskBarGauges`]), the theme what a gauge of that share looks like.
//!
//! The buttons that choose what the mouse buttons do are a screen of their own ([`super::mouse_buttons_screen`]); the ones
//! a theme draws here stay hidden.
//!
//! Not here yet: the stamina gauge, the recovery bars behind the gauges, and the chat, messenger, system, pet and
//! experience lock buttons (they are drawn and do nothing).

use anyhow::Result;
use hyunasf_ui::{CellAddress, InterfaceEvent, ScreenHandle, ScreenRole, SlotItem, TooltipLine};

use super::ThemedScreen;
use crate::game::quick_slots::{QUICK_SLOT_PAGE_COUNT, QUICK_SLOTS_PER_PAGE, page_after, position_of};
use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// Name of the screen's theme files.
pub const SCREEN_NAME: &str = "task-bar";

/// The slot parts of the quick slot bar, first group first; together their cells are the slots of a page.
const QUICK_SLOT_PART_IDS: [&str; 2] = ["quick-slot-1", "quick-slot-2"];
/// How many slots of a page each slot part holds.
const QUICK_SLOTS_PER_PART: usize = QUICK_SLOTS_PER_PAGE / QUICK_SLOT_PART_IDS.len();
/// The buttons that go to the page before and to the one after.
const PREVIOUS_PAGE_BUTTON_ID: &str = "quick-page-up-button";
const NEXT_PAGE_BUTTON_ID: &str = "quick-page-down-button";
/// Shows which page is open: it carries the page's number as its text and the page's class
/// ([`PAGE_CLASSES`]), for a theme that shows the number as a picture.
const PAGE_NUMBER_ID: &str = "quick-page-number";
pub const PAGE_CLASSES: [&str; QUICK_SLOT_PAGE_COUNT] = ["page-1", "page-2", "page-3", "page-4"];
/// The buttons that show and hide the character window and the inventory.
const CHARACTER_BUTTON_ID: &str = "character-button";
const INVENTORY_BUTTON_ID: &str = "inventory-button";
/// The gauges of the character's hit points and spell points; a theme may leave them out.
const HIT_POINTS_GAUGE_ID: &str = "hp-gauge";
const SPELL_POINTS_GAUGE_ID: &str = "sp-gauge";
/// The gauges of the experience the character has gathered for its next level, first quarter first: the old
/// client shows the way to the next level as four marks that fill one after the other; a theme may leave them out.
pub const EXPERIENCE_GAUGE_COUNT: usize = 4;
const EXPERIENCE_GAUGE_IDS: [&str; EXPERIENCE_GAUGE_COUNT] = ["exp-gauge-01", "exp-gauge-02", "exp-gauge-03", "exp-gauge-04"];
/// Parts of things that are not here yet and would look wrong left as the theme draws them (marks that stand for
/// an amount, shown full: the recovery bars, the event gauges), and of what another screen shows (the mouse buttons); a
/// theme may leave them out. They stay hidden.
const NEVER_SHOWN_IDS: [&str; 6] = ["left-mouse-button", "right-mouse-button", "rampage-gauge", "rampage-gauge2", "hp-recovery-gauge-bar", "sp-recovery-gauge-bar"];

/// How full each of the experience gauges is for a character that has `experience` of the `next_experience` its
/// next level takes (`TaskBar.SetExperience`, with its whole number arithmetic: a quarter is the whole divided by
/// four without the remainder). A character whose next level takes nothing has empty gauges.
pub fn experience_shares(experience: i64, next_experience: i64) -> [f32; EXPERIENCE_GAUGE_COUNT] {
    let next_experience = next_experience.max(0);
    let experience = experience.clamp(0, next_experience);
    let quarter = next_experience / EXPERIENCE_GAUGE_COUNT as i64;
    if quarter == 0 {
        return [0.0; EXPERIENCE_GAUGE_COUNT];
    }
    let full_gauge_count = (experience / quarter).min(EXPERIENCE_GAUGE_COUNT as i64) as usize;
    std::array::from_fn(|gauge| match gauge.cmp(&full_gauge_count) {
        std::cmp::Ordering::Less => 1.0,
        std::cmp::Ordering::Equal => (experience % quarter) as f32 / quarter as f32,
        std::cmp::Ordering::Greater => 0.0,
    })
}

/// How full the gauges of the task bar are, each from 0 (empty) to 1 (full).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TaskBarGauges {
    pub hit_points_share: f32,
    pub spell_points_share: f32,
    /// One share for each of the experience gauges ([`experience_shares`]).
    pub experience_shares: [f32; EXPERIENCE_GAUGE_COUNT],
}

impl TaskBarGauges {
    /// The gauges of a character with these points; a character without a maximum has empty gauges. Its
    /// experience is told apart ([`Self::with_experience`]).
    pub fn of_points(hit_points: i64, maximum_hit_points: i64, spell_points: i64, maximum_spell_points: i64) -> Self {
        let share = |points: i64, maximum: i64| if maximum > 0 { (points.max(0) as f32 / maximum as f32).min(1.0) } else { 0.0 };
        Self { hit_points_share: share(hit_points, maximum_hit_points), spell_points_share: share(spell_points, maximum_spell_points), experience_shares: [0.0; EXPERIENCE_GAUGE_COUNT] }
    }

    /// The same gauges for a character that has `experience` of the `next_experience` its next level takes.
    pub fn with_experience(self, experience: i64, next_experience: i64) -> Self {
        Self { experience_shares: experience_shares(experience, next_experience), ..self }
    }
}

impl Default for TaskBarGauges {
    /// Hit points and spell points full, as the theme draws them before anything is known; no experience.
    fn default() -> Self {
        Self { hit_points_share: 1.0, spell_points_share: 1.0, experience_shares: [0.0; EXPERIENCE_GAUGE_COUNT] }
    }
}

/// What a slot of the quick slot bar shows.
#[derive(Debug, Clone, PartialEq)]
pub struct ShownQuickSlot {
    pub icon_path: String,
    /// Written on the icon: how many of the item there are, how far the skill is trained.
    pub count_text: Option<String>,
    pub tooltip: Vec<TooltipLine>,
    /// Stands out: an item that is working right now (a potion that refills by itself and is switched on).
    pub is_marked: bool,
    /// How much of its rest a skill still has before it can be used again: 1 right after its use, 0 when ready.
    pub rest_share: f32,
}

/// What the slots of the open page show, first slot first; `None` for a slot that shows nothing.
pub type QuickSlotSheet = [Option<ShownQuickSlot>; QUICK_SLOTS_PER_PAGE];

/// What the user asks for on the task bar. Slots are named by their position in the server's table
/// ([`crate::game::quick_slots`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskBarRequest {
    /// Use what the slot points at.
    UseQuickSlot { position: u8 },
    /// Something of another screen (an item of the inventory, a skill of the character window) was put down on
    /// the slot: the slot is to point at it.
    FillQuickSlot { position: u8, from: CellAddress },
    /// Two slots are to change places.
    SwapQuickSlots { first: u8, second: u8 },
    /// The slot is to point at nothing.
    ClearQuickSlot { position: u8 },
    /// Show the character window when it is hidden, hide it when it is shown.
    ToggleCharacter,
    /// The same for the inventory.
    ToggleInventory,
}

pub struct TaskBarScreen {
    handle: ScreenHandle,
    /// The page of the quick slot bar that is open, counted from 0.
    page: usize,
    sheet: QuickSlotSheet,
    gauges: TaskBarGauges,
}

impl TaskBarScreen {
    /// What a theme has to give this screen.
    pub fn contract() -> ScreenContract {
        ScreenContract { screen_name: SCREEN_NAME, required_ids: QUICK_SLOT_PART_IDS.into_iter().chain([PREVIOUS_PAGE_BUTTON_ID, NEXT_PAGE_BUTTON_ID, PAGE_NUMBER_ID, CHARACTER_BUTTON_ID, INVENTORY_BUTTON_ID]).collect() }
    }

    /// Reads the screen from the theme in use. It is a fixture: always there while the game is played, never in
    /// front of a window, and the Escape key does not close it.
    pub fn open(host: &mut InterfaceHost) -> Result<Self> {
        let contract = Self::contract();
        let handle = host.open_screen(contract.screen_name, &contract.required_ids, ScreenRole::Fixture)?;
        let screen = Self { handle, page: 0, sheet: QuickSlotSheet::default(), gauges: TaskBarGauges::default() };
        screen.refresh(host);
        Ok(screen)
    }

    /// The page of the quick slot bar that is open, counted from 0.
    pub fn page(&self) -> usize {
        self.page
    }

    /// Opens the page `page` of the quick slot bar (the old client's Shift + number); a page the bar does not
    /// have is ignored. The slots show the new page's contents once they are told ([`Self::set_sheet`]).
    pub fn select_page(&mut self, host: &mut InterfaceHost, page: usize) {
        if page < QUICK_SLOT_PAGE_COUNT && page != self.page {
            self.page = page;
            // What the slots showed belongs to the page before.
            self.sheet = QuickSlotSheet::default();
            self.refresh(host);
        }
    }

    /// Shows these contents in the slots of the open page.
    pub fn set_sheet(&mut self, host: &mut InterfaceHost, sheet: QuickSlotSheet) {
        if self.sheet != sheet {
            self.sheet = sheet;
            self.refresh(host);
        }
    }

    /// Shows how full the character's hit points and spell points are.
    pub fn set_gauges(&mut self, host: &mut InterfaceHost, gauges: TaskBarGauges) {
        if self.gauges != gauges {
            self.gauges = gauges;
            self.refresh(host);
        }
    }

    /// The position in the server's table of the slot `slot_of_page` of the open page (what the slot's key
    /// names).
    pub fn position_of_slot(&self, slot_of_page: usize) -> Option<u8> {
        position_of(self.page, slot_of_page)
    }

    /// The position in the server's table of the quick slot at `address`; `None` when that is no cell of the
    /// quick slot bar.
    fn position_at(&self, host: &InterfaceHost, address: CellAddress) -> Option<u8> {
        let view = host.desktop.view((address.screen == self.handle).then_some(self.handle)?)?;
        let id = view.id_of(address.slots)?;
        let part = QUICK_SLOT_PART_IDS.iter().position(|part_id| *part_id == id)?;
        self.position_of_slot((address.cell < QUICK_SLOTS_PER_PART).then_some(part * QUICK_SLOTS_PER_PART + address.cell)?)
    }

    /// What something put down on a slot of the bar means (`AddQuickSlot`): one of the bar's own slots changes
    /// places with it, anything else is what the slot is to point at.
    fn request_of_move(&self, host: &InterfaceHost, from: CellAddress, to: CellAddress) -> Option<TaskBarRequest> {
        let position = self.position_at(host, to)?;
        Some(match self.position_at(host, from) {
            Some(carried_position) => TaskBarRequest::SwapQuickSlots { first: carried_position, second: position },
            None => TaskBarRequest::FillQuickSlot { position, from },
        })
    }

    fn request_of_click(&mut self, host: &mut InterfaceHost, id: &str) -> Option<TaskBarRequest> {
        match id {
            PREVIOUS_PAGE_BUTTON_ID => self.select_page(host, page_after(self.page, -1)),
            NEXT_PAGE_BUTTON_ID => self.select_page(host, page_after(self.page, 1)),
            CHARACTER_BUTTON_ID => return Some(TaskBarRequest::ToggleCharacter),
            INVENTORY_BUTTON_ID => return Some(TaskBarRequest::ToggleInventory),
            _ => {}
        }
        None
    }

    /// Acts on something the user did; events of other screens are ignored, except for what was carried from one
    /// of them onto the bar. Returns what has to happen for it, if anything.
    pub fn handle_event(&mut self, host: &mut InterfaceHost, event: &InterfaceEvent) -> Option<TaskBarRequest> {
        match event {
            InterfaceEvent::ButtonClicked { screen, button } if *screen == self.handle => {
                let id = host.desktop.view(self.handle).and_then(|view| view.id_of(*button)).map(str::to_owned)?;
                self.request_of_click(host, &id)
            }
            InterfaceEvent::ItemUsed(address) => self.position_at(host, *address).map(|position| TaskBarRequest::UseQuickSlot { position }),
            InterfaceEvent::ItemMoved { from, to, .. } => self.request_of_move(host, *from, *to),
            InterfaceEvent::ItemDroppedOutside { from, .. } => self.position_at(host, *from).map(|position| TaskBarRequest::ClearQuickSlot { position }),
            _ => None,
        }
    }
}

impl ThemedScreen for TaskBarScreen {
    fn refresh(&self, host: &mut InterfaceHost) {
        let Some(view) = host.desktop.view_mut(self.handle) else { return };
        for (part, part_id) in QUICK_SLOT_PART_IDS.into_iter().enumerate() {
            let slots_of_part = self.sheet.iter().skip(part * QUICK_SLOTS_PER_PART).take(QUICK_SLOTS_PER_PART).enumerate();
            let items = slots_of_part.filter_map(|(cell, shown)| {
                let shown = shown.as_ref()?;
                Some(SlotItem { count_text: shown.count_text.clone(), tooltip: shown.tooltip.clone(), is_marked: shown.is_marked, rest_share: shown.rest_share, ..SlotItem::new(cell, shown.icon_path.clone()) })
            });
            view.set_slot_items(part_id, items.collect());
        }
        view.set_text(PAGE_NUMBER_ID, (self.page + 1).to_string());
        for (page, class) in PAGE_CLASSES.into_iter().enumerate() {
            view.set_class(PAGE_NUMBER_ID, class, page == self.page);
        }
        view.set_filled_share(HIT_POINTS_GAUGE_ID, self.gauges.hit_points_share);
        view.set_filled_share(SPELL_POINTS_GAUGE_ID, self.gauges.spell_points_share);
        for (id, share) in EXPERIENCE_GAUGE_IDS.into_iter().zip(self.gauges.experience_shares) {
            view.set_filled_share(id, share);
        }
        for id in NEVER_SHOWN_IDS {
            view.set_hidden(id, true);
        }
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/task_bar_screen.rs"]
mod tests;
