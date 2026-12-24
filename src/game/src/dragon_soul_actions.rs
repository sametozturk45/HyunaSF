//! What a character does with its dragon soul stones (original `char_dragonsoul.cpp`, and the parts of `DSManager` and
//! `CHARACTER::MoveItem` / `UseItemEx` that change the inventory): wearing and taking them out, running a deck, filling
//! and draining them, refining. The rules are in [`crate::dragon_soul`].
//!
//! Which deck runs is not stored on its own: the effect list says it ([`dragon_soul::DECK_AFFECTS`]), as for the
//! client. A stone that works has its active socket set, and only those add to the points.

use hyunasf_protocol::generated::common_packets::AffectElement;
use hyunasf_protocol::generated::constants::{DS_SUB_HEADER_REFINE_FAIL, DS_SUB_HEADER_REFINE_FAIL_INVALID_MATERIAL, DS_SUB_HEADER_REFINE_SUCCEED, EXTRACT_DRAGON_HEART, EXTRACT_DRAGON_SOUL, ITEM_EXTRACT};
use hyunasf_protocol::generated::tables::PlayerItem;
use hyunasf_protocol::wire::WireCodec;

use crate::affects::Affect;
use crate::auto_recovery::INFINITE_AFFECT_DURATION;
use crate::boot_tables::BootTables;
use crate::chat;
use crate::dragon_soul::{self, DECK_AFFECTS, DECK_COUNT, RefineKind, RefineOffering, SOCKET_ACTIVE, SOCKET_CHARGE, SOCKET_REMAINING_SECONDS};
use crate::inventory::{self, ItemChange, Slot, WINDOW_DRAGON_SOUL, WINDOW_EQUIPMENT, WINDOW_INVENTORY};
use crate::item_attributes::DRAGON_SOUL_CHANGE_SCROLL_VNUM;
use crate::item_ids::ItemIdAllocator;
use crate::player_character::PlayerCharacter;
use crate::point_types::POINT_NONE;

/// A working stone tells the client and the db service about its time at least this often (original
/// `timer_based_on_wear_expire_event`).
const TIME_REPORT_SECONDS: i32 = 60;

/// An effect of the alchemy: nothing but a mark that never ends.
fn alchemy_affect(kind: u32) -> Affect {
    Affect::plain(kind, POINT_NONE as u8, 0, INFINITE_AFFECT_DURATION)
}

/// Whether an effect is one of the alchemy's (they are the ones that are stored, and the player cannot click them away).
pub fn is_alchemy_affect(kind: u32) -> bool {
    kind == dragon_soul::AFFECT_QUALIFIED || DECK_AFFECTS.contains(&kind)
}

impl PlayerCharacter {
    /// The deck that runs (original `DragonSoul_GetActiveDeck`).
    pub fn active_deck(&self) -> Option<usize> {
        DECK_AFFECTS.iter().position(|kind| self.has_affect(*kind))
    }

    /// The effects of the alchemy that run now, for the db service.
    pub fn alchemy_affect_kinds(&self) -> Vec<u32> {
        std::iter::once(dragon_soul::AFFECT_QUALIFIED).chain(DECK_AFFECTS).filter(|kind| self.has_affect(*kind)).collect()
    }

    /// Original `DragonSoul_GiveQualification`: the packets for the client (none when the character has it already).
    pub fn qualify_for_alchemy(&mut self) -> Vec<Vec<u8>> {
        self.add_affect(alchemy_affect(dragon_soul::AFFECT_QUALIFIED)).unwrap_or_default()
    }

    /// The stored effects arrived (original `LoadAffect` and `DragonSoul_Initialize`): the deck that ran runs again.
    pub fn resume_alchemy(&mut self, stored: &[AffectElement], tables: &BootTables) -> ItemChange {
        let mut change = ItemChange::default();
        if stored.iter().any(|affect| affect.kind == dragon_soul::AFFECT_QUALIFIED) {
            change.packets.extend(self.qualify_for_alchemy());
        }
        if let Some(deck) = DECK_AFFECTS.iter().position(|kind| stored.iter().any(|affect| affect.kind == *kind)) {
            let points_before = self.points_packet().to_wire_bytes();
            let started = self.start_deck(deck, tables);
            self.gear_resumed(Some(tables));
            change.append(self.finish_equipment_change_since(started, &points_before, Some(tables)));
        }
        change
    }

    /// Before the items are shown after login no stone works yet, whatever was stored (original `DragonSoul_Initialize`).
    pub(crate) fn rest_loaded_stones(&mut self) {
        for slot in worn_stone_slots() {
            if let Some(mut item) = self.inventory.take(slot) {
                item.sockets[SOCKET_ACTIVE] = 0;
                self.inventory.put(item);
            }
        }
    }

    /// Original `DragonSoul_ActivateDeck`: the other deck stops, the stones of this one with time left work. A deck
    /// that runs already, or one there is not, changes nothing.
    pub fn activate_deck(&mut self, deck: usize, tables: &BootTables) -> ItemChange {
        if deck >= DECK_COUNT || self.active_deck() == Some(deck) {
            return ItemChange::default();
        }
        let change = self.start_deck(deck, tables);
        self.finish_equipment_change(change, Some(tables))
    }

    /// The stones of the deck start to work; the points still have to follow.
    fn start_deck(&mut self, deck: usize, tables: &BootTables) -> ItemChange {
        let mut change = self.stop_stones(tables);
        change.packets.extend(self.add_affect(alchemy_affect(DECK_AFFECTS[deck])).unwrap_or_default());
        for cell in dragon_soul::deck_cells(deck) {
            let slot = (WINDOW_EQUIPMENT, cell);
            let has_time = self.inventory.get(slot).is_some_and(|item| tables.item(item.vnum).is_some_and(|proto| dragon_soul::has_time_left(item, proto)));
            if has_time {
                self.set_stone_active(slot, true, tables, &mut change);
            }
        }
        change
    }

    /// Original `DragonSoul_DeactivateAll`.
    pub fn deactivate_decks(&mut self, tables: &BootTables) -> ItemChange {
        let change = self.stop_stones(tables);
        self.finish_equipment_change(change, Some(tables))
    }

    /// Every stone stops and no deck runs; the points still have to follow.
    fn stop_stones(&mut self, tables: &BootTables) -> ItemChange {
        let mut change = ItemChange::default();
        for slot in worn_stone_slots() {
            if self.inventory.get(slot).is_some_and(dragon_soul::is_active) {
                self.set_stone_active(slot, false, tables, &mut change);
            }
        }
        for kind in DECK_AFFECTS {
            change.packets.extend(self.remove_affects_of(kind));
        }
        change
    }

    fn set_stone_active(&mut self, slot: Slot, is_active: bool, tables: &BootTables, change: &mut ItemChange) {
        let Some(mut item) = self.inventory.take(slot) else { return };
        item.sockets[SOCKET_ACTIVE] = i32::from(is_active);
        // The time of a stone is counted from the moment it starts to work.
        self.stone_clocks.remove(&slot.1);
        self.lay_item(item, tables, change);
    }

    /// Puts an item on its place, tells the client and stores it.
    fn lay_item(&mut self, item: PlayerItem, tables: &BootTables, change: &mut ItemChange) {
        change.packets.push(inventory::item_set_packet(&item, Some(tables)).to_wire_bytes());
        self.inventory.put(item.clone());
        change.saves.push(item);
    }

    /// When the last working stone is gone or empty the deck stops (original `RefreshDragonSoulState`).
    fn stop_deck_without_stones(&mut self, change: &mut ItemChange) {
        if !worn_stone_slots().any(|slot| self.inventory.get(slot).is_some_and(dragon_soul::is_active)) {
            for kind in DECK_AFFECTS {
                change.packets.extend(self.remove_affects_of(kind));
            }
        }
    }

    /// One second of wearing for the stones that work. Their time is written down every minute and when it is up: the
    /// stone stops then, it is not lost.
    pub fn stone_tick(&mut self, tables: &BootTables) -> ItemChange {
        let mut change = ItemChange::default();
        let mut has_stopped = false;
        for slot in worn_stone_slots() {
            let Some(item) = self.inventory.get(slot).filter(|item| dragon_soul::is_active(item)) else { continue };
            if !tables.item(item.vnum).is_some_and(dragon_soul::wears_down) {
                continue;
            }
            let remaining = item.sockets[SOCKET_REMAINING_SECONDS];
            let worn_seconds = self.stone_clocks.entry(slot.1).or_insert(0);
            *worn_seconds += 1;
            if *worn_seconds < remaining.min(TIME_REPORT_SECONDS) {
                continue;
            }
            let left = (remaining - *worn_seconds).max(0);
            self.stone_clocks.remove(&slot.1);
            let mut item = self.inventory.take(slot).expect("the stone was just found");
            item.sockets[SOCKET_REMAINING_SECONDS] = left;
            if left == 0 {
                item.sockets[SOCKET_ACTIVE] = 0;
                has_stopped = true;
            }
            self.lay_item(item, tables, &mut change);
        }
        if !has_stopped {
            return change;
        }
        self.stop_deck_without_stones(&mut change);
        self.finish_equipment_change(change, Some(tables))
    }

    /// Moves a stone from or to a place of the alchemy (original `MoveItem`): into its cell of a deck, out of it, or
    /// within its box. Anything else, and anything that is no stone, stays where it is.
    pub(crate) fn move_stone(&mut self, from: Slot, to: Slot, tables: &BootTables) -> ItemChange {
        let Some(item) = self.inventory.get(from).cloned() else { return ItemChange::default() };
        let Some(proto) = tables.item(item.vnum).filter(|proto| dragon_soul::is_stone(proto)) else { return ItemChange::default() };
        match (from.0, to.0) {
            // Off the deck: when the place it is dragged to is none for it, it finds one by itself.
            (WINDOW_EQUIPMENT, _) => self.take_stone_out(from, Some(to), None, tables),
            (WINDOW_DRAGON_SOUL, WINDOW_EQUIPMENT) => {
                let Some(deck) = dragon_soul::deck_of_wear_cell(to.1) else { return ItemChange::default() };
                if self.inventory.get(to).is_some() {
                    return ItemChange { info_line: Some(dragon_soul::DECK_CELL_TAKEN_LINE), ..ItemChange::default() };
                }
                if dragon_soul::wear_cell(deck, proto.sub_type) != to.1 {
                    return ItemChange::default();
                }
                // In the deck that runs it starts to work at once.
                let works = self.active_deck() == Some(deck) && dragon_soul::has_time_left(&item, proto);
                let change = self.relocate_stone(from, to, works, tables);
                self.finish_equipment_change(change, Some(tables))
            }
            (WINDOW_DRAGON_SOUL, WINDOW_DRAGON_SOUL) if self.stone_fits(&item, to, tables) => self.relocate_stone(from, to, false, tables),
            _ => ItemChange::default(),
        }
    }

    fn relocate_stone(&mut self, from: Slot, to: Slot, is_active: bool, tables: &BootTables) -> ItemChange {
        let mut change = ItemChange::default();
        let Some(mut item) = self.inventory.take(from) else { return change };
        (item.window, item.pos) = to;
        item.sockets[SOCKET_ACTIVE] = i32::from(is_active);
        change.packets.push(inventory::item_delete_packet(from).to_wire_bytes());
        self.lay_item(item, tables, &mut change);
        change
    }

    /// Whether a stone may be laid on a place of the stone inventory: a free cell of its box.
    fn stone_fits(&self, item: &PlayerItem, to: Slot, tables: &BootTables) -> bool {
        to.0 == WINDOW_DRAGON_SOUL && self.inventory.get(to).is_none() && tables.item(item.vnum).and_then(|proto| dragon_soul::box_cells(proto, item.vnum)).is_some_and(|cells| cells.contains(&to.1))
    }

    /// Takes a worn stone out (original `PullOut`): onto `target` when that is a free cell of its box, else onto the
    /// first one. It always works; the extractor, when one is used, is used up.
    pub(crate) fn take_stone_out(&mut self, worn: Slot, target: Option<Slot>, extractor: Option<Slot>, tables: &BootTables) -> ItemChange {
        let Some(item) = self.inventory.get(worn).cloned() else { return ItemChange::default() };
        let Some(proto) = tables.item(item.vnum) else { return ItemChange::default() };
        let place = target.filter(|target| self.stone_fits(&item, *target, tables)).or_else(|| self.inventory.first_free_stone_cell(proto, item.vnum).map(|cell| (WINDOW_DRAGON_SOUL, cell)));
        let Some(place) = place else { return ItemChange { info_line: Some(dragon_soul::NO_ROOM_LINE), ..ItemChange::default() } };
        let mut change = self.relocate_stone(worn, place, false, tables);
        self.stone_clocks.remove(&worn.1);
        change.info_line = Some(dragon_soul::TAKEN_OUT_LINE);
        if let Some(extractor) = extractor {
            change.append(self.use_up_one(extractor, tables));
        }
        if dragon_soul::is_active(&item) {
            self.stop_deck_without_stones(&mut change);
        }
        self.finish_equipment_change(change, Some(tables))
    }

    /// Takes one off the stack at a place.
    fn use_up_one(&mut self, slot: Slot, tables: &BootTables) -> ItemChange {
        let mut change = ItemChange::default();
        let Some(mut item) = self.inventory.take(slot) else { return change };
        if item.count <= 1 {
            change.destroys.push(item.id);
            change.packets.push(inventory::item_delete_packet(slot).to_wire_bytes());
        } else {
            item.count -= 1;
            self.lay_item(item, tables, &mut change);
        }
        change
    }

    /// Original `UseItemEx` for the items of the alchemy put on something: the extractors, the chargers and the change
    /// scroll. `None` when the used item is none of them.
    pub(crate) fn use_alchemy_item(&mut self, used: Slot, target: Slot, tables: &BootTables, item_ids: &ItemIdAllocator, random: &mut fastrand::Rng) -> Option<ItemChange> {
        let used_item = self.inventory.get(used)?.clone();
        let used_proto = tables.item(used_item.vnum)?;
        let target_item = self.inventory.get(target).cloned();
        let stone = target_item.as_ref().and_then(|item| Some((item, tables.item(item.vnum)?))).filter(|(_, proto)| dragon_soul::is_stone(proto));
        if u32::from(used_proto.kind) == ITEM_EXTRACT {
            let Some((stone, _)) = stone.filter(|_| used.0 == WINDOW_INVENTORY) else { return Some(ItemChange::default()) };
            return Some(match u32::from(used_proto.sub_type) {
                EXTRACT_DRAGON_SOUL if target.0 == WINDOW_EQUIPMENT => self.take_stone_out(target, None, Some(used), tables),
                EXTRACT_DRAGON_HEART => self.drain_stone(stone, used, used_proto.values[0], tables, item_ids, random),
                _ => ItemChange::default(),
            });
        }
        if let Some(charge) = dragon_soul::time_charge(&used_item, used_proto) {
            let Some((stone, proto)) = stone.filter(|_| used.0 == WINDOW_INVENTORY) else { return Some(ItemChange::default()) };
            let Some(gained) = dragon_soul::seconds_gained(stone.sockets[SOCKET_REMAINING_SECONDS], proto, charge) else {
                return Some(ItemChange { info_line: Some(dragon_soul::NOT_CHARGED_LINE), ..ItemChange::default() });
            };
            let line = chat::chat_packet(chat::CHAT_TYPE_INFO, 0, self.empire(), &format!("[LS;1093;{gained}]"));
            let mut change = ItemChange { packets: vec![line], ..ItemChange::default() };
            // A worn stone that had run out does not start to work by this: its deck has to be started again (original).
            change.append(self.replace_target_item(target, tables, |item| item.sockets[SOCKET_REMAINING_SECONDS] += gained));
            change.append(self.use_up_one(used, tables));
            return Some(change);
        }
        // On anything but a stone the change scroll is refused like every other bonus scroll.
        let (stone, _) = stone.filter(|_| used_item.vnum == DRAGON_SOUL_CHANGE_SCROLL_VNUM && used.0 == WINDOW_INVENTORY)?;
        let refused = |line| Some(ItemChange { info_line: Some(line), ..ItemChange::default() });
        if target.0 == WINDOW_EQUIPMENT {
            return refused(dragon_soul::TAKE_IT_OFF_FIRST_LINE);
        }
        let Some(bonuses) = dragon_soul::changed_bonuses(stone.vnum, &tables.dragon_soul, random) else { return refused(dragon_soul::NOTHING_TO_CHANGE_LINE) };
        let mut change = self.replace_target_item(target, tables, |item| item.attr = bonuses);
        change.info_line = Some(dragon_soul::CHANGED_LINE);
        change.append(self.use_up_one(used, tables));
        Some(change)
    }

    /// Original `ExtractDragonHeart`: the stone and one extractor are used up; with luck a dragon heart comes out.
    fn drain_stone(&mut self, stone: &PlayerItem, extractor: Slot, extractor_bonus: i32, tables: &BootTables, item_ids: &ItemIdAllocator, random: &mut fastrand::Rng) -> ItemChange {
        let slot = (stone.window, stone.pos);
        if slot.0 == WINDOW_EQUIPMENT {
            return ItemChange { info_line: Some(dragon_soul::WORN_STONE_NOT_DRAINED_LINE), ..ItemChange::default() };
        }
        let charge = dragon_soul::drained_charge(stone.vnum, extractor_bonus, &tables.dragon_soul, random);
        let mut change = self.use_up_one(slot, tables);
        change.append(self.use_up_one(extractor, tables));
        change.info_line = Some(if charge.is_some() { dragon_soul::DRAINED_LINE } else { dragon_soul::DRAIN_FAILED_LINE });
        if let Some(charge) = charge {
            let mut heart = inventory::new_item(dragon_soul::DRAGON_HEART_VNUM, 1, Some(tables));
            heart.sockets[SOCKET_CHARGE] = charge;
            change.append(self.give_made_item(heart, item_ids, Some(tables)));
        }
        change
    }

    /// Original `DoRefineGrade` / `DoRefineStep` / `DoRefineStrength`: what is in the places of the refine window is
    /// refined. The answer for the client is the last packet, after the item it points at.
    pub fn refine_stones(&mut self, kind: RefineKind, slots: &[Slot], tables: &BootTables, item_ids: &ItemIdAllocator, random: &mut fastrand::Rng) -> ItemChange {
        let offerings: Vec<RefineOffering> = slots.iter().filter_map(|slot| self.inventory.get(*slot)).filter_map(|item| Some(RefineOffering { item, proto: tables.item(item.vnum)? })).collect();
        let outcome = match dragon_soul::refine(kind, &offerings, i64::from(self.gold()), &tables.dragon_soul, random) {
            Ok(outcome) => outcome,
            Err(refusal) => return ItemChange { info_line: refusal.line, packets: vec![dragon_soul::window_packet(refusal.answer, refusal.item)], ..ItemChange::default() },
        };
        // A stone the item table does not have cannot come out (the original stopped here too, without an answer).
        if let Some(result) = outcome.result.as_ref().filter(|result| tables.item(result.vnum).is_none()) {
            tracing::warn!(vnum = result.vnum, "the item table does not have the refined stone, nothing is refined");
            return ItemChange { packets: vec![dragon_soul::window_packet(DS_SUB_HEADER_REFINE_FAIL_INVALID_MATERIAL, None)], ..ItemChange::default() };
        }
        self.add_gold(-outcome.fee);
        let mut change = ItemChange { info_line: Some(outcome.line), packets: vec![self.points_packet().to_wire_bytes()], ..ItemChange::default() };
        for slot in &outcome.used {
            change.append(self.use_up_one(*slot, tables));
        }
        let mut place = None;
        if let Some(result) = outcome.result {
            let mut stone = inventory::new_item_with_bonuses(result.vnum, 1, Some(tables), crate::item_attributes::NewItemBonuses::Addon, random);
            if let Some(bonuses) = result.bonuses {
                stone.attr = bonuses;
            }
            let given = self.give_made_item(stone, item_ids, Some(tables));
            place = given.saves.last().map(|item| (item.window, item.pos));
            change.append(given);
        }
        change.packets.push(dragon_soul::window_packet(if outcome.has_succeeded { DS_SUB_HEADER_REFINE_SUCCEED } else { DS_SUB_HEADER_REFINE_FAIL }, place));
        change
    }

    /// The stones in the stone inventory (original `/ds_list`): cell, item id and the name as the bytes of the item table.
    pub fn stone_list(&self, tables: Option<&BootTables>) -> Vec<Vec<u8>> {
        self.inventory
            .items_of_window(WINDOW_DRAGON_SOUL)
            .map(|item| {
                let name = tables.and_then(|tables| tables.item(item.vnum)).map(|proto| proto.locale_name.as_bytes().to_vec()).unwrap_or_default();
                [format!("cell : {}, name : ", item.pos).as_bytes(), &name, format!(", id : {}", item.id).as_bytes()].concat()
            })
            .collect()
    }
}

/// The places of the worn stones, both decks.
fn worn_stone_slots() -> impl Iterator<Item = Slot> {
    (0..DECK_COUNT).flat_map(dragon_soul::deck_cells).map(|cell| (WINDOW_EQUIPMENT, cell))
}

#[cfg(test)]
#[path = "../../../tests/unit/game/dragon_soul_actions.rs"]
mod tests;
