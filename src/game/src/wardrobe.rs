//! The wardrobe: a costume that is broken is gone for good and its look belongs to the character; a look the character
//! chooses is what everybody sees, whatever it really wears (HyunaSF; the original has no such system,
//! `docs/plans/wardrobe-system.md`).
//!
//! A look is **only** a look: bonuses, speed and the time of a costume come from the item that is worn, which this module
//! never touches. [`Wardrobe::dress`] puts the looks over the worn items just before the parts of the model are read
//! from them, and [`Wardrobe::shown_animal`] names the animal shown in the place of the mount or the pet.
//!
//! * body, hair, sash: shown with and without a costume underneath;
//! * weapon: one look for each kind of weapon, shown while a weapon of that kind is in the hand;
//! * mount, pet: shown while the real one is there.
//!
//! Everything in it goes when the character changes its sex ([`PlayerCharacter::empty_wardrobe`]).
//!
//! A game master has every look for its sex without breaking anything (decision of the project owner, 2026-12-31). That is read
//! from the item table whenever it is needed and never stored: a costume that is added to the table later is there as well,
//! and a character that is no game master any more is left with what it broke ([`PlayerCharacter::load_wardrobe`]).
//!
//! The client asks in command lines and is answered in lines it carries out ([`WardrobeCommand`], [`WardrobeRefusal`] and
//! the `*_line` functions); the module of the client with the same name describes all of them.
//!
//! Breaking takes two steps, because the db service has to delete the item and store the look as one:
//! [`PlayerCharacter::take_costume_to_break`] takes the item out of the inventory, so nothing else can happen to it, and
//! the answer either makes a look of it or brings it back ([`PlayerCharacter::return_costume`]). Until the db service
//! decided, the item is stored where it was: whoever loses the connection in between finds one of the two, never both.

use std::collections::{BTreeMap, BTreeSet};

use hyunasf_protocol::generated::constants::{COSTUME_ACCE, COSTUME_BODY, COSTUME_HAIR, COSTUME_MOUNT, COSTUME_WEAPON, ITEM_COSTUME, ITEM_WEAPON, WEAPON_BELL, WEAPON_BOW, WEAPON_CLAW, WEAPON_DAGGER, WEAPON_FAN, WEAPON_SWORD, WEAPON_TWO_HANDED};
use hyunasf_protocol::generated::tables::{ItemPos, ItemTable, PlayerItem};
use hyunasf_protocol::wardrobe::{BreakRefusal, ChosenLook, LookPreset, LookSlot, StoredWardrobe, WardrobeRequest};
use hyunasf_protocol::wire::WireCodec;

use crate::boot_tables::BootTables;
use crate::equipment::{self, COSTUME_LOOK_VALUE_INDEX, ListedCostumes, WornLook};
use crate::inventory::{self, ItemChange, WINDOW_EQUIPMENT, WINDOW_INVENTORY};
use crate::player_character::PlayerCharacter;
use crate::{mounts, pets};

/// How many presets a character keeps (decision of the project owner, 2026-12-31).
pub const MAXIMUM_PRESET_COUNT: u8 = 20;
/// The longest name of a preset, in characters; the client lets nobody type more.
pub const MAXIMUM_PRESET_NAME_LENGTH: usize = 16;
/// How many looks one line of the collection names.
const LOOKS_PER_LINE: usize = 50;
/// How the lines write that no look is shown.
const NO_LOOKS: &str = "-";
/// The word that takes every look off.
const EVERY_SLOT: &str = "all";

/// The kinds of weapon a look can be for (value 3 of the costume, sub type of the weapon).
const WEAPON_SLOTS: [(u32, LookSlot); 7] =
    [(WEAPON_SWORD, LookSlot::Sword), (WEAPON_DAGGER, LookSlot::Dagger), (WEAPON_BOW, LookSlot::Bow), (WEAPON_TWO_HANDED, LookSlot::TwoHanded), (WEAPON_BELL, LookSlot::Bell), (WEAPON_FAN, LookSlot::Fan), (WEAPON_CLAW, LookSlot::Claw)];

/// How the lines name a slot.
fn word_of(slot: LookSlot) -> &'static str {
    match slot {
        LookSlot::Body => "body",
        LookSlot::Hair => "hair",
        LookSlot::Sash => "sash",
        LookSlot::Mount => "mount",
        LookSlot::Pet => "pet",
        LookSlot::Sword => "sword",
        LookSlot::Dagger => "dagger",
        LookSlot::Bow => "bow",
        LookSlot::TwoHanded => "two-handed",
        LookSlot::Bell => "bell",
        LookSlot::Fan => "fan",
        LookSlot::Claw => "claw",
    }
}

fn slot_of_weapon_kind(kind: u32) -> Option<LookSlot> {
    WEAPON_SLOTS.iter().find(|(known, _)| *known == kind).map(|(_, slot)| *slot)
}

/// What the item is a look for; `None` for an item that cannot be broken.
pub fn slot_of_item(proto: &ItemTable) -> Option<LookSlot> {
    if pets::is_pet_item(proto) {
        return Some(LookSlot::Pet);
    }
    if u32::from(proto.kind) != ITEM_COSTUME {
        return None;
    }
    match u32::from(proto.sub_type) {
        COSTUME_BODY => Some(LookSlot::Body),
        COSTUME_HAIR => Some(LookSlot::Hair),
        COSTUME_ACCE => Some(LookSlot::Sash),
        COSTUME_MOUNT => Some(LookSlot::Mount),
        COSTUME_WEAPON => slot_of_weapon_kind(u32::try_from(proto.values[COSTUME_LOOK_VALUE_INDEX]).ok()?),
        _ => None,
    }
}

/// What a player asks of the wardrobe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WardrobeCommand {
    /// The costume `vnum` in this cell of the inventory window becomes a look.
    Break { cell: u16, vnum: u32 },
    Wear { vnum: u32 },
    /// `None`: every look.
    TakeOff { slot: Option<LookSlot> },
    SavePreset { name: String },
    WearPreset { number: u8 },
    DeletePreset { number: u8 },
}

/// The number at `position` of the words; `None` when it is missing or no number of this kind.
fn number<T: std::str::FromStr>(words: &[&str], position: usize) -> Option<T> {
    words.get(position)?.parse().ok()
}

/// Reading the words behind the command. The window of the client only sends what can be meant; anything else is refused
/// like something that is not there.
impl WardrobeCommand {
    pub fn read_break(words: &[&str]) -> Result<Self, WardrobeRefusal> {
        let (cell, vnum) = number(words, 0).zip(number(words, 1)).ok_or(WardrobeRefusal::Gone)?;
        Ok(Self::Break { cell, vnum })
    }

    pub fn read_wear(words: &[&str]) -> Result<Self, WardrobeRefusal> {
        Ok(Self::Wear { vnum: number(words, 0).ok_or(WardrobeRefusal::NotOwned)? })
    }

    pub fn read_take_off(words: &[&str]) -> Result<Self, WardrobeRefusal> {
        let word = words.first().copied().ok_or(WardrobeRefusal::NotOwned)?;
        let slot = LookSlot::ALL.into_iter().find(|slot| word_of(*slot) == word);
        if slot.is_none() && word != EVERY_SLOT {
            return Err(WardrobeRefusal::NotOwned);
        }
        Ok(Self::TakeOff { slot })
    }

    /// The name may have blanks; the words come with single ones between them.
    pub fn read_save_preset(words: &[&str]) -> Result<Self, WardrobeRefusal> {
        let name: String = words.join(" ").chars().filter(|character| !character.is_control()).take(MAXIMUM_PRESET_NAME_LENGTH).collect();
        let name = name.trim();
        if name.is_empty() { Err(WardrobeRefusal::PresetName) } else { Ok(Self::SavePreset { name: name.to_string() }) }
    }

    pub fn read_wear_preset(words: &[&str]) -> Result<Self, WardrobeRefusal> {
        Ok(Self::WearPreset { number: number(words, 0).ok_or(WardrobeRefusal::NotOwned)? })
    }

    pub fn read_delete_preset(words: &[&str]) -> Result<Self, WardrobeRefusal> {
        Ok(Self::DeletePreset { number: number(words, 0).ok_or(WardrobeRefusal::NotOwned)? })
    }
}

/// Why something is not done; the client has a sentence for each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WardrobeRefusal {
    /// The look is in the wardrobe already: such a costume is not broken.
    Owned,
    NotACostume,
    /// The costume is worn.
    Worn,
    /// The look is not for the class or the sex of the character; a costume of the other sex is not broken either.
    WrongWearer,
    /// The preset has no name.
    PresetName,
    /// The pet of the item is out.
    InUse,
    /// The costume is not in the cell any more.
    Gone,
    /// The look (or the preset) is not in the wardrobe.
    NotOwned,
    /// There is no room for another preset.
    PresetLimit,
    /// Not now: another window works on the items, the last costume is still being broken, or the wardrobe is not there.
    Busy,
}

impl WardrobeRefusal {
    pub fn line(self) -> String {
        let reason = match self {
            Self::Owned => "owned",
            Self::NotACostume => "not-a-costume",
            Self::Worn => "worn",
            Self::WrongWearer => "wrong-wearer",
            Self::PresetName => "preset-name",
            Self::InUse => "in-use",
            Self::Gone => "gone",
            Self::NotOwned => "not-owned",
            Self::PresetLimit => "preset-limit",
            Self::Busy => "busy",
        };
        format!("WardrobeRefused {reason}")
    }
}

impl From<BreakRefusal> for WardrobeRefusal {
    fn from(refusal: BreakRefusal) -> Self {
        match refusal {
            BreakRefusal::Owned => Self::Owned,
            BreakRefusal::Gone => Self::Gone,
            BreakRefusal::Failed => Self::Busy,
        }
    }
}

/// The looks that are shown, by what they take the place of.
type Looks = BTreeMap<LookSlot, u32>;

fn looks_text(looks: &Looks) -> String {
    if looks.is_empty() {
        return NO_LOOKS.to_string();
    }
    looks.iter().map(|(slot, vnum)| format!("{}={vnum}", word_of(*slot))).collect::<Vec<_>>().join(",")
}

fn chosen(looks: &Looks) -> Vec<ChosenLook> {
    looks.iter().map(|(slot, vnum)| ChosenLook { slot: *slot, vnum: *vnum }).collect()
}

fn looks_of(chosen: Vec<ChosenLook>) -> Looks {
    chosen.into_iter().map(|look| (look.slot, look.vnum)).collect()
}

/// The line that tells the client a costume was broken.
pub fn added_line(vnum: u32) -> String {
    format!("WardrobeAdded {vnum}")
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Preset {
    name: String,
    looks: Looks,
}

impl Preset {
    fn line(&self, number: u8) -> String {
        format!("WardrobePreset {number} {} {}", looks_text(&self.looks), self.name)
    }
}

/// What a player has in the wardrobe: the looks it collected, those it shows and its presets.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wardrobe {
    /// The costumes that were really broken.
    collected: BTreeSet<u32>,
    /// The wardrobe of a game master: every costume of the item table for the sex of the character counts as broken.
    has_every_look: bool,
    looks: Looks,
    presets: BTreeMap<u8, Preset>,
}

impl From<StoredWardrobe> for Wardrobe {
    fn from(stored: StoredWardrobe) -> Self {
        Self {
            collected: stored.collected.into_iter().collect(),
            has_every_look: false,
            looks: looks_of(stored.looks),
            presets: stored.presets.into_iter().map(|preset| (preset.number, Preset { name: preset.name, looks: looks_of(preset.looks) })).collect(),
        }
    }
}

/// What a change of the looks or presets leads to.
#[derive(Debug, Default)]
pub struct WardrobeStep {
    /// Lines for the client.
    pub lines: Vec<String>,
    /// What the db service has to store.
    pub request: Option<WardrobeRequest>,
    /// How the character looks now.
    pub change: ItemChange,
}

impl Wardrobe {
    /// Whether the costume was really broken; what a game master may show besides is in [`Self::has_look`].
    pub fn is_collected(&self, vnum: u32) -> bool {
        self.collected.contains(&vnum)
    }

    /// Whether the character may show the look of this costume.
    pub fn has_look(&self, vnum: u32, race: u16, tables: &BootTables) -> bool {
        self.is_collected(vnum) || tables.item(vnum).is_some_and(|proto| self.has_unbroken(proto, race))
    }

    /// Whether the look is there without a costume broken for it: for a game master, those for its sex, of every class
    /// (decision of the project owner, 2026-12-31).
    fn has_unbroken(&self, proto: &ItemTable, race: u16) -> bool {
        self.has_every_look && slot_of_item(proto).is_some() && equipment::is_for_sex_of(proto, race)
    }

    /// Every costume whose look is in the wardrobe, by number.
    fn available_looks(&self, race: u16, tables: Option<&BootTables>) -> BTreeSet<u32> {
        let mut available = self.collected.clone();
        if let Some(tables) = tables {
            available.extend(tables.items.values().filter(|proto| self.has_unbroken(proto, race)).map(|proto| proto.vnum));
        }
        available
    }

    /// Every line a client needs that knows nothing of the wardrobe yet.
    pub fn lines(&self, race: u16, tables: Option<&BootTables>) -> Vec<String> {
        let available: Vec<String> = self.available_looks(race, tables).iter().map(u32::to_string).collect();
        let mut lines = vec!["WardrobeClear".to_string()];
        lines.extend(available.chunks(LOOKS_PER_LINE).map(|vnums| format!("WardrobeItems {}", vnums.join(" "))));
        lines.push(self.looks_line());
        lines.extend(self.presets.iter().map(|(number, preset)| preset.line(*number)));
        lines
    }

    fn looks_line(&self) -> String {
        format!("WardrobeLook {}", looks_text(&self.looks))
    }

    /// The costume whose look is chosen for `slot`; `None` as well when it is not for this race (the character may have
    /// changed since) or no costume for this slot any more.
    fn look<'tables>(&self, slot: LookSlot, race: u16, tables: &'tables BootTables) -> Option<&'tables ItemTable> {
        tables.item(*self.looks.get(&slot)?).filter(|proto| slot_of_item(proto) == Some(slot) && equipment::check_race(proto, race).is_ok())
    }

    /// The worn items with the chosen looks in the place of the costumes. A weapon look only goes over a weapon of its kind;
    /// over another one the real costume is left, which has a rule of its own.
    pub fn dress<'tables>(&self, worn: WornLook<'tables>, race: u16, tables: &'tables BootTables) -> WornLook<'tables> {
        let look = |slot| self.look(slot, race, tables);
        let held = worn.weapon.filter(|weapon| u32::from(weapon.kind) == ITEM_WEAPON).and_then(|weapon| slot_of_weapon_kind(u32::from(weapon.sub_type)));
        WornLook {
            costume_body: look(LookSlot::Body).or(worn.costume_body),
            costume_hair: look(LookSlot::Hair).or(worn.costume_hair),
            costume_sash: look(LookSlot::Sash).or(worn.costume_sash),
            costume_weapon: held.and_then(look).or(worn.costume_weapon),
            ..worn
        }
    }

    /// The mob number of the animal shown in the place of the mount or the pet; `None` when no look is chosen or the mob
    /// table has no such animal.
    pub fn shown_animal(&self, slot: LookSlot, race: u16, tables: &BootTables) -> Option<u32> {
        let proto = self.look(slot, race, tables)?;
        let animal = if slot == LookSlot::Pet { pets::pet_vnum(proto) } else { mounts::animal_of(proto) };
        animal.filter(|vnum| tables.mobs.contains_key(vnum))
    }

    /// The costumes of the character list without those that were broken. The list keeps a costume that was taken
    /// off ([`ListedCostumes::after_wearing`]); a look must not stay there once it is not shown any more. What a game
    /// master has without breaking it does not count: a real costume of that kind may be listed. Its looks leave the list
    /// when they are taken off ([`PlayerCharacter::unlist_looks`]).
    pub fn without_looks(&self, listed: ListedCostumes) -> ListedCostumes {
        let kept = |vnum: u32| if self.is_collected(vnum) { 0 } else { vnum };
        ListedCostumes { body: kept(listed.body), hair: kept(listed.hair), weapon: kept(listed.weapon) }
    }

    /// Shows the look of a costume in its slot, in the place of the one before.
    fn choose(&mut self, vnum: u32, race: u16, tables: &BootTables) -> Result<(), WardrobeRefusal> {
        let proto = tables.item(vnum).filter(|_| self.has_look(vnum, race, tables)).ok_or(WardrobeRefusal::NotOwned)?;
        let slot = slot_of_item(proto).ok_or(WardrobeRefusal::NotACostume)?;
        equipment::check_race(proto, race).map_err(|_| WardrobeRefusal::WrongWearer)?;
        self.looks.insert(slot, vnum);
        Ok(())
    }

    /// Keeps the shown looks under `name`: in the place of the preset of that name, else under the lowest free number.
    fn save_preset(&mut self, name: String) -> Result<u8, WardrobeRefusal> {
        let same_name = self.presets.iter().find(|(_, preset)| preset.name == name).map(|(number, _)| *number);
        let number = same_name.or_else(|| (1..=MAXIMUM_PRESET_COUNT).find(|number| !self.presets.contains_key(number))).ok_or(WardrobeRefusal::PresetLimit)?;
        self.presets.insert(number, Preset { name, looks: self.looks.clone() });
        Ok(number)
    }
}

impl PlayerCharacter {
    /// The db service delivered the wardrobe. It comes before the items, which then dress the character
    /// ([`Self::equipment_loaded`]), and after the rank of the character is known ([`Self::set_gm_level`]).
    ///
    /// Looks and presets may hold what the character had only as a game master. Once it is none, it neither shows nor
    /// names them; they stay stored until the looks or the preset are stored again.
    pub fn load_wardrobe(&mut self, stored: StoredWardrobe) {
        let mut wardrobe = Wardrobe { has_every_look: self.gm_level().is_game_master(), ..stored.into() };
        self.unlist_looks(&wardrobe.looks);
        if !wardrobe.has_every_look {
            let Wardrobe { collected, looks, presets, .. } = &mut wardrobe;
            for looks in std::iter::once(looks).chain(presets.values_mut().map(|preset| &mut preset.looks)) {
                looks.retain(|_, vnum| collected.contains(vnum));
            }
        }
        self.wardrobe = Some(wardrobe);
    }

    /// Takes looks that are about to change out of the character list; those that are still shown come back with the next
    /// refresh of the gear.
    fn unlist_looks(&mut self, looks: &Looks) {
        self.unlist_costumes(|listed| looks.values().any(|vnum| *vnum == listed));
    }

    pub fn wardrobe(&self) -> Option<&Wardrobe> {
        self.wardrobe.as_ref()
    }

    /// The animal the wardrobe shows in the place of the pet.
    pub fn pet_look(&self, tables: &BootTables) -> Option<u32> {
        self.wardrobe.as_ref()?.shown_animal(LookSlot::Pet, self.job_index(), tables)
    }

    /// Carries out everything but the breaking of a costume.
    pub fn change_looks(&mut self, command: &WardrobeCommand, tables: &BootTables) -> Result<WardrobeStep, WardrobeRefusal> {
        let (player_id, race) = (self.player_id(), self.job_index());
        let wardrobe = self.wardrobe.as_mut().ok_or(WardrobeRefusal::Busy)?;
        let looks_before = wardrobe.looks.clone();
        match command {
            WardrobeCommand::Break { .. } => return Err(WardrobeRefusal::Busy),
            WardrobeCommand::Wear { vnum } => wardrobe.choose(*vnum, race, tables)?,
            WardrobeCommand::TakeOff { slot: Some(slot) } => {
                wardrobe.looks.remove(slot);
            }
            WardrobeCommand::TakeOff { slot: None } => wardrobe.looks.clear(),
            WardrobeCommand::SavePreset { name } => {
                let number = wardrobe.save_preset(name.clone())?;
                let preset = LookPreset { number, name: name.clone(), looks: chosen(&wardrobe.looks) };
                return Ok(WardrobeStep { lines: vec![wardrobe.presets[&number].line(number)], request: Some(WardrobeRequest::KeepPreset { player_id, preset }), ..WardrobeStep::default() });
            }
            WardrobeCommand::WearPreset { number } => wardrobe.looks = wardrobe.presets.get(number).ok_or(WardrobeRefusal::NotOwned)?.looks.clone(),
            WardrobeCommand::DeletePreset { number } => {
                // One that is not there is gone as well: the client learns it either way.
                let request = wardrobe.presets.remove(number).map(|_| WardrobeRequest::DeletePreset { player_id, number: *number });
                return Ok(WardrobeStep { lines: vec![format!("WardrobePresetRemoved {number}")], request, ..WardrobeStep::default() });
            }
        }
        let mut step = WardrobeStep { lines: vec![wardrobe.looks_line()], ..WardrobeStep::default() };
        if wardrobe.looks != looks_before {
            step.request = Some(WardrobeRequest::KeepLooks { player_id, looks: chosen(&wardrobe.looks) });
            self.unlist_looks(&looks_before);
            step.change = self.finish_equipment_change(ItemChange::default(), Some(tables));
        }
        Ok(step)
    }

    /// Takes the costume out of the inventory so that it can be broken; the client sees it go. Nothing is stored: that is
    /// up to the db service.
    pub fn take_costume_to_break(&mut self, cell: u16, vnum: u32, tables: &BootTables) -> Result<(PlayerItem, ItemChange), WardrobeRefusal> {
        let wardrobe = self.wardrobe.as_ref().ok_or(WardrobeRefusal::Busy)?;
        let slot = inventory::slot_of_client_cell(&ItemPos { window_type: WINDOW_INVENTORY, cell }).ok_or(WardrobeRefusal::Gone)?;
        let item = self.inventory.get(slot).filter(|item| item.vnum == vnum).ok_or(WardrobeRefusal::Gone)?;
        let proto = tables.item(vnum).filter(|proto| slot_of_item(proto).is_some()).ok_or(WardrobeRefusal::NotACostume)?;
        if slot.0 == WINDOW_EQUIPMENT {
            return Err(WardrobeRefusal::Worn);
        }
        if wardrobe.has_look(vnum, self.job_index(), tables) {
            return Err(WardrobeRefusal::Owned);
        }
        // One of another class may be collected: only the sex counts (decision of the project owner, 2026-12-31).
        if !equipment::is_for_sex_of(proto, self.job_index()) {
            return Err(WardrobeRefusal::WrongWearer);
        }
        if pets::is_pet_item(proto) && self.active_pet_item == Some(item.id) {
            return Err(WardrobeRefusal::InUse);
        }
        if self.inventory.is_offered(item) {
            return Err(WardrobeRefusal::Busy);
        }
        let item = self.inventory.take(slot).ok_or(WardrobeRefusal::Gone)?;
        Ok((item, ItemChange { packets: vec![inventory::item_delete_packet(slot).to_wire_bytes()], ..ItemChange::default() }))
    }

    /// The character changed its sex: the collection, the looks and the presets are gone (decision of the project owner,
    /// 2026-12-31), and what it really wears is seen again. A game master has every look again at once. The db service is told even when the wardrobe never came.
    pub fn empty_wardrobe(&mut self, tables: Option<&BootTables>) -> WardrobeStep {
        let mut step = WardrobeStep { request: Some(WardrobeRequest::Empty { player_id: self.player_id() }), ..WardrobeStep::default() };
        let Some(wardrobe) = &mut self.wardrobe else { return step };
        let empty = Wardrobe { has_every_look: wardrobe.has_every_look, ..Wardrobe::default() };
        let looks = std::mem::take(&mut wardrobe.looks);
        self.unlist_looks(&looks);
        step.change = self.finish_equipment_change(ItemChange::default(), tables);
        // The collection goes last: the character list lets go of a look only while that is known as collected.
        step.lines = empty.lines(self.job_index(), tables);
        self.wardrobe = Some(empty);
        step
    }

    /// The costume was broken: its look is in the wardrobe from now on.
    pub fn collect_look(&mut self, vnum: u32) {
        if let Some(wardrobe) = &mut self.wardrobe {
            wardrobe.collected.insert(vnum);
        }
    }

    /// The costume was not broken: it lies where it lay. When something else lies there by now, it goes to the first free
    /// place, and to the ground when there is none.
    pub fn return_costume(&mut self, item: PlayerItem, tables: &BootTables) -> ItemChange {
        let size = inventory::item_size(&item, Some(tables));
        if self.inventory.fits(item.pos, size, &[], Some(tables)) {
            let change = ItemChange { packets: vec![inventory::item_set_packet(&item, Some(tables)).to_wire_bytes()], ..ItemChange::default() };
            self.inventory.put(item);
            return change;
        }
        match tables.item(item.vnum).and_then(|proto| self.inventory.first_free_place_for(proto, item.vnum, Some(tables))) {
            Some(place) => self.take_over_item(item, place, tables),
            None => ItemChange { destroys: vec![item.id], to_ground: vec![item], ..ItemChange::default() },
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/wardrobe.rs"]
mod tests;
