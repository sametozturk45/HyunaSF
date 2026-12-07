//! The numbers the client gives to motion modes (what the character holds / rides) and motion names (what it does),
//! and the category every name falls into. Mirrors `CRaceMotionData::EMode`, `EName`, `EType` and
//! `CRaceMotionData::SetName` (`GameLib/RaceMotionData.h`, `.cpp`) with `ENABLE_WOLFMAN_CHARACTER` on, as the
//! client is built (`UserInterface/Locale_inc.h`).
//!
//! A motion is addressed by `(mode, name)`; one name may have several files (random variants with a percentage).

/// What the character holds or rides; selects the set of motions (`CRaceMotionData::EMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum MotionMode {
    Reserved = 0,
    General = 1,
    OneHandSword = 2,
    TwoHandSword = 3,
    DualHandSword = 4,
    Bow = 5,
    Fan = 6,
    Bell = 7,
    Fishing = 8,
    Horse = 9,
    HorseOneHandSword = 10,
    HorseTwoHandSword = 11,
    HorseDualHandSword = 12,
    HorseBow = 13,
    HorseFan = 14,
    HorseBell = 15,
    WeddingDress = 16,
    Claw = 17,
    HorseClaw = 18,
}

impl MotionMode {
    pub const ALL: [MotionMode; 19] = [Self::Reserved, Self::General, Self::OneHandSword, Self::TwoHandSword, Self::DualHandSword, Self::Bow, Self::Fan, Self::Bell, Self::Fishing, Self::Horse, Self::HorseOneHandSword, Self::HorseTwoHandSword, Self::HorseDualHandSword, Self::HorseBow, Self::HorseFan, Self::HorseBell, Self::WeddingDress, Self::Claw, Self::HorseClaw];

    pub fn from_number(number: u8) -> Option<Self> {
        Self::ALL.get(usize::from(number)).copied()
    }

    pub fn number(self) -> u8 {
        self as u8
    }
}

/// Motion name numbers (`CRaceMotionData::EName`). A plain number rather than an enum because skills occupy a range
/// (`SKILL ..= SKILL_END`: skill motion = `SKILL + skill grade * 25 + skill slot`) and data files may name any value.
pub type MotionName = u16;

pub mod motion_name {
    use super::MotionName;

    pub const NONE: MotionName = 0;
    pub const WAIT: MotionName = 1;
    pub const WALK: MotionName = 2;
    pub const RUN: MotionName = 3;
    pub const CHANGE_WEAPON: MotionName = 4;
    pub const DAMAGE: MotionName = 5;
    pub const DAMAGE_FLYING: MotionName = 6;
    pub const STAND_UP: MotionName = 7;
    pub const DAMAGE_BACK: MotionName = 8;
    pub const DAMAGE_FLYING_BACK: MotionName = 9;
    pub const STAND_UP_BACK: MotionName = 10;
    pub const DEAD: MotionName = 11;
    pub const DEAD_BACK: MotionName = 12;
    pub const NORMAL_ATTACK: MotionName = 13;
    /// `COMBO_ATTACK_1 + n` for the n-th (0 based) of eight combo steps.
    pub const COMBO_ATTACK_1: MotionName = 14;
    pub const COMBO_ATTACK_2: MotionName = 15;
    pub const COMBO_ATTACK_3: MotionName = 16;
    pub const COMBO_ATTACK_4: MotionName = 17;
    pub const COMBO_ATTACK_5: MotionName = 18;
    pub const COMBO_ATTACK_6: MotionName = 19;
    pub const COMBO_ATTACK_7: MotionName = 20;
    pub const COMBO_ATTACK_8: MotionName = 21;
    pub const INTRO_WAIT: MotionName = 22;
    pub const INTRO_SELECTED: MotionName = 23;
    pub const INTRO_NOT_SELECTED: MotionName = 24;
    pub const SPAWN: MotionName = 25;
    pub const FISHING_THROW: MotionName = 26;
    pub const FISHING_WAIT: MotionName = 27;
    pub const FISHING_STOP: MotionName = 28;
    pub const FISHING_REACT: MotionName = 29;
    pub const FISHING_CATCH: MotionName = 30;
    pub const FISHING_FAIL: MotionName = 31;
    pub const STOP: MotionName = 32;
    /// `SPECIAL_1 + n` for n in 0..6.
    pub const SPECIAL_1: MotionName = 33;
    pub const SPECIAL_6: MotionName = 38;
    pub const SKILL: MotionName = 50;
    /// The last skill motion (`NAME_SKILL + SKILL_NUM`, 255 skill slots).
    pub const SKILL_END: MotionName = SKILL + 255;
    pub const CLAP: MotionName = 306;
    pub const CHEERS_1: MotionName = 307;
    pub const CHEERS_2: MotionName = 308;
    /// `KISS_WITH_WARRIOR + job` (warrior, assassin, sura, shaman, wolfman).
    pub const KISS_WITH_WARRIOR: MotionName = 309;
    pub const FRENCH_KISS_WITH_WARRIOR: MotionName = 314;
    pub const SLAP_HIT_WITH_WARRIOR: MotionName = 319;
    pub const SLAP_HURT_WITH_WARRIOR: MotionName = 324;
    pub const DIG: MotionName = 329;
    /// `DANCE_1 + n` for n in 0..6.
    pub const DANCE_1: MotionName = 330;
    pub const DANCE_6: MotionName = 335;
    pub const CONGRATULATION: MotionName = 347;
    pub const FORGIVE: MotionName = 348;
    pub const ANGRY: MotionName = 349;
    pub const ATTRACTIVE: MotionName = 350;
    pub const SAD: MotionName = 351;
    pub const SHY: MotionName = 352;
    pub const CHEERUP: MotionName = 353;
    pub const BANTER: MotionName = 354;
    pub const JOY: MotionName = 355;

    /// Number of player jobs the kiss / slap motions are listed for.
    pub const JOB_COUNT: MotionName = 5;
    /// Distance between the grades of one skill (`CPythonSkill::SKILL_GRADEGAP`).
    pub const SKILL_GRADE_GAP: MotionName = 25;
    /// Horse skills (`EHorseSkill`, `UserInterface/PythonLoading.hpp`).
    pub const HORSE_SKILL_WILD_ATTACK: MotionName = SKILL + 121;
    pub const HORSE_SKILL_CHARGE: MotionName = SKILL + 122;
    pub const HORSE_SKILL_SPLASH: MotionName = SKILL + 123;
}

/// What kind of motion a name is (`CRaceMotionData::EType`); decides e.g. whether the motion locks input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MotionCategory {
    None,
    Wait,
    Move,
    Attack,
    Combo,
    Damage,
    Knockdown,
    Die,
    Skill,
    StandUp,
    Event,
    Fishing,
}

impl MotionCategory {
    /// `CRaceMotionData::SetName`. Names the client does not know fall into `None` (the client logs an error).
    pub fn of(name: MotionName) -> Self {
        use motion_name::*;
        match name {
            WAIT | INTRO_WAIT | STOP => Self::Wait,
            WALK | RUN => Self::Move,
            DAMAGE | DAMAGE_BACK => Self::Damage,
            DAMAGE_FLYING | DAMAGE_FLYING_BACK => Self::Knockdown,
            STAND_UP | STAND_UP_BACK => Self::StandUp,
            DEAD | DEAD_BACK => Self::Die,
            NORMAL_ATTACK => Self::Attack,
            COMBO_ATTACK_1..=COMBO_ATTACK_8 => Self::Combo,
            FISHING_THROW..=FISHING_FAIL => Self::Fishing,
            SKILL..=SKILL_END => Self::Skill,
            SPAWN | CHANGE_WEAPON | INTRO_SELECTED | INTRO_NOT_SELECTED | SPECIAL_1..=SPECIAL_6 | CLAP | CHEERS_1 | CHEERS_2 | DIG | CONGRATULATION..=JOY => Self::Event,
            KISS_WITH_WARRIOR..=328 | DANCE_1..=DANCE_6 => Self::Event,
            _ => Self::None,
        }
    }

    /// Attacks, combos and skills lock the character until they end (`CRaceMotionData::SetType`).
    pub fn locks_input(self) -> bool {
        matches!(self, Self::Attack | Self::Combo | Self::Skill)
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/motion/motion_names.rs"]
mod tests;
