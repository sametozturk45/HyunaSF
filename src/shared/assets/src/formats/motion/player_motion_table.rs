//! The motions of the player races. Unlike mobs these are not in a data file: the client builds them in code
//! (`CPythonLoading::__LoadRace` and `__Load<Job>Ex`, `UserInterface/PythonLoading.cpp`, tables in
//! `PythonLoading.hpp`; built with `ENABLE_WOLFMAN_CHARACTER` and `ENABLE_ACCE_COSTUME_SYSTEM`, without
//! `ENABLE_678TH_SKILL` and `ENABLE_EXPRESSING_EMOTION`). This module is that code as data, so the Rust client
//! registers the same `(mode, motion) -> .msa` set in the same order.
//!
//! Layout of a player race folder (`d:/ymir work/pc/warrior/`):
//!
//! ```text
//! intro/  general/  skill/  action/  wedding/  fishing/      shared by every job
//! onehand_sword/ twohand_sword/ dualhand_sword/ bow/ fan/ bell/ claw/            weapon modes of the job
//! horse/  horse_onehand_sword/ horse_twohand_sword/ horse_dualhand_sword/ horse_bow/ horse_fan/ horse_bell/ horse_claw/
//! ```
//!
//! The order matters: when a motion has several files the first registered one is variant 0, and the client sets
//! variant 0 of the general `WAIT` to 70 % (warrior, assassin) or 50 % (wolfman) after registering it.

use super::motion_list::MotionRegistration;
use super::motion_names::motion_name::*;
use super::motion_names::{MotionMode, MotionName};

/// The player races (`CRaceData::RACE_*`); the number is the race vnum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayerRace {
    WarriorMale = 0,
    AssassinFemale = 1,
    SuraMale = 2,
    ShamanFemale = 3,
    WarriorFemale = 4,
    AssassinMale = 5,
    SuraFemale = 6,
    ShamanMale = 7,
    WolfmanMale = 8,
}

/// The job of a player race; decides weapons, skills and bones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayerJob {
    Warrior,
    Assassin,
    Sura,
    Shaman,
    Wolfman,
}

impl PlayerRace {
    pub const ALL: [PlayerRace; 9] = [Self::WarriorMale, Self::WarriorFemale, Self::AssassinFemale, Self::AssassinMale, Self::SuraMale, Self::SuraFemale, Self::ShamanFemale, Self::ShamanMale, Self::WolfmanMale];

    pub fn from_vnum(vnum: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|race| race.vnum() == vnum)
    }

    pub fn vnum(self) -> u32 {
        self as u32
    }

    /// `chr.RaceToSex`.
    pub fn is_male(self) -> bool {
        matches!(self, Self::WarriorMale | Self::AssassinMale | Self::SuraMale | Self::ShamanMale | Self::WolfmanMale)
    }

    pub fn job(self) -> PlayerJob {
        match self {
            Self::WarriorMale | Self::WarriorFemale => PlayerJob::Warrior,
            Self::AssassinFemale | Self::AssassinMale => PlayerJob::Assassin,
            Self::SuraMale | Self::SuraFemale => PlayerJob::Sura,
            Self::ShamanFemale | Self::ShamanMale => PlayerJob::Shaman,
            Self::WolfmanMale => PlayerJob::Wolfman,
        }
    }

    /// The race description at the pack root (`g_vRaceData`).
    pub fn description_file(self) -> &'static str {
        match self {
            Self::WarriorMale => "warrior_m.msm",
            Self::WarriorFemale => "warrior_w.msm",
            Self::AssassinFemale => "assassin_w.msm",
            Self::AssassinMale => "assassin_m.msm",
            Self::SuraMale => "sura_m.msm",
            Self::SuraFemale => "sura_w.msm",
            Self::ShamanFemale => "shaman_w.msm",
            Self::ShamanMale => "shaman_m.msm",
            Self::WolfmanMale => "wolfman_m.msm",
        }
    }

    /// The motion folder, ending with `/` (`g_vRaceData`).
    pub fn directory(self) -> &'static str {
        match self {
            Self::WarriorMale => "d:/ymir work/pc/warrior/",
            Self::WarriorFemale => "d:/ymir work/pc2/warrior/",
            Self::AssassinFemale => "d:/ymir work/pc/assassin/",
            Self::AssassinMale => "d:/ymir work/pc2/assassin/",
            Self::SuraMale => "d:/ymir work/pc/sura/",
            Self::SuraFemale => "d:/ymir work/pc2/sura/",
            Self::ShamanFemale => "d:/ymir work/pc/shaman/",
            Self::ShamanMale => "d:/ymir work/pc2/shaman/",
            Self::WolfmanMale => "d:/ymir work/pc3/wolfman/",
        }
    }
}

/// The bones equipment hangs on (`RegisterAttachingBoneName`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EquipmentBones {
    pub weapon: &'static str,
    /// Second weapon / shield hand (assassin, shaman, wolfman).
    pub left_weapon: Option<&'static str>,
    /// Shoulder sash (`ENABLE_ACCE_COSTUME_SYSTEM`).
    pub sash: &'static str,
}

impl PlayerJob {
    pub fn equipment_bones(self) -> EquipmentBones {
        const SASH: &str = "Bip01 Spine2";
        match self {
            Self::Warrior => EquipmentBones { weapon: "equip_right_hand", left_weapon: None, sash: SASH },
            Self::Assassin | Self::Shaman => EquipmentBones { weapon: "equip_right", left_weapon: Some("equip_left"), sash: SASH },
            Self::Sura => EquipmentBones { weapon: "equip_right", left_weapon: None, sash: SASH },
            Self::Wolfman => EquipmentBones { weapon: "equip_right_weapon", left_weapon: Some("equip_left_weapon"), sash: SASH },
        }
    }
}

/// One step list of a combo: pressing attack repeatedly plays these motions in order (`RegisterComboAttack`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComboSequence {
    pub mode: MotionMode,
    /// 0, 1 or 2 (`COMBO_TYPE_1..3`); the server picks the type.
    pub combo_type: u8,
    pub steps: Vec<MotionName>,
}

type MotionEntry = (MotionName, &'static str, u8);

const INTRO: [MotionEntry; 3] = [(INTRO_WAIT, "wait.msa", 0), (INTRO_SELECTED, "selected.msa", 0), (INTRO_NOT_SELECTED, "not_selected.msa", 0)];

const GENERAL: [MotionEntry; 13] = [(WAIT, "wait.msa", 0), (WALK, "walk.msa", 0), (RUN, "run.msa", 0), (DAMAGE, "damage.msa", 50), (DAMAGE, "damage_1.msa", 50), (DAMAGE_BACK, "damage_2.msa", 50), (DAMAGE_BACK, "damage_3.msa", 50), (DAMAGE_FLYING, "damage_flying.msa", 0), (STAND_UP, "falling_stand.msa", 0), (DAMAGE_FLYING_BACK, "back_damage_flying.msa", 0), (STAND_UP_BACK, "back_falling_stand.msa", 0), (DEAD, "dead.msa", 0), (DIG, "dig.msa", 0)];

/// The wolfman's general set (`g_vNewGeneralMotionData`).
const NEW_GENERAL: [MotionEntry; 13] = [(WAIT, "wait.msa", 0), (WALK, "walk.msa", 0), (RUN, "run.msa", 0), (DAMAGE, "front_damage.msa", 50), (DAMAGE, "front_damage1.msa", 50), (DAMAGE_BACK, "back_damage.msa", 50), (DAMAGE_BACK, "back_damage1.msa", 50), (DAMAGE_FLYING, "front_damage_flying.msa", 0), (STAND_UP, "front_falling_standup.msa", 0), (DAMAGE_FLYING_BACK, "back_damage_flying.msa", 0), (STAND_UP_BACK, "back_falling_standup.msa", 0), (DEAD, "dead.msa", 0), (DIG, "dig.msa", 0)];

const WEDDING: [MotionEntry; 3] = [(WAIT, "wait.msa", 0), (WALK, "walk.msa", 0), (RUN, "walk.msa", 0)];

const FISHING: [MotionEntry; 9] = [(WAIT, "wait.msa", 0), (WALK, "walk.msa", 0), (RUN, "run.msa", 0), (FISHING_THROW, "throw.msa", 0), (FISHING_WAIT, "fishing_wait.msa", 0), (FISHING_STOP, "fishing_cancel.msa", 0), (FISHING_REACT, "fishing_react.msa", 0), (FISHING_CATCH, "fishing_catch.msa", 0), (FISHING_FAIL, "fishing_fail.msa", 0)];

const GUILD_SKILLS: [MotionEntry; 6] = [(SKILL + 101, "guild_yongsinuipi.msa", 0), (SKILL + 102, "guild_yongsinuichukbok.msa", 0), (SKILL + 103, "guild_seonghwigap.msa", 0), (SKILL + 104, "guild_gasokhwa.msa", 0), (SKILL + 105, "guild_yongsinuibunno.msa", 0), (SKILL + 106, "guild_jumunsul.msa", 0)];

/// Emotes (`g_vActionMotionData`), in the order the client lists them.
fn action_motions() -> Vec<(MotionName, String, u8)> {
    let owned = |name: MotionName, file: &str| (name, file.to_owned(), 0);
    let mut actions = vec![owned(CLAP, "clap.msa"), owned(CHEERS_1, "cheers_1.msa"), owned(CHEERS_2, "cheers_2.msa")];
    actions.extend((0..6).map(|offset| owned(DANCE_1 + offset, &format!("dance_{}.msa", offset + 1))));
    const FEELINGS: [&str; 9] = ["congratulation", "forgive", "angry", "attractive", "sad", "shy", "cheerup", "banter", "joy"];
    actions.extend(FEELINGS.iter().zip(0..).map(|(feeling, offset)| owned(CONGRATULATION + offset, &format!("{feeling}.msa"))));
    const PARTNERS: [&str; JOB_COUNT as usize] = ["warrior", "assassin", "sura", "shaman", "wolfman"];
    actions.extend(PARTNERS.iter().zip(0..).map(|(partner, offset)| owned(FRENCH_KISS_WITH_WARRIOR + offset, &format!("french_kiss_with_{partner}.msa"))));
    actions.extend(PARTNERS.iter().zip(0..).map(|(partner, offset)| owned(KISS_WITH_WARRIOR + offset, &format!("kiss_with_{partner}.msa"))));
    actions.extend((0..JOB_COUNT).map(|offset| owned(SLAP_HIT_WITH_WARRIOR + offset, "slap_hit.msa")));
    actions.extend((0..JOB_COUNT).map(|offset| owned(SLAP_HURT_WITH_WARRIOR + offset, "slap_hurt.msa")));
    actions
}

/// The damage file names of a weapon mode: old jobs `damage*.msa`, the wolfman `front/back_damage*.msa`.
#[derive(Clone, Copy)]
enum DamageFiles {
    Numbered,
    FrontBack,
}

/// A weapon mode: waits with their weights, walk, run, two front and two back damages, and `combo_count` combo steps
/// (`combo_01.msa` ...).
fn weapon_mode(waits: &[(&'static str, u8)], damage_files: DamageFiles, combo_count: u16) -> Vec<MotionEntry> {
    let mut entries: Vec<MotionEntry> = waits.iter().map(|(file, percentage)| (WAIT, *file, *percentage)).collect();
    entries.extend([(WALK, "walk.msa", 0), (RUN, "run.msa", 0)]);
    let damages = match damage_files {
        DamageFiles::Numbered => ["damage.msa", "damage_1.msa", "damage_2.msa", "damage_3.msa"],
        DamageFiles::FrontBack => ["front_damage.msa", "front_damage1.msa", "back_damage.msa", "back_damage1.msa"],
    };
    entries.extend([(DAMAGE, damages[0], 50), (DAMAGE, damages[1], 50), (DAMAGE_BACK, damages[2], 50), (DAMAGE_BACK, damages[3], 50)]);
    const COMBO_FILES: [&str; 8] = ["combo_01.msa", "combo_02.msa", "combo_03.msa", "combo_04.msa", "combo_05.msa", "combo_06.msa", "combo_07.msa", "combo_08.msa"];
    entries.extend(COMBO_FILES.iter().take(usize::from(combo_count)).zip(0..).map(|(file, step)| (COMBO_ATTACK_1 + step, *file, 0)));
    entries
}

const OLD_HORSE_WAITS: [MotionEntry; 3] = [(WAIT, "wait.msa", 90), (WAIT, "wait_1.msa", 9), (WAIT, "wait_2.msa", 1)];

/// The base horse mode (`horse/`).
fn horse_mode(job: PlayerJob) -> Vec<MotionEntry> {
    let mut entries: Vec<MotionEntry> = if job == PlayerJob::Wolfman {
        vec![(WAIT, "wait.msa", 90), (WAIT, "wait1.msa", 9), (WAIT, "wait2.msa", 1), (WALK, "walk.msa", 0), (RUN, "run.msa", 0), (DAMAGE, "front_damage.msa", 0), (DAMAGE_BACK, "front_damage.msa", 0)]
    } else {
        let mut entries = OLD_HORSE_WAITS.to_vec();
        entries.extend([(WALK, "walk.msa", 0), (RUN, "run.msa", 0), (DAMAGE, "damage.msa", 0), (DAMAGE_BACK, "damage.msa", 0)]);
        entries
    };
    entries.extend([(DEAD, "dead.msa", 0), (HORSE_SKILL_CHARGE, "skill_charge.msa", 0)]);
    if matches!(job, PlayerJob::Sura | PlayerJob::Wolfman) {
        entries.push((HORSE_SKILL_SPLASH, "skill_splash.msa", 0));
    }
    entries
}

/// A mounted weapon mode: three combo steps and the wild attack; warriors and assassins also splash.
fn horse_weapon_mode(job: PlayerJob) -> Vec<MotionEntry> {
    let mut entries = vec![(COMBO_ATTACK_1, "combo_01.msa", 0), (COMBO_ATTACK_2, "combo_02.msa", 0), (COMBO_ATTACK_3, "combo_03.msa", 0), (HORSE_SKILL_WILD_ATTACK, "skill_wildattack.msa", 0)];
    if matches!(job, PlayerJob::Warrior | PlayerJob::Assassin) {
        entries.push((HORSE_SKILL_SPLASH, "skill_splash.msa", 0));
    }
    entries
}

/// Skill slot -> file stem of a job's skills (`vSkillGradeMotionData`).
fn skill_stems(job: PlayerJob) -> &'static [(MotionName, &'static str)] {
    match job {
        PlayerJob::Warrior => &[(1, "samyeon"), (2, "palbang"), (3, "jeongwi"), (4, "geomgyeong"), (5, "tanhwan"), (9, "finish"), (16, "gigongcham"), (17, "gyeoksan"), (18, "daejin"), (19, "cheongeun"), (20, "geompung"), (24, "finish")],
        PlayerJob::Assassin => &[(1, "amseup"), (2, "gungsin"), (3, "charyun"), (4, "eunhyeong"), (5, "sangong"), (6, "seomjeon"), (9, "ilgangpyo"), (16, "yeonsa"), (17, "gwangyeok"), (18, "hwajo"), (19, "gyeonggong"), (20, "dokgigung"), (21, "seomgwang"), (24, "pungraepo")],
        PlayerJob::Sura => &[(1, "swaeryeong"), (2, "yonggwon"), (3, "gwigeom"), (4, "gongpo"), (5, "jumagap"), (6, "pabeop"), (9, "akgi"), (16, "maryeong"), (17, "hwayeom"), (18, "muyeong"), (19, "heuksin"), (20, "tusok"), (21, "mahwan"), (24, "akgi_dark")],
        PlayerJob::Shaman => &[(1, "bipabu"), (2, "yongpa"), (3, "paeryong"), (4, "hosin"), (5, "boho"), (6, "gicheon"), (9, "meteo"), (16, "noejeon"), (17, "byeorak"), (18, "pokroe"), (19, "jeongeop"), (20, "kwaesok"), (21, "jeungryeok"), (24, "chunwoon")],
        PlayerJob::Wolfman => &[(1, "split_Slash"), (2, "wind_death"), (3, "reef_attack"), (4, "wreckage"), (5, "red_possession"), (6, "blue_possession"), (9, "pungwoo")],
    }
}

/// The shaman's grade 0 skills have their own file names (`*_target` for buffs).
const SHAMAN_FIRST_GRADE_SKILLS: [(MotionName, &str); 12] = [(1, "bipabu.msa"), (2, "yongpa.msa"), (3, "paeryong.msa"), (4, "hosin_target.msa"), (5, "boho_target.msa"), (6, "gicheon_target.msa"), (16, "noejeon.msa"), (17, "byeorak.msa"), (18, "pokroe.msa"), (19, "jeongeop_target.msa"), (20, "kwaesok_target.msa"), (21, "jeungryeok_target.msa")];

/// Skill grades with their own motions (`CPythonSkill::SKILL_EFFECT_COUNT`).
const SKILL_GRADE_COUNT: MotionName = 4;

/// Every skill motion: grade `g` of slot `s` is motion `SKILL + g * 25 + s`; file `<stem>.msa` for grade 0 and
/// `<stem>_<g + 1>.msa` after (the wolfman's files are `<stem>_<g>.msa`); then the guild skills.
fn skill_motions(job: PlayerJob) -> Vec<(MotionName, String, u8)> {
    let mut entries: Vec<(MotionName, String, u8)> = Vec::new();
    let first_grade = if job == PlayerJob::Shaman {
        entries.extend(SHAMAN_FIRST_GRADE_SKILLS.iter().map(|(slot, file)| (SKILL + slot, (*file).to_owned(), 0)));
        1
    } else {
        0
    };
    for grade in first_grade..SKILL_GRADE_COUNT {
        for (slot, stem) in skill_stems(job) {
            let suffix = match (grade, job) {
                (0, _) => String::new(),
                (_, PlayerJob::Wolfman) => format!("_{grade}"),
                _ => format!("_{}", grade + 1),
            };
            entries.push((SKILL + grade * SKILL_GRADE_GAP + slot, format!("{stem}{suffix}.msa"), 0));
        }
    }
    entries.extend(GUILD_SKILLS.iter().map(|(name, file, percentage)| (*name, (*file).to_owned(), *percentage)));
    entries
}

/// Builds the registration list the way the client calls `RegisterMotionData`.
struct RegistrationBuilder {
    directory: &'static str,
    registrations: Vec<MotionRegistration>,
}

impl RegistrationBuilder {
    fn add<'entry>(&mut self, mode: MotionMode, folder: &str, entries: impl IntoIterator<Item = (MotionName, &'entry str, u8)>) {
        for (name, file, percentage) in entries {
            self.registrations.push(MotionRegistration { mode, name, motion_file: format!("{}{folder}{file}", self.directory), percentage });
        }
    }

    /// `SetMotionRandomWeight(mode, name, 0, percentage)`: the first file of the motion gets a new weight.
    fn set_first_variant_weight(&mut self, mode: MotionMode, name: MotionName, percentage: u8) {
        if let Some(first) = self.registrations.iter_mut().find(|registration| registration.mode == mode && registration.name == name) {
            first.percentage = percentage;
        }
    }
}

/// Every motion the client registers for a player race, in its order. Files that fail to load are skipped by the
/// client (`RegisterMotionData` returns null); the caller does the same.
pub fn player_motion_registrations(race: PlayerRace) -> Vec<MotionRegistration> {
    use MotionMode::*;
    let job = race.job();
    let mut builder = RegistrationBuilder { directory: race.directory(), registrations: Vec::new() };
    let tuples = |entries: &[MotionEntry]| entries.to_vec();

    builder.add(General, "intro/", tuples(&INTRO));
    builder.add(General, "general/", tuples(if job == PlayerJob::Wolfman { &NEW_GENERAL } else { &GENERAL }));
    let general_extra: Vec<MotionEntry> = match job {
        PlayerJob::Warrior | PlayerJob::Assassin => {
            builder.set_first_variant_weight(General, WAIT, 70);
            vec![(WAIT, "wait_1.msa", 30), (COMBO_ATTACK_1, "attack.msa", 50), (COMBO_ATTACK_1, "attack_1.msa", 50)]
        }
        PlayerJob::Sura | PlayerJob::Shaman => vec![(COMBO_ATTACK_1, "attack.msa", 50), (COMBO_ATTACK_1, "attack_1.msa", 50)],
        PlayerJob::Wolfman => {
            builder.set_first_variant_weight(General, WAIT, 50);
            vec![(WAIT, "wait1.msa", 30), (WAIT, "wait2.msa", 30), (COMBO_ATTACK_1, "attack1.msa", 50), (COMBO_ATTACK_1, "attack2.msa", 50)]
        }
    };
    builder.add(General, "general/", general_extra);

    let skill_mode = if job == PlayerJob::Wolfman { Claw } else { General };
    let skills = skill_motions(job);
    builder.add(skill_mode, "skill/", skills.iter().map(|(name, file, percentage)| (*name, file.as_str(), *percentage)));

    let actions = action_motions();
    let borrowed = || actions.iter().map(|(name, file, percentage)| (*name, file.as_str(), *percentage));
    builder.add(General, "action/", borrowed());
    builder.add(WeddingDress, "action/", borrowed());
    builder.add(WeddingDress, "wedding/", tuples(&WEDDING));

    let old_waits_even: [(&str, u8); 2] = [("wait.msa", 50), ("wait_1.msa", 50)];
    let old_waits_mostly_first: [(&str, u8); 2] = [("wait.msa", 70), ("wait_1.msa", 30)];
    let single_wait: [(&str, u8); 1] = [("wait.msa", 0)];
    match job {
        PlayerJob::Warrior => {
            builder.add(OneHandSword, "onehand_sword/", weapon_mode(&old_waits_even, DamageFiles::Numbered, 7));
            builder.add(TwoHandSword, "twohand_sword/", weapon_mode(&old_waits_mostly_first, DamageFiles::Numbered, 7));
            builder.add(Fishing, "fishing/", tuples(&FISHING));
            builder.add(Horse, "horse/", horse_mode(job));
            builder.add(HorseOneHandSword, "horse_onehand_sword/", horse_weapon_mode(job));
            builder.add(HorseTwoHandSword, "horse_twohand_sword/", horse_weapon_mode(job));
        }
        PlayerJob::Assassin => {
            builder.add(OneHandSword, "onehand_sword/", weapon_mode(&old_waits_mostly_first, DamageFiles::Numbered, 7));
            builder.add(DualHandSword, "dualhand_sword/", weapon_mode(&old_waits_mostly_first, DamageFiles::Numbered, 8));
            let mut bow = weapon_mode(&old_waits_mostly_first, DamageFiles::Numbered, 0);
            bow.push((COMBO_ATTACK_1, "attack.msa", 0));
            builder.add(Bow, "bow/", bow);
            builder.add(Fishing, "fishing/", tuples(&FISHING));
            builder.add(Horse, "horse/", horse_mode(job));
            builder.add(HorseOneHandSword, "horse_onehand_sword/", horse_weapon_mode(job));
            builder.add(HorseDualHandSword, "horse_dualhand_sword/", horse_weapon_mode(job));
            let mut horse_bow = OLD_HORSE_WAITS.to_vec();
            horse_bow.extend([(RUN, "run.msa", 0), (DAMAGE, "damage.msa", 0), (DEAD, "dead.msa", 0), (COMBO_ATTACK_1, "attack.msa", 0), (HORSE_SKILL_WILD_ATTACK, "skill_wildattack.msa", 0), (HORSE_SKILL_SPLASH, "skill_splash.msa", 0)]);
            builder.add(HorseBow, "horse_bow/", horse_bow);
        }
        PlayerJob::Sura => {
            builder.add(OneHandSword, "onehand_sword/", weapon_mode(&single_wait, DamageFiles::Numbered, 7));
            builder.add(Fishing, "fishing/", tuples(&FISHING));
            builder.add(Horse, "horse/", horse_mode(job));
            builder.add(HorseOneHandSword, "horse_onehand_sword/", horse_weapon_mode(job));
        }
        PlayerJob::Shaman => {
            builder.add(Fan, "fan/", weapon_mode(&single_wait, DamageFiles::Numbered, 7));
            builder.add(Bell, "bell/", weapon_mode(&single_wait, DamageFiles::Numbered, 7));
            builder.add(Fishing, "fishing/", tuples(&FISHING));
            builder.add(Horse, "horse/", horse_mode(job));
            builder.add(HorseFan, "horse_fan/", horse_weapon_mode(job));
            builder.add(HorseBell, "horse_bell/", horse_weapon_mode(job));
        }
        PlayerJob::Wolfman => {
            builder.add(Claw, "claw/", weapon_mode(&[("wait.msa", 50), ("wait1.msa", 30), ("wait2.msa", 20)], DamageFiles::FrontBack, 7));
            builder.add(Fishing, "fishing/", tuples(&FISHING));
            // The client registers the wolfman's `horse/` files in the mounted claw mode; there is no plain horse
            // mode for the wolfman.
            builder.add(HorseClaw, "horse/", horse_mode(job));
            builder.add(HorseClaw, "horse_claw/", horse_weapon_mode(job));
        }
    }
    builder.registrations
}

/// The combo step lists of every mode the race fights in (`__LoadComboType`, `__LoadHorseComboType`).
pub fn player_combo_sequences(race: PlayerRace) -> Vec<ComboSequence> {
    use MotionMode::*;
    let job = race.job();
    let modes: &[MotionMode] = match job {
        PlayerJob::Warrior => &[General, OneHandSword, TwoHandSword, HorseOneHandSword, HorseTwoHandSword],
        PlayerJob::Assassin => &[General, OneHandSword, DualHandSword, Bow, HorseOneHandSword, HorseDualHandSword, HorseBow],
        PlayerJob::Sura => &[General, OneHandSword, HorseOneHandSword],
        PlayerJob::Shaman => &[General, Fan, Bell, HorseFan, HorseBell],
        PlayerJob::Wolfman => &[General, Claw, HorseClaw],
    };
    let combo = |mode: MotionMode, combo_type: u8, steps: &[MotionName]| ComboSequence { mode, combo_type, steps: steps.to_vec() };
    let mut sequences = Vec::new();
    for &mode in modes {
        match mode {
            General | Bow | HorseBow => sequences.push(combo(mode, 0, &[COMBO_ATTACK_1])),
            OneHandSword | TwoHandSword | Fan | Bell | Claw => sequences.extend([combo(mode, 0, &[COMBO_ATTACK_1, COMBO_ATTACK_2, COMBO_ATTACK_3, COMBO_ATTACK_4]), combo(mode, 1, &[COMBO_ATTACK_1, COMBO_ATTACK_2, COMBO_ATTACK_3, COMBO_ATTACK_5, COMBO_ATTACK_7]), combo(mode, 2, &[COMBO_ATTACK_1, COMBO_ATTACK_2, COMBO_ATTACK_3, COMBO_ATTACK_5, COMBO_ATTACK_6, COMBO_ATTACK_4])]),
            DualHandSword => sequences.extend([combo(mode, 0, &[COMBO_ATTACK_1, COMBO_ATTACK_2, COMBO_ATTACK_3, COMBO_ATTACK_4]), combo(mode, 1, &[COMBO_ATTACK_1, COMBO_ATTACK_2, COMBO_ATTACK_3, COMBO_ATTACK_5, COMBO_ATTACK_7]), combo(mode, 2, &[COMBO_ATTACK_1, COMBO_ATTACK_2, COMBO_ATTACK_3, COMBO_ATTACK_5, COMBO_ATTACK_6, COMBO_ATTACK_8])]),
            _ => sequences.push(combo(mode, 0, &[COMBO_ATTACK_1, COMBO_ATTACK_2, COMBO_ATTACK_3])),
        }
    }
    sequences
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/motion/player_motion_table.rs"]
mod tests;
