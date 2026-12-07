//! Using items by double click (original `CHARACTER::UseItem`): what each kind of usable item does.
//!
//! Strategy pattern: every kind of usable item (`ITEM_USE` with a sub type) has a handler that knows its effect;
//! the registry finds the handler by type and sub type. The character decides nothing about potions or books -
//! adding a new kind of item means adding a handler and registering it.

use std::collections::HashMap;

use hyunasf_protocol::generated::constants::{ITEM_USE, USE_ABILITY_UP, USE_POTION};
use hyunasf_protocol::generated::game_to_client::SpecialEffect;
use hyunasf_protocol::generated::headers::game_to_client;
use hyunasf_protocol::generated::tables::{ItemTable, PlayerItem};
use hyunasf_protocol::wire::WireCodec;

use crate::affects::{self, Affect, AFFECT_UNIQUE_ABILITY};
use crate::player_character::PlayerCharacter;

/// Special effect numbers of the client (original `SE_*`).
const EFFECT_HIT_POINTS_UP: u8 = 1;
const EFFECT_SPELL_POINTS_UP: u8 = 2;

/// What using an item did.
#[derive(Debug, Default)]
pub struct UseEffects {
    /// One item of the stack is used up.
    pub consume_one: bool,
    /// Effects every player in sight sees on the character (`GC_SPECIAL_EFFECT`).
    pub shown_to_all: Vec<Vec<u8>>,
    /// Packets only the user gets (affect list, point changes).
    pub own_packets: Vec<Vec<u8>>,
}

/// The result of an attempt to use an item.
#[derive(Debug)]
pub enum UseResult {
    Used(UseEffects),
    /// Nothing happens; the line (a locale string) tells the player why, when there is a reason to tell.
    Refused(Option<&'static str>),
}

pub trait ItemUseHandler: Send + Sync {
    fn apply(&self, character: &mut PlayerCharacter, item: &PlayerItem, proto: &ItemTable) -> UseResult;
}

/// The handlers by item type and sub type.
pub struct ItemUseRegistry {
    handlers: HashMap<(u8, u8), Box<dyn ItemUseHandler>>,
}

impl Default for ItemUseRegistry {
    fn default() -> Self {
        Self::standard()
    }
}

impl ItemUseRegistry {
    /// The kinds of usable items this server knows so far.
    pub fn standard() -> Self {
        let mut handlers: HashMap<(u8, u8), Box<dyn ItemUseHandler>> = HashMap::new();
        handlers.insert((ITEM_USE as u8, USE_POTION as u8), Box::new(Potion));
        handlers.insert((ITEM_USE as u8, USE_ABILITY_UP as u8), Box::new(AbilityPotion));
        Self { handlers }
    }

    /// The handler of the item, if its kind can be used.
    pub fn handler_for(&self, proto: &ItemTable) -> Option<&dyn ItemUseHandler> {
        self.handlers.get(&(proto.kind, proto.sub_type)).map(|handler| handler.as_ref())
    }
}

/// Red and blue potions (original `USE_POTION`): value 0 is the hit points and value 1 the spell points they
/// give back. The points are not added at once: they fill a pool that empties by at most seven percent of the
/// maximum every second (`PlayerCharacter::recovery_tick`).
struct Potion;

impl ItemUseHandler for Potion {
    fn apply(&self, character: &mut PlayerCharacter, _item: &PlayerItem, proto: &ItemTable) -> UseResult {
        let (hit_points, spell_points) = (i64::from(proto.values[0]), i64::from(proto.values[1]));
        let mut effects = UseEffects { consume_one: true, ..UseEffects::default() };
        let vid = character.vid();
        let effect = |kind: u8| SpecialEffect { header: game_to_client::SEPCIAL_EFFECT, kind, vid }.to_wire_bytes();
        // Like the original, a potion whose points would not fit is not used at all (checked per part).
        if spell_points != 0 {
            if !character.add_spell_point_recovery(spell_points) {
                return UseResult::Refused(None);
            }
            effects.shown_to_all.push(effect(EFFECT_SPELL_POINTS_UP));
        }
        if hit_points != 0 {
            if !character.add_hit_point_recovery(hit_points) {
                return UseResult::Refused(None);
            }
            effects.shown_to_all.push(effect(EFFECT_HIT_POINTS_UP));
        }
        // The client draws the pools as the pale part of the gauge.
        effects.own_packets.extend(character.recovery_pool_packets());
        UseResult::Used(effects)
    }
}

/// Speed potions and the like (original `USE_ABILITY_UP`): value 0 is the `APPLY_*` it raises, value 1 the
/// seconds it lasts and value 2 the amount. Drinking one while its effect runs changes nothing.
struct AbilityPotion;

/// Locale string "this effect is already active".
const ALREADY_ACTIVE_LINE: &str = "[LS;99]";

impl ItemUseHandler for AbilityPotion {
    fn apply(&self, character: &mut PlayerCharacter, _item: &PlayerItem, proto: &ItemTable) -> UseResult {
        let Some(point) = u32::try_from(proto.values[0]).ok().and_then(affects::point_of_apply) else { return UseResult::Refused(None) };
        // The speed potions show an aura-like icon in the effect list; the other abilities have none.
        let flag = match point {
            crate::point_types::POINT_MOV_SPEED => affects::AFF_MOV_SPEED_POTION,
            crate::point_types::POINT_ATT_SPEED => affects::AFF_ATT_SPEED_POTION,
            _ => 0,
        };
        let affect = Affect { flag, ..Affect::plain(AFFECT_UNIQUE_ABILITY, point as u8, proto.values[2], proto.values[1]) };
        match character.add_affect(affect) {
            Some(own_packets) => UseResult::Used(UseEffects { consume_one: true, own_packets, ..UseEffects::default() }),
            None => UseResult::Refused(Some(ALREADY_ACTIVE_LINE)),
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/item_use.rs"]
mod tests;
