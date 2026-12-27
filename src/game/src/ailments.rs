//! What a hit leaves behind on a monster: stun, slowness, poison, bleeding and fire (original `char_resist.cpp`:
//! `AttackedByPoison`, `AttackedByBleeding`, `AttackedByFire` and their events; `battle.h`: `AttackAffect`,
//! `SkillAttackAffect`; F4.23a in `docs/game/phase4-game-service.md`).
//!
//! Two pure halves: the rolls of a hit ([`roll_of_plain_hit`], [`roll_of_skill_hit`]) say what the victim catches, and
//! [`Ailments`] keeps what runs on it, when it ends and when it hurts. The population carries the damage out.
//!
//! Only monsters catch these so far: nothing gives them to a player yet.

use hyunasf_protocol::battle_codes::{DAMAGE_FLAG_NORMAL, DAMAGE_FLAG_POISON};
use hyunasf_protocol::generated::constants::MOB_RANK_MAX_NUM;

use crate::combat::{AttackerProfile, DefenderProfile};
use crate::non_player::time_reached;

/// How long a player's plain hit stuns a monster (original `NormalAttackAffect`; two seconds between players).
const PLAIN_HIT_STUN_SECONDS: i32 = 4;
const PLAIN_HIT_SLOW_SECONDS: i32 = 20;
/// Taken off the moving speed of whoever is slowed.
pub const SLOW_SPEED_LOSS: i16 = 30;

/// Poison and bleeding hurt ten times and show for 31 seconds (original `POISON_LENGTH + 1`, `BLEEDING_LENGTH + 1`).
const VENOM_THROBS: u32 = 10;
const VENOM_SECONDS: i32 = 31;
/// Fire hurts five times and shows for 16 seconds (original `count * 3 + 1`).
const FIRE_THROBS: u32 = 5;
const FIRE_SECONDS: i32 = 16;
/// The first pain comes at once, the next ones this far apart.
const THROB_INTERVAL_MS: u32 = 3_000;

/// Thousandths of the maximum hit points one throb of poison or bleeding takes, by the rank of the monster (original
/// `poison_damage_rate`, `bleeding_damage_rate`: the same numbers).
const VENOM_RATE_BY_RANK: [i32; MOB_RANK_MAX_NUM as usize] = [80, 50, 40, 30, 25, 1];
/// Chance (percent) that venom takes on a victim this many levels above the attacker (original
/// `poison_level_adjust`); from eight levels on it never does.
const VENOM_CHANCE_BY_LEVEL_GAP: [i32; 9] = [100, 90, 80, 70, 50, 30, 10, 5, 0];

/// Highest roll of the chances of plain hits and of the stun and slow chances of skills.
const PERCENT: i32 = 100;
const PER_MILLE: i32 = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AilmentKind {
    Stun,
    Slow,
    Poison,
    Bleeding,
    Fire,
}

impl AilmentKind {
    /// The number of the condition clients show (original `AFF_*`); number `n` is bit `n - 1` of the affect flags.
    fn affect_number(self) -> u32 {
        match self {
            Self::Poison => 4,
            Self::Slow => 5,
            Self::Stun => 6,
            Self::Fire => 29,
            Self::Bleeding => 47,
        }
    }

    /// The flag of the damage number. Bleeding shows as poison (original `USE_MOB_BLEEDING_AS_POISON`).
    pub fn damage_flag(self) -> u8 {
        match self {
            Self::Poison | Self::Bleeding => DAMAGE_FLAG_POISON,
            _ => DAMAGE_FLAG_NORMAL,
        }
    }

    /// Poison leaves its victim one hit point; bleeding and fire kill.
    pub fn is_deadly(self) -> bool {
        self != Self::Poison
    }

    fn is_venom(self) -> bool {
        matches!(self, Self::Poison | Self::Bleeding)
    }
}

/// Whether somebody with these affect flags gets nothing back on its own: poison and bleeding stop the recovery (original
/// `recovery_event`), and the stunned gain no points (`PointChange`).
pub fn stops_natural_recovery(affect_flags: [u32; 2]) -> bool {
    [AilmentKind::Poison, AilmentKind::Bleeding, AilmentKind::Stun].into_iter().any(|kind| {
        let bit = kind.affect_number() - 1;
        affect_flags[(bit / 32) as usize] & 1 << (bit % 32) != 0
    })
}

/// Something a hit gives its victim.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ailment {
    Stun { seconds: i32 },
    Slow { seconds: i32 },
    Poison,
    Bleeding,
    /// Fire takes the same amount each time, whoever burns.
    Fire { damage: i32 },
}

impl Ailment {
    pub fn kind(self) -> AilmentKind {
        match self {
            Self::Stun { .. } => AilmentKind::Stun,
            Self::Slow { .. } => AilmentKind::Slow,
            Self::Poison => AilmentKind::Poison,
            Self::Bleeding => AilmentKind::Bleeding,
            Self::Fire { .. } => AilmentKind::Fire,
        }
    }
}

/// What the skill table says about the ailment of a skill (original `SKILL_FLAG_*`). A skill has one at most.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkillAilment {
    pub kind: AilmentKind,
    /// The second point formula: the chance (thousandths for stun and slow, percent for venom), or the damage of fire.
    pub amount: i32,
    /// The second duration formula: seconds for stun and slow, the chance (percent) of fire, nothing for venom.
    pub duration: i32,
}

/// Whether a chance of `chance` out of `out_of` comes true. Rolls only when there is a chance at all.
fn comes_true(chance: i32, out_of: i32, random: &mut fastrand::Rng) -> bool {
    chance > 0 && random.i32(1..=out_of) <= chance
}

/// Whether venom takes on the victim: once in the life of a monster, and hardly on one far above the attacker.
fn venom_takes(attacker_level: i32, defender: &DefenderProfile, random: &mut fastrand::Rng) -> bool {
    let level_gap = (defender.level - attacker_level).clamp(0, VENOM_CHANCE_BY_LEVEL_GAP.len() as i32 - 1);
    !defender.had_venom && (level_gap == 0 || comes_true(VENOM_CHANCE_BY_LEVEL_GAP[level_gap as usize], PERCENT, random))
}

/// Original `NormalAttackAffect`: what a plain hit gives its victim. A blocked or dodged hit gives it too.
pub fn roll_of_plain_hit(attacker: &AttackerProfile, defender: &DefenderProfile, random: &mut fastrand::Rng) -> Vec<Ailment> {
    let mut caught = Vec::new();
    if comes_true(attacker.poison_percent, PERCENT, random) && venom_takes(attacker.level, defender, random) {
        caught.push(Ailment::Poison);
    }
    // One venom keeps the other away.
    if caught.is_empty() && comes_true(attacker.bleeding_percent, PERCENT, random) && venom_takes(attacker.level, defender, random) {
        caught.push(Ailment::Bleeding);
    }
    if !defender.is_stunned && comes_true(attacker.stun_percent, PERCENT, random) && !defender.is_stun_immune {
        caught.push(Ailment::Stun { seconds: PLAIN_HIT_STUN_SECONDS });
    }
    if !defender.is_slowed && comes_true(attacker.slow_percent, PERCENT, random) && !defender.is_slow_immune {
        caught.push(Ailment::Slow { seconds: PLAIN_HIT_SLOW_SECONDS });
    }
    caught
}

/// Original `FuncSplashDamage`, the part after the damage: what a skill hit gives a victim that survived it.
pub fn roll_of_skill_hit(ailment: &SkillAilment, attacker_level: i32, defender: &DefenderProfile, random: &mut fastrand::Rng) -> Option<Ailment> {
    let SkillAilment { kind, amount, duration } = *ailment;
    match kind {
        AilmentKind::Stun => (!defender.is_stunned && comes_true(amount, PER_MILLE, random) && !defender.is_stun_immune).then_some(Ailment::Stun { seconds: duration }),
        AilmentKind::Slow => (!defender.is_slowed && comes_true(amount, PER_MILLE, random) && !defender.is_slow_immune).then_some(Ailment::Slow { seconds: duration }),
        AilmentKind::Fire => comes_true(duration, PERCENT, random).then_some(Ailment::Fire { damage: amount }),
        AilmentKind::Poison => (comes_true(amount, PERCENT, random) && venom_takes(attacker_level, defender, random)).then_some(Ailment::Poison),
        AilmentKind::Bleeding => (comes_true(amount, PERCENT, random) && venom_takes(attacker_level, defender, random)).then_some(Ailment::Bleeding),
    }
}

/// What one throb of poison or bleeding takes from a monster (original `GetPoisonDamageRate`). The resistance comes off
/// the thousandths, so 80 of it protect even the weakest monster entirely.
pub fn venom_damage(max_hit_points: u32, rank: u8, resist: i32) -> i32 {
    let rate = VENOM_RATE_BY_RANK.get(usize::from(rank)).or(VENOM_RATE_BY_RANK.last()).map_or(0, |rate| (rate - resist).max(0));
    (i64::from(max_hit_points) * i64::from(rate) / 1_000).min(i64::from(i32::MAX)) as i32
}

/// One moment of pain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Throb {
    pub kind: AilmentKind,
    pub damage: i32,
    /// Whoever gave the ailment; it may have left the world since.
    pub attacker_vid: u32,
}

/// The pain an ailment still brings.
#[derive(Debug, Clone)]
struct Pain {
    next_at_ms: u32,
    throbs_left: u32,
    damage: i32,
    attacker_vid: u32,
}

#[derive(Debug, Clone)]
struct Running {
    kind: AilmentKind,
    until_ms: u32,
    pain: Option<Pain>,
}

/// The ailments of one monster.
#[derive(Debug, Clone, Default)]
pub struct Ailments {
    running: Vec<Running>,
    had_venom: bool,
}

impl Ailments {
    pub fn has(&self, kind: AilmentKind) -> bool {
        self.running.iter().any(|running| running.kind == kind)
    }

    /// Whether poison or bleeding took once: neither does a second time (original `m_bHasPoisoned`, `m_bHasBled`).
    pub fn had_venom(&self) -> bool {
        self.had_venom
    }

    /// The affect flags clients show the ailments by.
    pub fn affect_flags(&self) -> [u32; 2] {
        let mut flags = [0; 2];
        for running in &self.running {
            let bit = running.kind.affect_number() - 1;
            flags[(bit / u32::BITS) as usize] |= 1 << (bit % u32::BITS);
        }
        flags
    }

    /// The ailment begins; `venom_damage` is what a throb of poison or bleeding takes from this monster. `false` when it
    /// does not take: it runs already (fire may start anew once it stopped hurting), or it is a second venom.
    pub fn begin(&mut self, ailment: Ailment, venom_damage: i32, attacker_vid: u32, now_ms: u32) -> bool {
        let kind = ailment.kind();
        let is_spent_fire = |running: &Running| running.kind == AilmentKind::Fire && running.pain.is_none();
        if (kind.is_venom() && self.had_venom) || self.running.iter().any(|running| running.kind == kind && !is_spent_fire(running)) {
            return false;
        }
        self.running.retain(|running| running.kind != kind);
        let pain = |throbs_left: u32, damage: i32| Some(Pain { next_at_ms: now_ms, throbs_left, damage, attacker_vid });
        let (seconds, pain) = match ailment {
            // An ailment of no length still lasts a second (original `AddAffect`).
            Ailment::Stun { seconds } | Ailment::Slow { seconds } => (seconds.max(1), None),
            Ailment::Poison | Ailment::Bleeding => (VENOM_SECONDS, pain(VENOM_THROBS, venom_damage)),
            Ailment::Fire { damage } => (FIRE_SECONDS, pain(FIRE_THROBS, damage.max(0))),
        };
        self.had_venom |= kind.is_venom();
        self.running.push(Running { kind, until_ms: now_ms.wrapping_add(seconds as u32 * 1_000), pain });
        true
    }

    /// Ends what is over; `true` when that changed what clients show.
    pub fn take_ended(&mut self, now_ms: u32) -> bool {
        let before = self.running.len();
        self.running.retain(|running| !time_reached(now_ms, running.until_ms));
        self.running.len() != before
    }

    /// The pain that is due since the last call.
    pub fn take_throbs(&mut self, now_ms: u32) -> Vec<Throb> {
        let mut throbs = Vec::new();
        for running in &mut self.running {
            let Some(pain) = running.pain.as_mut().filter(|pain| time_reached(now_ms, pain.next_at_ms)) else { continue };
            throbs.push(Throb { kind: running.kind, damage: pain.damage, attacker_vid: pain.attacker_vid });
            pain.throbs_left -= 1;
            pain.next_at_ms = pain.next_at_ms.wrapping_add(THROB_INTERVAL_MS);
            if pain.throbs_left == 0 {
                running.pain = None;
            }
        }
        throbs
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/ailments.rs"]
mod tests;
