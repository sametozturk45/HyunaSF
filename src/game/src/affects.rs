//! Timed effects on a character (original `CAffect` / `CHARACTER::AddAffect`): potions and skills that give a
//! bonus to a point for a while.
//!
//! The list is pure state: it knows which effects are active and when they end. The character turns an added or
//! ended effect into packets and point changes. The list also writes down what started and ended since the last time
//! somebody asked ([`AffectList::take_changes`]), so the connection can tell the db service (original `AddAffect` and
//! `SendAffectRemovePacket`, which do it at once).

use hyunasf_protocol::generated::common_packets::AffectElement;
use hyunasf_protocol::generated::game_to_client::{AffectAdd, AffectRemove};
use hyunasf_protocol::generated::headers::game_to_client;
use hyunasf_protocol::wire::WireCodec;

use crate::auto_recovery::AutoRecoveryKind;
use crate::point_types::{POINT_ATT_SPEED, POINT_CASTING_SPEED, POINT_MOV_SPEED};

/// Original `AFFECT_UNIQUE_ABILITY`: the kind of effect the ability potions (`USE_ABILITY_UP`) add.
pub const AFFECT_UNIQUE_ABILITY: u32 = 518;

/// Original `AFFECT_QUEST_START_IDX`: the kind of effect a quest gives (`affect.add`).
pub const AFFECT_QUEST: u32 = 1000;

/// Original `AFFECT_BLOCK_CHAT`: the player may not talk for a while.
pub const AFFECT_BLOCK_CHAT: u32 = 223;

/// Original `SKILL_MUYEONG`: its effect never comes back with a login (original `LoadAffect`).
const SKILL_MUYEONG: u32 = 78;

/// Kinds that are never stored (original `IS_NO_SAVE_AFFECT`): the premium services, and what belongs to the moment.
fn is_never_stored(kind: u32) -> bool {
    const PREMIUM: std::ops::RangeInclusive<u32> = 500..=509;
    const REVIVE_INVISIBLE: u32 = 215;
    const WAR_FLAG: u32 = 222;
    const GROWTH_PET: u32 = 335;
    const GROWTH_PET_SECOND: u32 = 336;
    const MOUNT_BONUS: u32 = 533;
    const PVP_DUEL: u32 = 704;
    const GUILD_EFFECT: u32 = 812;
    PREMIUM.contains(&kind) || matches!(kind, REVIVE_INVISIBLE | WAR_FLAG | GROWTH_PET | GROWTH_PET_SECOND | MOUNT_BONUS | PVP_DUEL | GUILD_EFFECT)
}

/// Kinds that go on when the character dies (original `IS_NO_CLEAR_ON_DEATH_AFFECT` and the other exceptions of
/// `ClearAffect`): potions, elixirs, dragon soul decks and the like; the buffs of the skills end.
fn outlives_death(kind: u32) -> bool {
    const ITEM_EFFECTS: std::ops::Range<u32> = 500..600;
    const BIOLOGIST: std::ops::RangeInclusive<u32> = 314..=333;
    const EXPERIENCE_CURSE: u32 = 705;
    const MULTI_FARM_PREMIUM: u32 = 708;
    const PARTY: u32 = 814;
    ITEM_EFFECTS.contains(&kind) || BIOLOGIST.contains(&kind) || matches!(kind, AFFECT_BLOCK_CHAT | EXPERIENCE_CURSE | MULTI_FARM_PREMIUM | PARTY) || is_never_stored(kind)
}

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

    /// The effect as the client and the database know it: an elixir has the id of its item where the others have
    /// their look effect.
    pub fn element(&self) -> AffectElement {
        AffectElement { kind: self.kind, apply_on: self.apply_on, apply_value: self.value, flag: if self.item_id != 0 { self.item_id } else { self.flag }, duration: self.seconds_left, sp_cost: self.sp_cost }
    }

    /// A stored effect (the way back of [`Affect::element`]).
    pub fn from_element(element: &AffectElement) -> Self {
        let is_elixir = AutoRecoveryKind::ALL.iter().any(|kind| kind.affect_kind() == element.kind);
        let (flag, item_id) = if is_elixir { (0, element.flag) } else { (element.flag, 0) };
        Self { kind: element.kind, apply_on: element.apply_on, value: element.apply_value, seconds_left: element.duration, flag, sp_cost: element.sp_cost, item_id }
    }

    /// Whether a stored effect of this kind starts again with a login.
    pub fn comes_back(&self) -> bool {
        self.kind != SKILL_MUYEONG
    }

    /// `GC_AFFECT_ADD`: the client lists the effect with its remaining time.
    pub fn add_packet(&self) -> Vec<u8> {
        AffectAdd { header: game_to_client::AFFECT_ADD, elem: self.element() }.to_wire_bytes()
    }

    /// `GC_AFFECT_REMOVE`.
    pub fn remove_packet(&self) -> Vec<u8> {
        AffectRemove { header: game_to_client::AFFECT_REMOVE, kind: self.kind, apply_on: self.apply_on }.to_wire_bytes()
    }
}

/// Something the database has to learn about the effects of a character.
#[derive(Debug, Clone, PartialEq)]
pub enum AffectChange {
    Started(AffectElement),
    Ended { kind: u32, apply_on: u8 },
}

/// What one second did to the effects.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct AffectTick {
    pub ended: Vec<Affect>,
    /// The SP the running effects took.
    pub spent_spell_points: i32,
}

#[derive(Debug, Default)]
pub struct AffectList {
    affects: Vec<Affect>,
    /// What started and ended since the last [`AffectList::take_changes`], in that order.
    changes: Vec<AffectChange>,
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
        self.push(affect);
        true
    }

    /// Adds an effect next to the ones of the same kind (original `AddAffect` without override: a skill that
    /// changes two points keeps one effect per point).
    pub fn push(&mut self, affect: Affect) {
        self.changes.push(AffectChange::Started(affect.element()));
        self.affects.push(affect);
    }

    /// Adds an effect that comes from the database: it is no news for it.
    pub fn restore(&mut self, affect: Affect) {
        self.affects.push(affect);
    }

    /// A stored effect that does not start again: its row is of no use any more.
    pub fn forget_stored(&mut self, affect: &Affect) {
        self.changes.push(AffectChange::Ended { kind: affect.kind, apply_on: affect.apply_on });
    }

    /// Takes the effects out of the list for which `ends` holds and returns them.
    fn end_where(&mut self, ends: impl Fn(&Affect) -> bool) -> Vec<Affect> {
        let (ended, kept): (Vec<Affect>, Vec<Affect>) = self.affects.drain(..).partition(|affect| ends(affect));
        self.affects = kept;
        self.changes.extend(ended.iter().map(|affect| AffectChange::Ended { kind: affect.kind, apply_on: affect.apply_on }));
        ended
    }

    /// What the database has to learn since the last time, without the kinds that are never stored.
    pub fn take_changes(&mut self) -> Vec<AffectChange> {
        let mut changes = std::mem::take(&mut self.changes);
        changes.retain(|change| !is_never_stored(match change {
            AffectChange::Started(element) => element.kind,
            AffectChange::Ended { kind, .. } => *kind,
        }));
        changes
    }

    /// The running effects with the time they have left (original `SaveAffect`, when the character leaves the game).
    pub fn stored_elements(&self) -> Vec<AffectElement> {
        self.affects.iter().filter(|affect| !is_never_stored(affect.kind)).map(Affect::element).collect()
    }

    /// The character died (original `ClearAffect(true)`): its buffs end. Returns them.
    pub fn end_by_death(&mut self) -> Vec<Affect> {
        self.end_where(|affect| !outlives_death(affect.kind))
    }

    /// Adds an effect and takes the ones of the same kind away (original `AddAffect` with override). Returns the
    /// effects that were replaced.
    pub fn replace(&mut self, affect: Affect) -> Vec<Affect> {
        let replaced = self.remove_kind(affect.kind);
        self.push(affect);
        replaced
    }

    /// Takes every effect of this kind away and returns them (original `RemoveAffect(type)`).
    pub fn remove_kind(&mut self, kind: u32) -> Vec<Affect> {
        self.end_where(|affect| affect.kind == kind)
    }

    /// Takes away the effects the client's list shows under this key and returns them. The client keys a look
    /// effect by its bit (`flag - 1`) and the other effects by their kind (the numbers from 500 on).
    pub fn remove_by_client_key(&mut self, key: u32) -> Vec<Affect> {
        self.end_where(|affect| (affect.flag != 0 && affect.flag - 1 == key) || affect.kind == key)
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
        self.end_where(|_| true);
    }

    pub fn is_empty(&self) -> bool {
        self.affects.is_empty()
    }

    /// One second passes (original `ProcessAffect`): the effects that cost SP take it out of `spell_points`, one after
    /// the other; the ones that ran out, or that cannot be paid any more, are taken out of the list.
    pub fn tick(&mut self, spell_points: i32) -> AffectTick {
        let mut spent_spell_points = 0;
        for affect in &mut self.affects {
            affect.seconds_left -= 1;
            if affect.sp_cost > 0 {
                if spell_points - spent_spell_points < affect.sp_cost {
                    affect.seconds_left = 0;
                } else {
                    spent_spell_points += affect.sp_cost;
                }
            }
        }
        AffectTick { ended: self.end_where(|affect| affect.seconds_left <= 0), spent_spell_points }
    }

    pub fn all(&self) -> &[Affect] {
        &self.affects
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/affects.rs"]
mod tests;
