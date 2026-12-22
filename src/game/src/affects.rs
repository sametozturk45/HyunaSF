//! Timed effects on a character (original `CAffect` / `CHARACTER::AddAffect`): potions and skills that give a
//! bonus to a point for a while.
//!
//! The list is pure state: it knows which effects are active and when they end. The character turns an added or
//! ended effect into packets and point changes.

use hyunasf_protocol::generated::common_packets::AffectElement;
use hyunasf_protocol::generated::game_to_client::{AffectAdd, AffectRemove};
use hyunasf_protocol::generated::headers::game_to_client;
use hyunasf_protocol::wire::WireCodec;

use crate::point_types::{POINT_ATT_SPEED, POINT_CASTING_SPEED, POINT_MOV_SPEED};

/// Original `AFFECT_UNIQUE_ABILITY`: the kind of effect the ability potions (`USE_ABILITY_UP`) add.
pub const AFFECT_UNIQUE_ABILITY: u32 = 518;

/// Original `AFFECT_QUEST_START_IDX`: the kind of effect a quest gives (`affect.add`).
pub const AFFECT_QUEST: u32 = 1000;

/// Look effects of the speed potions (original `AFF_MOV_SPEED_POTION` / `AFF_ATT_SPEED_POTION`; number `n` is bit
/// `n - 1` of the affect flags). The client lists these two with an icon of their own.
pub const AFF_MOV_SPEED_POTION: u32 = 12;
pub const AFF_ATT_SPEED_POTION: u32 = 13;

/// Original `APPLY_*` numbers this service turns into a point bonus.
pub const APPLY_ATT_SPEED: u32 = 7;
pub const APPLY_MOV_SPEED: u32 = 8;
pub const APPLY_CAST_SPEED: u32 = 9;

/// The point an `APPLY_*` type changes, when this service supports it (original `aApplyInfo`).
pub fn point_of_apply(apply_on: u32) -> Option<usize> {
    match apply_on {
        APPLY_ATT_SPEED => Some(POINT_ATT_SPEED),
        APPLY_MOV_SPEED => Some(POINT_MOV_SPEED),
        APPLY_CAST_SPEED => Some(POINT_CASTING_SPEED),
        _ => None,
    }
}

/// One active effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Affect {
    /// Original `dwType`: which effect this is (a skill number or an `AFFECT_*` constant).
    pub kind: u32,
    /// Original `bApplyOn`: the `POINT_*` the value goes to (the ability potions store the point type).
    pub apply_on: u8,
    pub value: i32,
    /// Seconds that are left.
    pub seconds_left: i32,
    /// Original `dwFlag`: the number of the look effect the character shows while this runs (the aura of a
    /// buff); 0 for none. Number `n` is bit `n - 1` of the character's affect flags.
    pub flag: u32,
    /// Original `lSPCost`: SP per second the effect takes while it runs (the client shows it in the list).
    pub sp_cost: i32,
    /// The item that keeps this effect going (an elixir that is switched on); 0 for none.
    pub item_id: u32,
}

impl Affect {
    /// An effect without a look effect and without a running cost (the potions).
    pub fn plain(kind: u32, apply_on: u8, value: i32, seconds_left: i32) -> Self {
        Self { kind, apply_on, value, seconds_left, flag: 0, sp_cost: 0, item_id: 0 }
    }

    /// `GC_AFFECT_ADD`: the client lists the effect with its remaining time.
    pub fn add_packet(&self) -> Vec<u8> {
        AffectAdd {
            header: game_to_client::AFFECT_ADD,
            elem: AffectElement { kind: self.kind, apply_on: self.apply_on, apply_value: self.value, flag: if self.item_id != 0 { self.item_id } else { self.flag }, duration: self.seconds_left, sp_cost: self.sp_cost },
        }
        .to_wire_bytes()
    }

    /// `GC_AFFECT_REMOVE`.
    pub fn remove_packet(&self) -> Vec<u8> {
        AffectRemove { header: game_to_client::AFFECT_REMOVE, kind: self.kind, apply_on: self.apply_on }.to_wire_bytes()
    }
}

#[derive(Debug, Default)]
pub struct AffectList {
    affects: Vec<Affect>,
}

impl AffectList {
    /// Whether an effect of the same kind and target is active already.
    pub fn contains(&self, kind: u32, apply_on: u8) -> bool {
        self.affects.iter().any(|affect| affect.kind == kind && affect.apply_on == apply_on)
    }

    /// Adds an effect; `false` (nothing changes) when the same one is active.
    pub fn add(&mut self, affect: Affect) -> bool {
        if self.contains(affect.kind, affect.apply_on) {
            return false;
        }
        self.affects.push(affect);
        true
    }

    /// Adds an effect next to the ones of the same kind (original `AddAffect` without override: a skill that
    /// changes two points keeps one effect per point).
    pub fn push(&mut self, affect: Affect) {
        self.affects.push(affect);
    }

    /// Adds an effect and takes the ones of the same kind away (original `AddAffect` with override). Returns the
    /// effects that were replaced.
    pub fn replace(&mut self, affect: Affect) -> Vec<Affect> {
        let replaced = self.remove_kind(affect.kind);
        self.affects.push(affect);
        replaced
    }

    /// Takes every effect of this kind away and returns them (original `RemoveAffect(type)`).
    pub fn remove_kind(&mut self, kind: u32) -> Vec<Affect> {
        let (removed, kept): (Vec<Affect>, Vec<Affect>) = self.affects.drain(..).partition(|affect| affect.kind == kind);
        self.affects = kept;
        removed
    }

    /// Takes away the effects the client's list shows under this key and returns them. The client keys a look
    /// effect by its bit (`flag - 1`) and the other effects by their kind (the numbers from 500 on).
    pub fn remove_by_client_key(&mut self, key: u32) -> Vec<Affect> {
        let (removed, kept): (Vec<Affect>, Vec<Affect>) = self.affects.drain(..).partition(|affect| (affect.flag != 0 && affect.flag - 1 == key) || affect.kind == key);
        self.affects = kept;
        removed
    }

    /// The effect of this kind, when one runs.
    pub fn find_kind(&self, kind: u32) -> Option<&Affect> {
        self.affects.iter().find(|affect| affect.kind == kind)
    }

    /// Whether any effect of this kind is active.
    pub fn has_kind(&self, kind: u32) -> bool {
        self.affects.iter().any(|affect| affect.kind == kind)
    }

    /// The look effects of all active effects as the two words of the affect flags (original `m_afAffectFlag`).
    pub fn flag_bits(&self) -> [u32; 2] {
        let mut bits = [0u32; 2];
        for number in self.affects.iter().map(|affect| affect.flag).filter(|number| (1..=64).contains(number)) {
            bits[((number - 1) / 32) as usize] |= 1 << ((number - 1) % 32);
        }
        bits
    }

    /// The sum of all active values that go to `apply_on`.
    pub fn bonus_of(&self, apply_on: u8) -> i32 {
        self.affects.iter().filter(|affect| affect.apply_on == apply_on).map(|affect| affect.value).sum()
    }

    /// Ends every effect at once.
    pub fn clear(&mut self) {
        self.affects.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.affects.is_empty()
    }

    /// One second passes: the effects that ran out are taken out of the list and returned.
    pub fn tick(&mut self) -> Vec<Affect> {
        for affect in &mut self.affects {
            affect.seconds_left -= 1;
        }
        let (ended, active): (Vec<Affect>, Vec<Affect>) = self.affects.drain(..).partition(|affect| affect.seconds_left <= 0);
        self.affects = active;
        ended
    }

    pub fn all(&self) -> &[Affect] {
        &self.affects
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/affects.rs"]
mod tests;
