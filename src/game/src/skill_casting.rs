//! Using skills (original `CHARACTER::UseSkill`, `ComputeSkill`, `FuncSplashDamage`, `TSkillUseInfo`).
//!
//! Everything here is pure: the numbers of the caster and the victim come in as plain values, the random
//! generator is passed from outside, and the results are plain numbers. The connection applies them (SP, damage
//! packets, effects).
//!
//! Two client messages make a skill hit:
//! 1. `CG_USE_SKILL` starts the skill: the SP is paid, the cooldown starts and the hits that follow are counted
//!    ([`SkillUsage::begin`]).
//! 2. For attack skills the client then sends one `CG_ATTACK` per hit with the skill number as the attack kind;
//!    every hit is checked ([`SkillUsage::accept_target_hit`]) and gets its damage ([`attack_skill_hit`]). A flying
//!    skill names its victims and fires `CG_SHOOT` instead; the arrow skills hit in no other way
//!    ([`hits_only_by_shot`]).

use std::collections::HashMap;

use hyunasf_poly::{Poly, PolyRandom};
use hyunasf_protocol::generated::tables::SkillTable;

use crate::ailments::{self, AilmentKind, SkillAilment};
use crate::combat::{self, Archer, AttackerProfile, DefenderProfile, HitOutcome, SkillBlow};
use crate::point_types::{point_by_skill_name, POINT_NONE};
use crate::skills::{MASTER_TYPE_GRAND_MASTER, SKILL_MAX_LEVEL};

/// Skill table flags (original `SKILL_FLAG_*`).
pub const FLAG_ATTACK: u32 = 1 << 0;
pub const FLAG_USE_MELEE_DAMAGE: u32 = 1 << 1;
pub const FLAG_SELF_ONLY: u32 = 1 << 3;
pub const FLAG_USE_MAGIC_DAMAGE: u32 = 1 << 4;
pub const FLAG_USE_HP_AS_COST: u32 = 1 << 5;
pub const FLAG_COMPUTE_MAGIC_DAMAGE: u32 = 1 << 6;
pub const FLAG_SPLASH: u32 = 1 << 7;
pub const FLAG_USE_ARROW_DAMAGE: u32 = 1 << 9;
pub const FLAG_PENETRATE: u32 = 1 << 10;
pub const FLAG_IGNORE_TARGET_RATING: u32 = 1 << 11;
// What a hit of the skill leaves behind (see [`crate::ailments`]).
pub const FLAG_SLOW: u32 = 1 << 12;
pub const FLAG_STUN: u32 = 1 << 13;
pub const FLAG_FIRE_CONTINUED: u32 = 1 << 16;
pub const FLAG_POISON: u32 = 1 << 20;
pub const FLAG_BLEEDING: u32 = 1 << 27;
/// Reaches every member of the party near its leader (`ENABLE_SKILL_FLAG_PARTY`).
pub const FLAG_PARTY: u32 = 1 << 28;
pub const FLAG_TOGGLE: u32 = 1 << 21;
/// The element of a skill: a monster's resistance against it counts.
pub const FLAG_WIND: u32 = 1 << 24;
pub const FLAG_ELECTRICITY: u32 = 1 << 25;
pub const FLAG_FIRE: u32 = 1 << 26;

/// Skill attribute types (original `SKILL_ATTR_TYPE_*`).
pub const ATTRIBUTE_NORMAL: u8 = 1;
pub const ATTRIBUTE_MELEE: u8 = 2;
pub const ATTRIBUTE_RANGE: u8 = 3;
pub const ATTRIBUTE_MAGIC: u8 = 4;

/// Skill numbers with special rules (original `ESkillIndexes`).
const SKILL_SAMYEON: u32 = 1;
const SKILL_AMSEOP: u32 = 31;
const SKILL_GUNGSIN: u32 = 32;
const SKILL_CHARYUN: u32 = 33;
/// The camouflage of the ninja.
pub const SKILL_EUNHYUNG: u32 = 34;
const SKILL_YEONSA: u32 = 46;
const SKILL_KWANKYEOK: u32 = 47;
const SKILL_HWAJO: u32 = 48;
const SKILL_GIGUNG: u32 = 50;
const SKILL_HORSE_WILDATTACK_RANGE: u32 = 140;
const SKILL_CHAYEOL: u32 = 170;
const SKILL_GONGDAB: u32 = 172;

/// Weapon sub types that some skills hit harder with (original `WEAPON_DAGGER` / `WEAPON_CLAW`).
const WEAPON_DAGGER: u8 = 1;
const WEAPON_CLAW: u8 = 8;

/// The buffs of the shamans that reach the whole party when they are cast on one of its members (original `UseSkill`).
pub const PARTY_BUFF_SKILLS: [u32; 5] = [94, 95, 96, 110, 111];

/// Skill power of every skill level (percent). The original reads it from the `locale` table of the account db
/// (`SKILL_POWER_BY_LEVEL`); every class and group row of that table holds the same numbers, so one table serves
/// all of them.
const SKILL_POWER_BY_LEVEL: [i32; SKILL_MAX_LEVEL as usize + 1] = [
    0, 5, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 26, 28, 30, 32, 34, 36, 38, 40, 50, 52, 54, 56, 58, 60, 63, 66, 69, 72, 82, 85, 88, 91, 94, 98, 102, 106, 110, 115, 125,
];

/// Original `GetSkillPowerByLevel`: how strong a skill of this level is, in percent. A character without a skill
/// group has no power at all.
pub fn skill_power(skill_level: u8, has_skill_group: bool) -> i32 {
    if !has_skill_group {
        return 0;
    }
    SKILL_POWER_BY_LEVEL[usize::from(skill_level.min(SKILL_MAX_LEVEL))]
}

/// Original `k`: the variable every skill formula uses, the skill power scaled to the skill's maximum level.
pub fn power_factor(skill: &SkillTable, power: i32) -> f64 {
    f64::from(power) * f64::from(skill.max_level) / 100.0
}

/// Original `CalculateDuration`: a time stretched or shrunk by a speed point (100 = unchanged; more is faster).
pub fn duration_with_speed(speed: i32, duration: i32) -> i32 {
    let delta = 100 - speed;
    let percent = match delta {
        delta if delta > 0 => 100 + delta,
        delta if delta < 0 => 10_000 / (100 - delta),
        _ => 100,
    };
    duration * percent / 100
}

/// [`PolyRandom`] over the random generator of a connection.
struct RandomSource<'a>(&'a mut fastrand::Rng);

impl PolyRandom for RandomSource<'_> {
    fn unit(&mut self) -> f64 {
        self.0.f64()
    }
}

/// Evaluates one formula of the skill table with the given variables. An empty or unusable formula is 0 (the
/// original `CPoly` did the same). Formulas are short and skills are used a few times a second at most, so the
/// formula is analyzed on every use instead of being cached in the shared tables.
pub fn evaluate(formula: &str, variables: &[(&str, f64)], random: &mut fastrand::Rng) -> f64 {
    let mut poly = Poly::new();
    if !poly.analyze(formula) {
        return 0.0;
    }
    for (name, value) in variables {
        // Variables the formula does not use are not an error.
        poly.set_var(name, *value);
    }
    poly.eval_with(&mut RandomSource(random))
}

/// What the formulas of a skill know about the character that uses it (original `SetPointVar` calls).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkillCaster {
    pub level: i32,
    pub strength: i32,
    pub dexterity: i32,
    pub constitution: i32,
    pub intelligence: i32,
    pub defense_grade: i32,
    pub max_hit_points: i64,
    pub hit_points: i64,
    pub max_spell_points: i64,
    pub spell_points: i64,
    /// Original `POINT_CASTING_SPEED`: shortens the cooldowns.
    pub casting_speed: i32,
    /// Level and master type of the skill that is used.
    pub skill_level: u8,
    pub master_type: u8,
    /// Whether the character has a skill group (a character without one has no skill power).
    pub has_skill_group: bool,
    /// Original `POINT_SKILL_DAMAGE_BONUS`: percent added to the damage of the skill hits.
    pub skill_damage_bonus_percent: i32,
    /// Original `POINT_CRITICAL_PCT`, `POINT_PENETRATE_PCT`; a skill hit counts only a part of them.
    pub critical_percent: i32,
    pub penetrate_percent: i32,
    /// Original `POINT_MELEE_MAGIC_ATT_BONUS_PER` + `POINT_MAGIC_ATT_BONUS_PER`: percent added to magic hits.
    pub magic_attack_bonus_percent: i32,
    /// Original `POINT_MAGIC_ATT_GRADE_BONUS`: raises magic hits too ([`magic_grade_addition`]).
    pub magic_attack_grade_bonus: i32,
    /// What the character takes off the victim's resistance against magic (original `POINT_RESIST_MAGIC_REDUCTION`,
    /// already limited to what counts).
    pub magic_resist_reduction_percent: i32,
    /// Seconds the effects of a support skill last longer (original `POINT_PARTY_BUFFER_BONUS`).
    pub support_seconds_bonus: i32,
    /// Whether the hit comes out of the camouflage (original `GetAffectedEunhyung`): [`SKILL_AMSEOP`] strikes harder then.
    pub is_camouflaged: bool,
    /// Damage numbers of the weapon: physical (original values 3, 4), magical (values 1, 2) and the refine bonus
    /// (value 5). `None` without a weapon.
    pub weapon: Option<WeaponNumbers>,
}

/// The numbers of a worn weapon the skill formulas use (`wep`, `mtk`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeaponNumbers {
    pub sub_type: u8,
    pub physical: (i32, i32),
    pub magical: (i32, i32),
    pub refine_bonus: i32,
}

impl SkillCaster {
    pub fn power(&self) -> i32 {
        skill_power(self.skill_level, self.has_skill_group)
    }

    fn is_grand_master(&self) -> bool {
        self.master_type >= MASTER_TYPE_GRAND_MASTER
    }
}

/// What a cast costs and how long it blocks the skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CastCost {
    /// Points taken from the SP, or from the HP for skills with `FLAG_USE_HP_AS_COST`.
    pub amount: i32,
    pub pays_with_hit_points: bool,
    /// Milliseconds until the skill can start again (already shortened by the casting speed).
    pub cooldown_ms: u32,
}

/// Original `UseSkill`, the cost part: what the skill takes and how long it cools down.
pub fn cast_cost(skill: &SkillTable, caster: &SkillCaster, random: &mut fastrand::Rng) -> CastCost {
    let power_factor = power_factor(skill, caster.power());
    let pays_with_hit_points = skill.flag & FLAG_USE_HP_AS_COST != 0;
    let variables = [
        ("k", power_factor),
        ("maxhp", caster.max_hit_points as f64),
        ("maxv", caster.max_spell_points as f64),
        ("v", if pays_with_hit_points { caster.hit_points } else { caster.spell_points } as f64),
    ];
    let formula = if caster.is_grand_master() { skill.grand_master_add_sp_cost_poly.to_text_lossy() } else { skill.sp_cost_poly.to_text_lossy() };
    let amount = evaluate(&formula, &variables, random) as i32;
    let cooldown_seconds = evaluate(&skill.cooldown_poly.to_text_lossy(), &variables, random) as i32;
    let cooldown_ms = duration_with_speed(caster.casting_speed, cooldown_seconds * 1000).max(0) as u32;
    CastCost { amount, pays_with_hit_points, cooldown_ms }
}

/// Hits one use of a skill may land on the same victim (original `CheckSkillHitCount`).
fn hits_per_target(skill_vnum: u32) -> u32 {
    match skill_vnum {
        SKILL_SAMYEON | SKILL_CHARYUN | SKILL_CHAYEOL => 3,
        SKILL_YEONSA => 7,
        _ => 1,
    }
}

/// The state of the last use of one skill (original `TSkillUseInfo`).
#[derive(Debug, Clone, Default)]
struct SkillUseRecord {
    used: bool,
    /// When the skill can start again; 0 without a cooldown.
    next_usable_at_ms: u32,
    /// Hits left of this use; `None` is unlimited (original -1).
    hits_left: Option<u32>,
    main_target: u32,
    hits_by_target: HashMap<u32, u32>,
}

/// The skills a character used lately: cooldowns, hit counts and the main target of each.
#[derive(Debug, Default)]
pub struct SkillUsage {
    records: HashMap<u32, SkillUseRecord>,
}

impl SkillUsage {
    /// Original `TSkillUseInfo::UseSkill`: starts a use. `false` while the cooldown of the last use runs.
    pub fn begin(&mut self, skill_vnum: u32, main_target: u32, cooldown_ms: u32, max_hits: i32, now_ms: u32) -> bool {
        let record = self.records.entry(skill_vnum).or_default();
        if record.used && record.next_usable_at_ms > now_ms {
            record.hits_left = Some(0);
            return false;
        }
        record.used = true;
        record.next_usable_at_ms = if cooldown_ms > 0 { now_ms.wrapping_add(cooldown_ms) } else { 0 };
        record.hits_left = u32::try_from(max_hits).ok().filter(|hits| *hits > 0);
        record.main_target = main_target;
        record.hits_by_target.clear();
        true
    }

    /// Original `CheckSkillHitCount`: whether the client may still send a hit on `target` for this skill.
    pub fn accept_target_hit(&mut self, skill_vnum: u32, target: u32) -> bool {
        let Some(record) = self.records.get_mut(&skill_vnum).filter(|record| record.used) else { return false };
        let hits = record.hits_by_target.entry(target).or_insert(0);
        if *hits >= hits_per_target(skill_vnum) {
            return false;
        }
        *hits += 1;
        true
    }

    /// Original `TSkillUseInfo::HitOnce`: whether the use still has hits and its time has not run out; takes one.
    pub fn take_hit(&mut self, skill_vnum: u32, now_ms: u32) -> bool {
        let Some(record) = self.records.get_mut(&skill_vnum).filter(|record| record.used) else { return false };
        // The hits belong to the window of the cooldown; a hit after it is a late (or invented) one.
        if record.next_usable_at_ms != 0 && record.next_usable_at_ms < now_ms {
            return false;
        }
        match &mut record.hits_left {
            None => true,
            Some(0) => false,
            Some(hits) => {
                *hits -= 1;
                true
            }
        }
    }

    /// The victim of the shot (original `CFuncShoot`: the shot's target becomes the main target of the skill).
    pub fn set_main_target(&mut self, skill_vnum: u32, target: u32) {
        self.records.entry(skill_vnum).or_default().main_target = target;
    }

    /// The victim the client chose when it started the skill.
    pub fn main_target(&self, skill_vnum: u32) -> u32 {
        self.records.get(&skill_vnum).map_or(0, |record| record.main_target)
    }
}

/// Whether the hits of this arrow skill count only as shots (original `CInputMain::Attack`): reported as an attack
/// they are refused. The sixth skill of the archer (51) is not one of them, it is reported like a melee skill.
pub fn hits_only_by_shot(skill_vnum: u32) -> bool {
    matches!(skill_vnum, SKILL_YEONSA | SKILL_KWANKYEOK | SKILL_HWAJO | SKILL_GIGUNG | SKILL_HORSE_WILDATTACK_RANGE)
}

/// Whether casting this skill counts as an attack of its own (original `ComputeSkill` called by `UseSkill`): a skill
/// without hits that is not of the normal kind, a curse for example. An attack skill counts when it hits.
pub fn casting_is_an_attack(skill: &SkillTable) -> bool {
    skill.flag & FLAG_ATTACK == 0 && skill.skill_attr_type != ATTRIBUTE_NORMAL
}

/// How the caster fights: the plain hit inside a skill comes from here.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fighter {
    Melee(AttackerProfile),
    /// Holds a bow and has arrows.
    Archer(Archer),
}

impl Fighter {
    fn profile(&self) -> &AttackerProfile {
        match self {
            Self::Melee(profile) => profile,
            Self::Archer(archer) => &archer.attacker,
        }
    }

    pub fn is_archer(&self) -> bool {
        matches!(self, Self::Archer(_))
    }
}

/// What a skill hit needs to know about its victim.
#[derive(Debug, Clone, Copy)]
pub struct SkillVictim {
    pub defender: DefenderProfile,
    /// Whether this is the victim the skill was aimed at (the ones around it take less in a splash).
    pub is_main_target: bool,
    /// How far it stands from the caster: arrows lose strength on their way.
    pub distance_units: i32,
}

/// Original `FuncSplashDamage`: one hit of an attack skill on one victim. A formula that gives no damage still chips
/// for 1 to 5 before the victim's resistances and defense are taken off. `fighter` is `None` for a caster whose weapon
/// is of no use (a bow without arrows).
pub fn attack_skill_hit(skill: &SkillTable, caster: &SkillCaster, fighter: Option<&Fighter>, victim: &SkillVictim, random: &mut fastrand::Rng) -> HitOutcome {
    let power_factor = power_factor(skill, caster.power());
    let (physical, magical) = caster.weapon.map_or((0, 0), |weapon| {
        let roll = |range: (i32, i32), random: &mut fastrand::Rng| random.i32(range.0.min(range.1)..=range.1) + weapon.refine_bonus;
        (roll(weapon.physical, random), roll(weapon.magical, random))
    });

    // The first hit chance roll: penetrating skills may ignore the victim's defense, some ignore its evasion.
    let penetrate_chance = if skill.flag & FLAG_PENETRATE != 0 { evaluate(&skill.point_poly2.to_text_lossy(), &[("k", power_factor)], random) as i32 } else { 0 };
    let ignores_defense = skill.flag & FLAG_PENETRATE != 0 && random.i32(1..=100) <= penetrate_chance;

    let attack_rating = fighter.map_or(1.0, |fighter| f64::from(combat::attack_rating(fighter.profile(), &victim.defender)));
    // `atk`: the plain hit the formula builds on, without the defense (it is taken off once, at the end).
    let attack = if skill.flag & FLAG_USE_MELEE_DAMAGE != 0 {
        // A bow is no use up close (original `CalcMeleeDamage`).
        match fighter {
            Some(Fighter::Melee(profile)) => combat::undefended_melee_damage(profile, &victim.defender, random),
            _ => 0,
        }
    } else if skill.flag & FLAG_USE_MAGIC_DAMAGE != 0 {
        // A player's magic hit has no base of its own (original `CalcMagicDamage`): only the chip damage remains.
        random.i32(1..=5)
    } else if skill.flag & FLAG_USE_ARROW_DAMAGE != 0 {
        match fighter {
            Some(Fighter::Archer(archer)) => combat::undefended_arrow_damage(archer, &victim.defender, victim.distance_units, random),
            _ => 0,
        }
    } else {
        0
    };

    let variables = [
        ("k", power_factor),
        ("lv", f64::from(caster.level)),
        ("iq", f64::from(caster.intelligence)),
        ("str", f64::from(caster.strength)),
        ("dex", f64::from(caster.dexterity)),
        ("con", f64::from(caster.constitution)),
        ("def", f64::from(caster.defense_grade)),
        ("odef", f64::from(caster.defense_grade)),
        ("maxhp", caster.max_hit_points as f64),
        ("maxsp", caster.max_spell_points as f64),
        ("chain", 0.0),
        ("ar", attack_rating),
        ("atk", f64::from(attack)),
        ("wep", f64::from(physical)),
        ("mtk", f64::from(magical)),
        ("mwep", f64::from(magical)),
        ("ek", 0.0),
        ("horse_level", 0.0),
    ];
    let amount_formula = if caster.is_grand_master() { skill.master_bonus_poly.to_text_lossy() } else { skill.point_poly.to_text_lossy() };
    // The formulas give the change of the victim's hit points: negative for damage.
    let mut amount = -(evaluate(&amount_formula, &variables, random) as i32);
    amount = (f64::from(amount) * damage_adjustment(skill.vnum, caster.weapon, caster.is_camouflaged)) as i32;
    let is_forceful = matches!(skill.vnum, SKILL_CHAYEOL | SKILL_GONGDAB) && random.i32(1..=100) <= FORCEFUL_SKILL_PERCENT;
    if is_forceful {
        amount = amount.saturating_mul(2);
    }

    let mut damage = combat::at_least_a_chip(amount, random);
    if !victim.is_main_target {
        let adjustment = evaluate(&skill.splash_around_damage_adjust_poly.to_text_lossy(), &[("k", power_factor)], random);
        damage = (f64::from(damage) * adjustment) as i32;
    }
    let defender = &victim.defender;
    match skill.skill_attr_type {
        ATTRIBUTE_MELEE => {
            damage = combat::with_percent(damage, -defender.weapon_resists.against(caster.weapon.map(|weapon| weapon.sub_type)));
            if !ignores_defense {
                // The bare grade: the percent bonus of the defense does not count against skills (original).
                damage -= defender.defense_grade;
            }
        }
        ATTRIBUTE_RANGE => damage = combat::with_percent(damage, -defender.weapon_resists.bow),
        ATTRIBUTE_MAGIC => {
            // A magic hit has no plain hit inside that would carry the bonuses against the victim.
            if let Some(fighter) = fighter {
                damage = combat::with_attack_bonuses(damage, fighter.profile(), defender);
            }
            damage = combat::with_percent(damage, -(defender.magic_resist_percent.clamp(0, 100) - caster.magic_resist_reduction_percent).max(0));
        }
        _ => {}
    }
    if defender.monster_race_flags.is_some() {
        for (flag, element) in [(FLAG_WIND, combat::ELEMENT_WIND), (FLAG_ELECTRICITY, combat::ELEMENT_ELECTRICITY), (FLAG_FIRE, combat::ELEMENT_FIRE)] {
            if skill.flag & flag != 0 {
                damage = combat::with_percent(damage, -defender.element_resists.0[element]);
            }
        }
    }

    let is_magic = skill.skill_attr_type == ATTRIBUTE_MAGIC || skill.flag & FLAG_COMPUTE_MAGIC_DAMAGE != 0;
    if is_magic {
        damage = (damage as f32 * (100 + caster.magic_attack_bonus_percent) as f32 / 100.0 + 0.5) as i32;
        damage += magic_grade_addition(damage, caster.magic_attack_grade_bonus);
    }
    // A skill of no damage type (original `DAMAGE_TYPE_NONE`) has no critical hits and no skill bonus.
    let mut outcome = if !is_magic && !matches!(skill.skill_attr_type, ATTRIBUTE_MELEE | ATTRIBUTE_RANGE) {
        HitOutcome::plain(damage.max(0))
    } else {
        let blow = SkillBlow { damage, critical_percent: caster.critical_percent, penetrate_percent: caster.penetrate_percent, bonus_percent: caster.skill_damage_bonus_percent };
        combat::skill_hit(&blow, defender, random)
    };
    outcome.is_forceful = is_forceful;
    if let Some(ailment) = ailment_of_skill(skill, &variables, random) {
        outcome.ailments.extend(ailments::roll_of_skill_hit(&ailment, caster.level, defender, random));
    }
    outcome
}

/// Chance (percent) that two skills of the wolfman (`CHAYEOL`, `GONGDAB`) strike with twice their force, on top of any
/// critical hit (Owsap `FuncSplashDamage`).
const FORCEFUL_SKILL_PERCENT: i32 = 20;

/// What a bonus of the magic attack adds to a magic hit (Owsap `CHARACTER::Damage`, `iMtkBonus`): little for a small
/// bonus (one below 25 even takes a trace away), more than in proportion for a big one.
fn magic_grade_addition(damage: i32, grade_bonus: i32) -> i32 {
    if grade_bonus <= 0 {
        return 0;
    }
    let share = (i64::from(damage) * i64::from(grade_bonus) / 100) as f32;
    (share / 100.0 * (grade_bonus as f32 / 10.0 - 2.5) + 0.5) as i32
}

/// The ailment a hit of the skill can give. The original asks for the flags in this order and takes the first.
fn ailment_of_skill(skill: &SkillTable, variables: &[(&str, f64)], random: &mut fastrand::Rng) -> Option<SkillAilment> {
    let kinds = [(FLAG_STUN, AilmentKind::Stun), (FLAG_SLOW, AilmentKind::Slow), (FLAG_FIRE_CONTINUED, AilmentKind::Fire), (FLAG_POISON, AilmentKind::Poison), (FLAG_BLEEDING, AilmentKind::Bleeding)];
    let (_, kind) = kinds.into_iter().find(|(flag, _)| skill.flag & flag != 0)?;
    let amount = evaluate(&skill.point_poly2.to_text_lossy(), variables, random) as i32;
    let duration = evaluate(&skill.duration_poly2.to_text_lossy(), variables, random) as i32;
    Some(SkillAilment { kind, amount, duration })
}

/// One thing a support skill does to the one it is cast on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkillEffect {
    /// Takes the running effects of the skill away first (original `RemoveAffect(skill)`).
    ClearOwn,
    /// A bonus to a point for a while (original `AddAffect`). With `replaces` the effects of the skill that run
    /// already are taken away; without it the effect is added next to them (a second point of the same skill).
    Timed { apply_on: u8, amount: i32, flag: u32, duration_seconds: i32, sp_cost: i32, replaces: bool },
    /// A change that happens at once and stays (original `PointChange`): the heals.
    Immediate { point: u8, amount: i32 },
}

/// The highest value a movement speed bonus builds on (original `GetLimitPoint(POINT_MOV_SPEED)`, used as `maxv`).
const MOVEMENT_SPEED_LIMIT: f64 = 200.0;

/// Original `ComputeSkill`, the support part: what a buff, heal or other skill without damage does to its target.
/// The formulas use the numbers of the caster (`k`, `lv`, `iq`, ...). Skills that start a continuous effect with a
/// cost per second (`MUYEONG`) and the charge skills are not part of this.
pub fn support_effects(skill: &SkillTable, caster: &SkillCaster, random: &mut fastrand::Rng) -> Vec<SkillEffect> {
    let power_factor = power_factor(skill, caster.power());
    let variables = [
        ("k", power_factor),
        ("lv", f64::from(caster.level)),
        ("iq", f64::from(caster.intelligence)),
        ("str", f64::from(caster.strength)),
        ("dex", f64::from(caster.dexterity)),
        ("con", f64::from(caster.constitution)),
        ("def", f64::from(caster.defense_grade)),
        ("odef", f64::from(caster.defense_grade)),
        ("maxhp", caster.max_hit_points as f64),
        ("maxsp", caster.max_spell_points as f64),
        ("maxv", MOVEMENT_SPEED_LIMIT),
        ("chain", 0.0),
        ("atk", 0.0),
        ("ar", 1.0),
        ("wep", 0.0),
        ("mtk", 0.0),
        ("mwep", 0.0),
        ("horse_level", 0.0),
    ];
    let grand_master = caster.is_grand_master();
    let on = |name: &str| point_by_skill_name(name).unwrap_or(POINT_NONE) as u8;
    let (point_on, point_on2, point_on3) = (on(&skill.point_on.to_text_lossy()), on(&skill.point_on2.to_text_lossy()), on(&skill.point_on3.to_text_lossy()));
    let first_formula = if grand_master { skill.master_bonus_poly.to_text_lossy() } else { skill.point_poly.to_text_lossy() };
    let amount = evaluate(&first_formula, &variables, random) as i32;
    let amount2 = evaluate(&skill.point_poly2.to_text_lossy(), &variables, random) as i32;
    let amount3 = evaluate(&skill.point_poly3.to_text_lossy(), &variables, random) as i32;
    let mut duration_of = |formula: &str| match evaluate(formula, &variables, random) as i32 {
        seconds if seconds > 0 => seconds + caster.support_seconds_bonus,
        seconds => seconds,
    };
    let duration = duration_of(&skill.duration_poly.to_text_lossy());
    let duration2 = duration_of(&skill.duration_poly2.to_text_lossy());
    let duration3 = duration_of(&skill.duration_poly3.to_text_lossy());
    let sp_cost = evaluate(&skill.duration_sp_cost_poly.to_text_lossy(), &variables, random) as i32;

    let mut effects = Vec::new();
    let mut added = false;
    if duration > 0 {
        if point_on2 != POINT_NONE as u8 {
            // Two points: the effects of the last cast go first, the second point is added, then the first.
            effects.push(SkillEffect::ClearOwn);
            if duration2 > 0 {
                effects.push(SkillEffect::Timed { apply_on: point_on2, amount: amount2, flag: skill.affect_flag2, duration_seconds: duration2, sp_cost: 0, replaces: false });
            } else {
                effects.push(SkillEffect::Immediate { point: point_on2, amount: amount2 });
            }
            effects.push(SkillEffect::Timed { apply_on: point_on, amount, flag: skill.affect_flag, duration_seconds: duration, sp_cost, replaces: false });
        } else {
            effects.push(SkillEffect::Timed { apply_on: point_on, amount, flag: skill.affect_flag, duration_seconds: duration, sp_cost, replaces: true });
        }
        added = true;
    } else {
        if point_on != POINT_NONE as u8 {
            effects.push(SkillEffect::Immediate { point: point_on, amount });
        }
        if point_on2 != POINT_NONE as u8 {
            effects.push(SkillEffect::ClearOwn);
            if duration2 > 0 {
                effects.push(SkillEffect::Timed { apply_on: point_on2, amount: amount2, flag: skill.affect_flag2, duration_seconds: duration2, sp_cost: 0, replaces: false });
            } else {
                effects.push(SkillEffect::Immediate { point: point_on2, amount: amount2 });
            }
        }
    }
    // The third point only belongs to the grand masters.
    if point_on3 != POINT_NONE as u8 && grand_master {
        if duration3 > 0 {
            effects.push(SkillEffect::Timed { apply_on: point_on3, amount: amount3, flag: 0, duration_seconds: duration3, sp_cost: 0, replaces: !added });
        } else {
            effects.push(SkillEffect::Immediate { point: point_on3, amount: amount3 });
        }
    }
    effects
}

/// The skills of the dagger and claw classes that hit harder with their own weapon, and `AMSEOP` out of the camouflage
/// (original special cases in `FuncSplashDamage`). The extra damage when hitting from behind (`AMSEOP`) needs the facing
/// of the victim, which is not tracked yet, so it is left out.
fn damage_adjustment(skill_vnum: u32, weapon: Option<WeaponNumbers>, is_camouflaged: bool) -> f64 {
    let sub_type = weapon.map(|weapon| weapon.sub_type);
    match skill_vnum {
        SKILL_AMSEOP => 1.0 + if sub_type == Some(WEAPON_DAGGER) { 0.5 } else { 0.0 } + if is_camouflaged { 0.5 } else { 0.0 },
        SKILL_GUNGSIN if sub_type == Some(WEAPON_DAGGER) => 1.35,
        SKILL_GONGDAB if sub_type == Some(WEAPON_CLAW) => 1.35,
        _ => 1.0,
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/skill_casting.rs"]
mod tests;
