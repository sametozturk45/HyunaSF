//! From a race number to what shows it: the model and the motions it stands, walks and runs with. Players (races
//! 0..8) are described by the `.msm` files at the pack root and the client's built in motion table; monsters and
//! NPCs by `npclist.txt` (vnum -> race name), the `.msm` in the race's folder and the `motlist.txt` beside it
//! (`CRaceManager::GetRaceDataPointer`, `__LoadRaceData`, `CRaceData::RegisterMotionData`). Answers are remembered,
//! including "this race has nothing usable", so a missing file is looked for once.

use std::collections::HashMap;
use std::sync::Arc;

use glam::Vec3;
use hyunasf_assets::client_pack::PackCollection;
use hyunasf_assets::formats::character::appearance::{AppearanceSource, CharacterAppearance, CharacterParts, UnresolvedReason, resolve_appearance};
use hyunasf_assets::formats::character::item_catalog::{ItemCatalog, ItemEntry};
use hyunasf_assets::formats::character::equipment_shine::{EQUIPMENT_SHINE_PATH, EquipmentShineTable};
use hyunasf_assets::formats::eter_pack_index::normalize_pack_path;
use hyunasf_assets::formats::motion::motion_data::{MotionData, MotionEvent, MotionEventKind};
use hyunasf_assets::formats::motion::motion_list::{MotionList, MotionRegistration};
use hyunasf_assets::formats::motion::motion_names::{MotionMode, MotionName, motion_name};
use hyunasf_assets::formats::motion::player_motion_table::{PlayerRace, player_combo_sequences, player_motion_registrations};
use hyunasf_assets::formats::motion::race_data::{RaceData, Shape, SkinReplacement};
use hyunasf_assets::formats::motion::race_table::RaceTable;

use super::world_state::AttackMotion;
use crate::motion_loop::MotionLoop;

/// Pack path of the list that names the race of every monster and NPC vnum.
pub const RACE_LIST_FILE: &str = "npclist.txt";
/// The locale folder whose tables the client reads: the item table (what the equipment looks like, item names)
/// and the monster names. The tables of the locales differ only in texts.
pub const CLIENT_LANGUAGE: &str = "tr";
/// The combo the played characters swing (`COMBO_TYPE_1`; the longer ones are unlocked by a skill the server does
/// not grant yet).
const BASIC_COMBO_TYPE: u8 = 0;

/// The body shape that everybody but a dressed player is shown in (`CInstanceBase` sets shape 0).
fn first_shape_of(race_data: &RaceData) -> Option<&Shape> {
    race_data.shapes.iter().min_by_key(|shape| shape.index)
}

/// The textures the first body shape replaces: how animals of one model get their colors. A replacement whose target
/// `has_texture` does not know is left out, and the model keeps its own texture there (`CActorInstance::SetShape`).
pub fn skins_of(race_data: &RaceData, has_texture: impl Fn(&str) -> bool) -> Vec<SkinReplacement> {
    first_shape_of(race_data).map(|shape| shape.skins.iter().filter(|skin| has_texture(&skin.target)).cloned().collect()).unwrap_or_default()
}

/// The model file of a race description: that of its first body shape, else its base model
/// (`CActorInstance::SetShape`; some mounts name a base model that does not exist and are shown by their shape).
pub fn model_file_of(race_data: &RaceData) -> Option<&str> {
    let first_shape = first_shape_of(race_data).map(|shape| shape.model_file.as_str());
    first_shape.filter(|path| !path.is_empty()).or(race_data.base_model_file.as_deref()).filter(|path| !path.is_empty())
}

/// Something a motion sends flying (a `Fly` event of its script).
#[derive(Debug, Clone, PartialEq)]
pub struct MotionLaunch {
    /// Seconds into the motion.
    pub time_seconds: f32,
    /// The `.msf` script of what flies.
    pub fly_file: String,
    /// The bone it leaves from; empty for the actor's own place.
    pub bone_name: String,
    /// Beside that bone, in the actor's space.
    pub offset: [f32; 3],
}

/// Where the effect of a motion plays; the offsets are in the actor's space, in centimetres.
#[derive(Debug, Clone, PartialEq)]
pub enum MotionEffectPlace {
    /// It hangs beside this bone (an empty name: the actor's own place) and follows the actor.
    OnActor { bone_name: Arc<str>, offset: Vec3 },
    /// It stays where the actor stood when it began.
    WhereActorStands { offset: Vec3 },
    /// It stays where this bone was when it began; an actor without the bone does not show it.
    WhereBoneIs { bone_name: Arc<str>, offset: Vec3 },
    /// It is on whom the actor aims at, and follows it.
    OnTarget { offset: Vec3 },
    /// It stays where the actor aimed when it began.
    WhereTargetIs { offset: Vec3 },
}

/// An effect a motion shows (an `Effect` or `EffectToTarget` event of its script).
#[derive(Debug, Clone, PartialEq)]
pub struct MotionEffect {
    /// Seconds into the motion.
    pub time_seconds: f32,
    /// Pack path of the `.mse` file.
    pub effect_file: Arc<str>,
    pub place: MotionEffectPlace,
}

impl MotionEffect {
    /// The effect of `event`; `None` for an event that shows none (`CActorInstance::ProcessMotionEventEffectEvent`,
    /// `ProcessMotionEventEffectToTargetEvent`). What a fishing rod shows on the water is left out: nobody fishes yet.
    fn of_event(event: &MotionEvent) -> Option<Self> {
        let (effect_file, place) = match &event.kind {
            MotionEventKind::Effect { effect_file, position, bone_name, is_attaching, is_following, is_independent } => {
                let offset = Vec3::from(*position);
                let place = match (is_independent, is_attaching, is_following) {
                    (true, _, _) => MotionEffectPlace::WhereActorStands { offset },
                    (false, true, false) => MotionEffectPlace::WhereBoneIs { bone_name: bone_name.as_str().into(), offset },
                    (false, true, true) => MotionEffectPlace::OnActor { bone_name: bone_name.as_str().into(), offset },
                    // The script names a bone here too, but the effect does not hang on it.
                    (false, false, _) => MotionEffectPlace::OnActor { bone_name: "".into(), offset },
                };
                (effect_file, place)
            }
            MotionEventKind::EffectToTarget { effect_file, position, is_following, is_fishing_effect: false } => {
                let offset = Vec3::from(*position);
                (effect_file, if *is_following { MotionEffectPlace::OnTarget { offset } } else { MotionEffectPlace::WhereTargetIs { offset } })
            }
            _ => return None,
        };
        (!effect_file.is_empty()).then(|| Self { time_seconds: event.start_time, effect_file: normalize_pack_path(effect_file).into(), place })
    }
}

/// One motion ready to play: the animation and what its script says about it.
#[derive(Debug, Clone, PartialEq)]
pub struct MotionClip {
    /// Pack path of the Granny animation.
    pub animation_path: String,
    /// Seconds one play lasts according to the motion script (`MotionDuration`).
    pub duration_seconds: f32,
    /// Centimetres one play carries the character forward (length of the script's `Accumulation`); zero for
    /// motions that stay in place.
    pub distance_per_cycle: f32,
    /// For an attack: seconds into the motion at which it starts to hit, one per hit window of the script and
    /// one per extra hit among its events (`SpecialAttacking`), earliest first. Empty for motions that hit nothing.
    pub hit_times_seconds: Vec<f32>,
    /// Seconds into the motion at which it sends something flying (the script's `Fly` events), earliest first.
    pub shot_times_seconds: Vec<f32>,
    /// What flies at those times, in the same order.
    pub launches: Vec<MotionLaunch>,
    /// The effects it shows, in the order of the script.
    pub effects: Vec<MotionEffect>,
    /// For an attack: the most victims one swing hurts; `None` when the script sets no limit.
    pub hit_limit: Option<u32>,
    /// For a combo step: seconds into the motion from which the next step may start (`NextComboTime`).
    pub next_combo_time_seconds: Option<f32>,
    /// The part of the motion it goes through several times, as often as the script says. The scripts that would
    /// repeat it until something stops them (a count of -1) belong to no motion that is played; they play once.
    pub script_loop: MotionLoop,
}

impl MotionClip {
    fn from_motion_data(motion: &MotionData) -> Self {
        let distance_per_cycle = motion.accumulation.map_or(0.0, |[x, y, z]| (x * x + y * y + z * z).sqrt());
        let mut hit_times_seconds: Vec<f32> = motion.attacking.as_ref().map(|attacking| attacking.hits.iter().map(|hit| hit.start_time).collect()).unwrap_or_default();
        hit_times_seconds.extend(motion.events.iter().filter(|event| matches!(event.kind, MotionEventKind::SpecialAttacking { .. })).map(|event| event.start_time));
        hit_times_seconds.sort_by(f32::total_cmp);
        let mut launches: Vec<MotionLaunch> = motion
            .events
            .iter()
            .filter_map(|event| match &event.kind {
                MotionEventKind::Fly { fly_file, position, bone_name, is_attaching } => Some(MotionLaunch { time_seconds: event.start_time, fly_file: fly_file.clone(), bone_name: if *is_attaching { bone_name.clone() } else { String::new() }, offset: *position }),
                _ => None,
            })
            .collect();
        launches.sort_by(|first, second| first.time_seconds.total_cmp(&second.time_seconds));
        let shot_times_seconds = launches.iter().map(|launch| launch.time_seconds).collect();
        let effects = motion.events.iter().filter_map(MotionEffect::of_event).collect();
        let hit_limit = motion.attacking.as_ref().and_then(|attacking| u32::try_from(attacking.attack.hit_limit_count).ok()).filter(|limit| *limit > 0);
        let next_combo_time_seconds = motion.combo_input.as_ref().map(|combo_input| combo_input.next_combo_time);
        let script_loop = motion.loop_data.map_or(MotionLoop::NONE, |loop_data| MotionLoop::new(loop_data.start_time, loop_data.end_time, u32::try_from(loop_data.loop_count).unwrap_or(1)));
        Self { animation_path: motion.animation_path(), duration_seconds: motion.duration, distance_per_cycle, hit_times_seconds, shot_times_seconds, launches, effects, hit_limit, next_combo_time_seconds, script_loop }
    }

    /// The repeated part when whoever plays the motion asks for `pass_count` passes; 0 leaves it to the script
    /// (`CInstanceBase::NEW_UseSkill`).
    pub fn motion_loop(&self, pass_count: u8) -> MotionLoop {
        if pass_count > 0 { self.script_loop.with_pass_count(u32::from(pass_count)) } else { self.script_loop }
    }

    /// Seconds into the motion at which it first hits; `None` for motions that hit nothing.
    pub fn first_hit_time_seconds(&self) -> Option<f32> {
        self.hit_times_seconds.first().copied()
    }

    /// Centimetres per second the character covers when the motion plays at its own pace.
    pub fn speed(&self) -> f32 {
        if self.duration_seconds > 0.0 { self.distance_per_cycle / self.duration_seconds } else { 0.0 }
    }
}

/// One attack an actor can swing.
#[derive(Debug, Clone, PartialEq)]
pub struct AttackClip {
    /// The motion number the attack is announced with (`COMBO_ATTACK_*` for players, `NORMAL_ATTACK` otherwise).
    pub motion_name: MotionName,
    pub clip: MotionClip,
}

/// One motion of an emotion an actor can show, alone or with another player.
#[derive(Debug, Clone, PartialEq)]
pub struct EmotionClip {
    /// The motion number the emotion is known by (`CLAP`, `DANCE_1`...).
    pub motion_name: MotionName,
    pub clip: MotionClip,
}

/// Whether `name` is the motion of an emotion: one a character shows alone (the motions
/// `CInstanceBase::ActEmotion` is called with) or its part of one shown with another player (the kisses and the
/// slap, one motion per job of the other one; they lie between the cheers and the digging).
fn is_emotion_motion(name: MotionName) -> bool {
    matches!(name, motion_name::CLAP..=motion_name::DIG | motion_name::DANCE_1..=motion_name::DANCE_6 | motion_name::CONGRATULATION..=motion_name::JOY)
}

/// The files a race has for one motion (standing, being hit), each with its share of a hundred
/// (`CRaceData::RegisterMotionData`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MotionVariants(Vec<(MotionClip, u8)>);

impl MotionVariants {
    pub fn first(&self) -> Option<&MotionClip> {
        self.0.first().map(|(clip, _)| clip)
    }

    /// The variant that `roll` (`0..100`) falls on; the first one where the shares do not add up to that much
    /// (`CActorInstance::GetRandomMotionKey`).
    pub fn pick(&self, roll: u8) -> Option<&MotionClip> {
        let mut share_end = 0;
        let picked = self.0.iter().find(|(_, percentage)| {
            share_end += u32::from(*percentage);
            u32::from(roll) < share_end
        });
        picked.map(|(clip, _)| clip).or(self.first())
    }
}

/// The motions the client needs to show an actor standing, moving and fighting.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ActorMotions {
    pub wait: MotionVariants,
    pub walk: MotionVariants,
    pub run: MotionVariants,
    /// Flinching when hit.
    pub damage: MotionVariants,
    /// Falling down; the body stays in the motion's last pose.
    pub dead: MotionVariants,
    /// Players: the steps of their combo, in order. Everybody else: every variant of the normal attack.
    pub attacks: Vec<AttackClip>,
    /// Players: the motions of their skills, every grade of every skill the held weapon's motion set has.
    pub skills: Vec<AttackClip>,
    /// Players: the motions of their emotions, those shown alone and their parts of those for two.
    pub emotions: Vec<EmotionClip>,
    /// Players: how they stand in the character selection, and what they do when they are chosen for the game.
    pub selection_wait: Option<MotionClip>,
    pub selection_start: Option<MotionClip>,
}

impl ActorMotions {
    /// The motions of a moving actor: the run, or the walk for races that only walk.
    pub fn moving(&self) -> &MotionVariants {
        if self.run.first().is_some() { &self.run } else { &self.walk }
    }

    /// The motions of an actor that moves at a walk: the walk, or the run for races that have none.
    pub fn walking(&self) -> &MotionVariants {
        if self.walk.first().is_some() { &self.walk } else { &self.run }
    }

    /// The attack to play for `motion`: the combo step with that number (the first step when the actor has no
    /// such step), or for a normal attack one of the variants, chosen by `variant` (any number; successive
    /// attacks pass successive numbers).
    pub fn attack(&self, motion: AttackMotion, variant: u32) -> Option<&AttackClip> {
        match motion {
            AttackMotion::Combo(motion_name) => self.attacks.iter().find(|attack| attack.motion_name == motion_name).or(self.attacks.first()),
            AttackMotion::Normal => self.attacks.get(variant as usize % self.attacks.len().max(1)),
            // A skill the actor has no motion for plays nothing.
            AttackMotion::Skill(motion_name) => self.skills.iter().find(|skill| skill.motion_name == motion_name),
        }
    }

    /// The motion of the emotion with the motion number `motion_name`, if the actor has one.
    pub fn emotion(&self, motion_name: MotionName) -> Option<&MotionClip> {
        self.emotions.iter().find(|emotion| emotion.motion_name == motion_name).map(|emotion| &emotion.clip)
    }

    /// Takes the registered and loadable files of standing, moving, being hit and dying, and the first such file of every other needed motion, in `mode` (the motion set of the held
    /// weapon), falling back to [`base_modes`] for motions the mode does not have; `read_motion` loads a `.msa`
    /// path. `combo_steps` are the motion numbers of the combo to fight with; without them (monsters) every
    /// loadable variant of the normal attack is taken. With `with_skills` (players) every skill motion, every
    /// motion of an emotion and those of the character selection are taken too.
    fn from_registrations(registrations: &[MotionRegistration], mode: MotionMode, combo_steps: &[MotionName], with_skills: bool, mut read_motion: impl FnMut(&str) -> Option<MotionData>) -> Self {
        let mut first_loadable = |name: MotionName| std::iter::once(mode).chain(base_modes(mode).iter().copied()).find_map(|mode| registrations.iter().filter(|registration| registration.mode == mode && registration.name == name).find_map(|registration| read_motion(&registration.motion_file))).map(|motion| MotionClip::from_motion_data(&motion));
        let mut skill_names: Vec<MotionName> = registrations.iter().map(|registration| registration.name).filter(|name| with_skills && (motion_name::SKILL..=motion_name::SKILL_END).contains(name)).collect();
        skill_names.sort_unstable();
        skill_names.dedup();
        let skills = skill_names.into_iter().filter_map(|motion_name| first_loadable(motion_name).map(|clip| AttackClip { motion_name, clip })).collect();
        let mut emotion_names: Vec<MotionName> = registrations.iter().map(|registration| registration.name).filter(|name| with_skills && is_emotion_motion(*name)).collect();
        emotion_names.sort_unstable();
        emotion_names.dedup();
        let emotions = emotion_names.into_iter().filter_map(|motion_name| first_loadable(motion_name).map(|clip| EmotionClip { motion_name, clip })).collect();
        let (selection_wait, selection_start) = if with_skills { (first_loadable(motion_name::INTRO_WAIT), first_loadable(motion_name::INTRO_SELECTED)) } else { (None, None) };
        let attacks = if combo_steps.is_empty() {
            let variants = registrations.iter().filter(|registration| registration.mode == mode && registration.name == motion_name::NORMAL_ATTACK);
            variants.filter_map(|registration| read_motion(&registration.motion_file)).map(|motion| AttackClip { motion_name: motion_name::NORMAL_ATTACK, clip: MotionClip::from_motion_data(&motion) }).collect()
        } else {
            combo_steps.iter().filter_map(|&motion_name| first_loadable(motion_name).map(|clip| AttackClip { motion_name, clip })).collect()
        };
        let mut variants_of = |name: MotionName| {
            let variants_in = |mode: MotionMode| registrations.iter().filter(move |registration| registration.mode == mode && registration.name == name);
            let loaded = std::iter::once(mode).chain(base_modes(mode).iter().copied()).map(|mode| variants_in(mode).filter_map(|registration| Some((MotionClip::from_motion_data(&read_motion(&registration.motion_file)?), registration.percentage))).collect::<Vec<_>>());
            MotionVariants(loaded.into_iter().find(|variants| !variants.is_empty()).unwrap_or_default())
        };
        let (wait, walk, run) = (variants_of(motion_name::WAIT), variants_of(motion_name::WALK), variants_of(motion_name::RUN));
        let (damage, dead) = (variants_of(motion_name::DAMAGE), variants_of(motion_name::DEAD));
        Self { wait, walk, run, damage, dead, attacks, skills, emotions, selection_wait, selection_start }
    }
}

/// Whether `mode` is one of the motion sets of riders.
fn is_riding_mode(mode: MotionMode) -> bool {
    matches!(mode, MotionMode::Horse | MotionMode::HorseOneHandSword | MotionMode::HorseTwoHandSword | MotionMode::HorseDualHandSword | MotionMode::HorseBow | MotionMode::HorseFan | MotionMode::HorseBell | MotionMode::HorseClaw)
}

/// Where a motion comes from that `mode` does not have itself (`CRaceData::GetMotionKey`): the bare handed set, on
/// foot or riding. A rider never falls back to a motion made for standing. The wolfman has no bare handed riding set,
/// its riding motions are all registered for its claws; the old client leaves a wolfman riding without them in the
/// pose of the model, here it sits as with its claws.
fn base_modes(mode: MotionMode) -> &'static [MotionMode] {
    if is_riding_mode(mode) { &[MotionMode::Horse, MotionMode::HorseClaw] } else { &[MotionMode::General] }
}

/// The steps of the combo a player of `race` swings while its motions come from `mode`; a mode without a combo
/// of its own fights with the general (bare handed) one. Riders have no bare handed combo: without a weapon they do
/// not fight (`CPythonPlayer::NEW_Attack`).
fn combo_steps(race: PlayerRace, mode: MotionMode) -> Vec<MotionName> {
    let sequences = player_combo_sequences(race);
    let bare_handed_mode = (!is_riding_mode(mode)).then_some(MotionMode::General);
    std::iter::once(mode).chain(bare_handed_mode).find_map(|mode| sequences.iter().find(|sequence| sequence.mode == mode && sequence.combo_type == BASIC_COMBO_TYPE)).map(|sequence| sequence.steps.clone()).unwrap_or_default()
}

/// Everything needed to show one race.
#[derive(Debug, Clone, PartialEq)]
pub struct ActorAssets {
    /// Pack path of the model.
    pub model_path: String,
    /// The textures drawn instead of the model's own.
    pub skins: Vec<SkinReplacement>,
    pub motions: ActorMotions,
}

/// The bone of a mount its rider sits on (`CInstanceBase::__AttachHorseSaddle`).
pub const SADDLE_BONE_NAME: &str = "saddle";
/// The combo steps a mount has a motion of its own for: it moves along with the swings of its rider
/// (`CActorInstance::__SetMotion` starts the rider's motion on the mount, too).
const MOUNT_COMBO_STEPS: [MotionName; 3] = [motion_name::COMBO_ATTACK_1, motion_name::COMBO_ATTACK_2, motion_name::COMBO_ATTACK_3];

/// The bone the glow of an outfit hangs on, and that of a sash the table names no bone for: the root of the body, where
/// the effects of the costume sets are made for.
const BODY_SHINE_BONE_NAME: &str = "Bip01";

/// The glow of worn equipment: an effect that plays on a bone as long as the item is worn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EquipmentShine {
    /// Pack path of the `.mse` file.
    pub effect_file: Arc<str>,
    pub bone_name: Arc<str>,
}

/// The glow of the worn outfit, the weapon (once for every hand that holds it) and the sash. `armor_part` is the item
/// of the outfit as the server sends it.
fn shines_of(appearance: &CharacterAppearance, armor_part: u32, table: &EquipmentShineTable) -> Vec<EquipmentShine> {
    let weapon_vnum = appearance.weapon.as_ref().map(|weapon| weapon.item_vnum);
    let hand_bones = appearance.weapon.as_ref().map(|weapon| weapon.hand_bones.as_slice()).unwrap_or_default();
    let body_bones: &[&'static str] = &[BODY_SHINE_BONE_NAME];
    let worn = [(Some(armor_part), body_bones), (weapon_vnum, hand_bones), (appearance.sash_item_vnum, body_bones)];
    let glowing = worn.into_iter().filter_map(|(vnum, usual_bones)| Some((table.shine_of(vnum?)?, usual_bones)));
    glowing
        .flat_map(|(entry, usual_bones)| {
            let effect_file = Arc::<str>::from(entry.effect_file.as_str());
            let bone_names = match entry.bone_name.as_deref() {
                Some(bone_name) => vec![bone_name],
                None => usual_bones.to_vec(),
            };
            bone_names.into_iter().map(move |bone_name| EquipmentShine { effect_file: Arc::clone(&effect_file), bone_name: bone_name.into() }).collect::<Vec<_>>()
        })
        .collect()
}

/// How one player looks with what it wears: the parts to draw and the motions of the weapon it holds.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerLook {
    pub race: PlayerRace,
    pub appearance: CharacterAppearance,
    /// The glow of what it wears, a glowing weapon once for every hand that holds it.
    pub equipment_shines: Vec<EquipmentShine>,
    pub motions: ActorMotions,
}

pub struct ActorCatalog {
    race_table: RaceTable,
    /// What the equipment looks like; `None` when the item table could not be read (players then show their
    /// race's base model).
    items: Option<ItemCatalog>,
    /// Which equipment glows.
    equipment_shines: EquipmentShineTable,
    /// Race number -> its assets; `None` once nothing usable was found.
    assets_by_race: HashMap<u32, Option<ActorAssets>>,
    /// Mob number of a mount -> its assets as a mount: other motions than those of the same animal running free.
    mounts: HashMap<u32, Option<ActorAssets>>,
    /// (player race, worn parts, whether it rides) -> the look; `None` once it could not be resolved.
    looks: HashMap<(u32, [u32; 5], bool), Option<PlayerLook>>,
    /// What could not be read while the catalog was set up, one sentence each.
    pub problems: Vec<String>,
}

impl ActorCatalog {
    /// Reads the race list; without it only players can be shown.
    pub fn load(packs: &PackCollection) -> Self {
        let mut problems = Vec::new();
        let race_table = packs.read(RACE_LIST_FILE).map(|bytes| RaceTable::parse(&bytes)).map_err(|error| problems.push(format!("{error:#}"))).unwrap_or_default();
        let items = ItemCatalog::from_packs(packs, CLIENT_LANGUAGE).map_err(|error| problems.push(format!("{error:#}"))).ok();
        // Packs without the costume sets have no such table, and nothing that glows.
        let equipment_shines = packs.read(EQUIPMENT_SHINE_PATH).map(|bytes| EquipmentShineTable::parse(&bytes)).unwrap_or_default();
        Self { race_table, items, equipment_shines, assets_by_race: HashMap::new(), mounts: HashMap::new(), looks: HashMap::new(), problems }
    }

    /// What the client knows about the item `vnum` (name, models); `None` for unknown items and when the item
    /// table could not be read.
    pub fn item(&self, vnum: u32) -> Option<&ItemEntry> {
        self.items.as_ref()?.get(vnum)
    }

    /// The description (`.msm`) and motion registrations of `race`, from the first place whose description loads.
    fn describe(&self, packs: &PackCollection, race: u32) -> Option<(RaceData, Vec<MotionRegistration>)> {
        let read_race_data = |path: &str| RaceData::parse(&packs.read(path).ok()?).ok();
        if let Some(player_race) = PlayerRace::from_vnum(race) {
            return Some((read_race_data(player_race.description_file())?, player_motion_registrations(player_race)));
        }
        self.race_table.race_file_locations(race).into_iter().find_map(|location| {
            let race_data = read_race_data(&location.description_file)?;
            let motion_list_path = format!("{}{}", location.directory, race_data.motion_list_file_name);
            let registrations = packs.read(&motion_list_path).map(|bytes| MotionList::parse(&bytes).registrations(&location.directory)).unwrap_or_default();
            Some((race_data, registrations))
        })
    }

    /// The model of `race` and its general motions; `combo_steps` as in [`ActorMotions::from_registrations`].
    fn resolve(&self, packs: &PackCollection, race: u32, combo_steps: &[MotionName]) -> Option<ActorAssets> {
        let (race_data, registrations) = self.describe(packs, race)?;
        let model_path = model_file_of(&race_data)?.to_string();
        let skins = skins_of(&race_data, |path| packs.contains(path));
        let motions = ActorMotions::from_registrations(&registrations, MotionMode::General, combo_steps, false, |path| MotionData::parse(&packs.read(path).ok()?).ok());
        Some(ActorAssets { model_path, skins, motions })
    }

    fn resolve_player_look(&self, packs: &PackCollection, race: u32, parts: [u32; 5], is_riding: bool) -> Option<PlayerLook> {
        let player_race = PlayerRace::from_vnum(race)?;
        let items = self.items.as_ref()?;
        let race_data = RaceData::parse(&packs.read(player_race.description_file()).ok()?).ok()?;
        let mut appearance = resolve_appearance(&AppearanceSource { race: player_race, race_data: &race_data, items, assets: packs }, CharacterParts::from(parts), is_riding);
        let motions = ActorMotions::from_registrations(&player_motion_registrations(player_race), appearance.motion_mode, &combo_steps(player_race, appearance.motion_mode), true, |path| MotionData::parse(&packs.read(path).ok()?).ok());
        let equipment_shines = shines_of(&appearance, parts[0], &self.equipment_shines);
        // Equipment that is nothing but its glow has no model on purpose.
        appearance.unresolved.retain(|unresolved| !matches!(unresolved.reason, UnresolvedReason::ItemHasNoModel { vnum } if self.equipment_shines.shine_of(vnum).is_some()));
        Some(PlayerLook { race: player_race, appearance, equipment_shines, motions })
    }

    /// How a player of `race` looks wearing `parts` (body, weapon, head, hair, sash as the server sends them), on
    /// foot or on a mount (the mount itself: [`Self::mount`]).
    /// `None` for races that are not players and when the item table is missing.
    pub fn player_look(&mut self, packs: &PackCollection, race: u32, parts: [u32; 5], is_riding: bool) -> Option<&PlayerLook> {
        let key = (race, parts, is_riding);
        if !self.looks.contains_key(&key) {
            let look = self.resolve_player_look(packs, race, parts, is_riding);
            self.looks.insert(key, look);
        }
        self.looks.get(&key).and_then(Option::as_ref)
    }

    /// The model and motions of the animal `vnum` (a mob number) as something a player rides.
    pub fn mount(&mut self, packs: &PackCollection, vnum: u32) -> Option<&ActorAssets> {
        if !self.mounts.contains_key(&vnum) {
            let assets = self.resolve(packs, vnum, &MOUNT_COMBO_STEPS);
            self.mounts.insert(vnum, assets);
        }
        self.mounts.get(&vnum).and_then(Option::as_ref)
    }

    /// The model and motions that show `race`.
    pub fn assets(&mut self, packs: &PackCollection, race: u32) -> Option<&ActorAssets> {
        if !self.assets_by_race.contains_key(&race) {
            // A player shown without its equipment fights bare handed; everybody else has normal attacks only.
            let combo_steps = PlayerRace::from_vnum(race).map(|player_race| combo_steps(player_race, MotionMode::General)).unwrap_or_default();
            let assets = self.resolve(packs, race, &combo_steps);
            self.assets_by_race.insert(race, assets);
        }
        self.assets_by_race.get(&race).and_then(Option::as_ref)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/actor_catalog.rs"]
mod tests;
