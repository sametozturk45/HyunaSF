//! `.msa` motion scripts: which Granny animation a motion plays and what happens while it plays (`ScriptType
//! MotionData`). Port of `CRaceMotionData::LoadMotionData` (`GameLib/RaceMotionData.cpp`) and the event readers of
//! `GameLib/RaceMotionDataEvent.h`.
//!
//! ```text
//! ScriptType      MotionData
//! MotionFileName  "D:\Ymir Work\pc\assassin\dualhand_sword\combo_01.GR2"    the animation (same folder, same name)
//! MotionDuration  1.000000                                                  seconds
//! Accumulation    0.00 -88.08 0.00                                          root movement over one play (cm)
//! Group ComboInputData { PreInputTime  DirectInputTime  InputLimitTime }    combo timing
//! Group AttackingData  { ... }                                              hit windows, see `attack_data`
//! Group LoopData       { MotionLoopCount  LoopCancelEnable  LoopStartTime  LoopEndTime }
//! Group MotionEventData
//! {
//!     MotionEventDataCount 2
//!     Group Event00 { MotionEventType 1  StartingTime 0.2  ...type specific keys... }
//! }
//! ```
//!
//! The sounds of a motion are not in the `.msa`: they are in a `.mss` beside it under `sound/` (see
//! [`sound_script_path_for_motion`] and [`super::sound_script`]).

use super::super::format_error::{FormatError, required};
use super::super::token_text::TokenGroup;
use super::attack_data::{AttackData, CollisionData, MotionAttackData};

const FILE_KIND: &str = "msa";

/// Combo timing in seconds from the motion start (`CRaceMotionData::SComboInputData`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ComboInputData {
    /// From here an attack press is remembered for the next combo step (`PreInputTime`).
    pub input_start_time: f32,
    /// The earliest moment the next step starts (`DirectInputTime`).
    pub next_combo_time: f32,
    /// After this a press no longer continues the combo (`InputLimitTime`).
    pub input_end_time: f32,
}

/// A looping section, used by channelled skills (`Group LoopData`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoopData {
    /// `MotionLoopCount`; -1 when absent (loops until stopped).
    pub loop_count: i32,
    /// `LoopCancelEnable`: another skill may cancel the loop.
    pub cancel_enabled: bool,
    pub start_time: f32,
    pub end_time: f32,
}

/// What a motion event does (`CRaceMotionData::EMotionEventType` and the `SMotionEventData*` types).
///
/// The client ignores the result of an event's own `Load`: a key the event needs but the file lacks leaves the
/// field unset (garbage in C++). Here such a field takes its zero value, and `incomplete` on the event says so.
#[derive(Debug, Clone, PartialEq)]
pub enum MotionEventKind {
    /// Type 1: play an effect, optionally attached to a bone.
    Effect { effect_file: String, position: [f32; 3], bone_name: String, is_attaching: bool, is_following: bool, is_independent: bool },
    /// Type 2: shake the camera for `duration` seconds.
    ScreenWaving { duration: f32, power: i32, affecting_range: i32 },
    /// Type 3: never in real data; the client reads nothing for it.
    ScreenFlashing,
    /// Type 4: an extra hit (splash) with its own collision spheres, active for `duration` seconds.
    SpecialAttacking { duration: f32, enable_hit_process: bool, attack: AttackData, collision: CollisionData },
    /// Type 5: play a sound file (never in real data; sounds come from the `.mss`).
    Sound { sound_file: String },
    /// Type 6: launch a flying object (`.msf`, arrows, spells).
    Fly { fly_file: String, position: [f32; 3], bone_name: String, is_attaching: bool },
    /// Type 7: make the character visible again.
    CharacterShow,
    /// Type 8: hide the character.
    CharacterHide,
    /// Type 9: jump to the target (the client handles it in `ActorInstanceMotionEvent.cpp`).
    Warp,
    /// Type 10: play an effect on the attack target.
    EffectToTarget { effect_file: String, position: [f32; 3], is_following: bool, is_fishing_effect: bool },
    /// Type 11 (wolfman build): change the animation speed (`BaseVelocity`).
    AnimationSpeed { base_velocity: i32 },
    /// Type 12 (wolfman build): reads nothing.
    Unknown12,
}

/// One timed event of a motion.
#[derive(Debug, Clone, PartialEq)]
pub struct MotionEvent {
    /// Seconds from the motion start.
    pub start_time: f32,
    pub kind: MotionEventKind,
    /// A key the event type needs was missing (see [`MotionEventKind`]).
    pub incomplete: bool,
}

impl MotionEvent {
    /// The event type number of the file.
    pub fn type_number(&self) -> i32 {
        match self.kind {
            MotionEventKind::Effect { .. } => 1,
            MotionEventKind::ScreenWaving { .. } => 2,
            MotionEventKind::ScreenFlashing => 3,
            MotionEventKind::SpecialAttacking { .. } => 4,
            MotionEventKind::Sound { .. } => 5,
            MotionEventKind::Fly { .. } => 6,
            MotionEventKind::CharacterShow => 7,
            MotionEventKind::CharacterHide => 8,
            MotionEventKind::Warp => 9,
            MotionEventKind::EffectToTarget { .. } => 10,
            MotionEventKind::AnimationSpeed { .. } => 11,
            MotionEventKind::Unknown12 => 12,
        }
    }

    /// The frame the client fires the event on: `start time * frames per second`, truncated (`dwFrame`). The client
    /// is built with 240 frames per second (`ENABLE_FPS_SYSTEM_LIMIT_REWORK`), the old value was 60.
    pub fn frame(&self, frames_per_second: f32) -> u32 {
        (self.start_time * frames_per_second) as u32
    }

    fn read(group: &TokenGroup) -> Result<Self, FormatError> {
        let type_number = required(group.integer("motioneventtype"), FILE_KIND, "MotionEventType")?;
        let reader = EventFieldReader { group, missing: std::cell::Cell::new(false) };
        let kind = match type_number {
            1 => MotionEventKind::Effect {
                is_independent: group.boolean("independentflag").unwrap_or(false),
                is_attaching: reader.boolean("attachingenable"),
                bone_name: reader.text("attachingbonename"),
                effect_file: reader.text("effectfilename"),
                position: reader.position("effectposition"),
                is_following: group.boolean("followingenable").unwrap_or(false),
            },
            2 => MotionEventKind::ScreenWaving { duration: reader.real("duringtime"), power: reader.integer("power"), affecting_range: group.integer("affectingrange").unwrap_or(0) },
            3 => MotionEventKind::ScreenFlashing,
            4 => MotionEventKind::SpecialAttacking {
                duration: reader.real("duringtime"),
                enable_hit_process: group.boolean("enablehitprocess").unwrap_or(true),
                attack: AttackData::read(group, FILE_KIND).unwrap_or_else(|_| {
                    reader.missing.set(true);
                    AttackData { attack_type: 0, hitting_type: 0, stiffen_time: 0.0, invisible_time: 0.0, external_force: 0.0, hit_limit_count: 0 }
                }),
                collision: CollisionData::read(group, FILE_KIND).unwrap_or_else(|_| {
                    reader.missing.set(true);
                    CollisionData { collision_type: 0, spheres: Vec::new() }
                }),
            },
            5 => MotionEventKind::Sound { sound_file: reader.text("soundfilename") },
            6 => MotionEventKind::Fly { is_attaching: reader.boolean("attachingenable"), bone_name: reader.text("attachingbonename"), fly_file: reader.text("flyfilename"), position: reader.position("flyposition") },
            7 => MotionEventKind::CharacterShow,
            8 => MotionEventKind::CharacterHide,
            9 => MotionEventKind::Warp,
            10 => MotionEventKind::EffectToTarget {
                effect_file: reader.text("effectfilename"),
                position: reader.position("effectposition"),
                is_following: group.boolean("followingenable").unwrap_or(false),
                is_fishing_effect: group.boolean("fishingeffectflag").unwrap_or(false),
            },
            11 => MotionEventKind::AnimationSpeed { base_velocity: reader.integer("basevelocity") },
            12 => MotionEventKind::Unknown12,
            other => {
                return Err(FormatError::new(format!("{FILE_KIND}: bilinmeyen olay türü {other}")));
            }
        };
        let start_time = required(group.real("startingtime"), FILE_KIND, "StartingTime")?;
        Ok(Self { start_time, kind, incomplete: reader.missing.get() })
    }
}

/// Reads event fields, remembering whether one the event type needs was missing.
struct EventFieldReader<'group> {
    group: &'group TokenGroup,
    missing: std::cell::Cell<bool>,
}

impl EventFieldReader<'_> {
    fn note<T: Default>(&self, value: Option<T>) -> T {
        value.unwrap_or_else(|| {
            self.missing.set(true);
            T::default()
        })
    }

    fn boolean(&self, key: &str) -> bool {
        self.note(self.group.boolean(key))
    }

    fn integer(&self, key: &str) -> i32 {
        self.note(self.group.integer(key))
    }

    fn real(&self, key: &str) -> f32 {
        self.note(self.group.real(key))
    }

    fn text(&self, key: &str) -> String {
        self.note(self.group.text(key).map(str::to_owned))
    }

    fn position(&self, key: &str) -> [f32; 3] {
        self.note(self.group.reals::<3>(key))
    }
}

/// A whole `.msa` file (`CRaceMotionData`).
#[derive(Debug, Clone, PartialEq)]
pub struct MotionData {
    /// The Granny animation (`.gr2`) as written in the file (`D:\Ymir Work\...`, any case and slash).
    pub motion_file_name: String,
    /// Seconds.
    pub duration: f32,
    /// How far the root moves during one play; walking / running motions move the character by this much.
    pub accumulation: Option<[f32; 3]>,
    pub combo_input: Option<ComboInputData>,
    pub attacking: Option<MotionAttackData>,
    pub loop_data: Option<LoopData>,
    /// In file order.
    pub events: Vec<MotionEvent>,
}

impl MotionData {
    /// Reads a `.msa` file. Fails where the client's `LoadMotionData` fails (the motion is then not registered).
    pub fn parse(data: &[u8]) -> Result<Self, FormatError> {
        Self::from_group(&TokenGroup::parse(data)?)
    }

    pub fn from_group(top: &TokenGroup) -> Result<Self, FormatError> {
        let motion_file_name = required(top.text("motionfilename"), FILE_KIND, "MotionFileName")?.to_owned();
        let duration = required(top.real("motionduration"), FILE_KIND, "MotionDuration")?;
        let accumulation = match top.tokens("accumulation") {
            None => None,
            Some(tokens) if tokens.len() == 3 => top.reals::<3>("accumulation"),
            Some(tokens) => {
                return Err(FormatError::new(format!("{FILE_KIND}: Accumulation {} değer (beklenen 3)", tokens.len())));
            }
        };
        let mut motion = Self { motion_file_name, duration, accumulation, combo_input: None, attacking: None, loop_data: None, events: Vec::new() };
        // The client walks every child group in order; a later group of the same name replaces the earlier one.
        for child in &top.children {
            match child.name.as_str() {
                "comboinputdata" => {
                    motion.combo_input = Some(ComboInputData {
                        input_start_time: required(child.real("preinputtime"), FILE_KIND, "PreInputTime")?,
                        next_combo_time: required(child.real("directinputtime"), FILE_KIND, "DirectInputTime")?,
                        input_end_time: required(child.real("inputlimittime"), FILE_KIND, "InputLimitTime")?,
                    })
                }
                "attackingdata" => motion.attacking = Some(MotionAttackData::read(child, FILE_KIND)?),
                "loopdata" => {
                    motion.loop_data = Some(LoopData {
                        loop_count: child.integer("motionloopcount").unwrap_or(-1),
                        cancel_enabled: child.boolean("loopcancelenable").unwrap_or(false),
                        start_time: required(child.real("loopstarttime"), FILE_KIND, "LoopStartTime")?,
                        end_time: required(child.real("loopendtime"), FILE_KIND, "LoopEndTime")?,
                    })
                }
                "motioneventdata" => {
                    // Without a count the group is skipped; with one, every `EventNN` must be there.
                    if let Some(count) = child.unsigned("motioneventdatacount") {
                        motion.events = (0..count as usize).map(|index| MotionEvent::read(required(child.numbered_child("event", index), FILE_KIND, &format!("Event{index:02}"))?)).collect::<Result<_, _>>()?;
                    }
                }
                _ => {}
            }
        }
        Ok(motion)
    }

    /// The motion counts as an attack (`isAttackingMotion`).
    pub fn is_attacking(&self) -> bool {
        self.attacking.is_some()
    }

    /// Has a special attacking event (`HasSplashMotionEvent`).
    pub fn has_splash_event(&self) -> bool {
        self.events.iter().any(|event| matches!(event.kind, MotionEventKind::SpecialAttacking { .. }))
    }

    /// The animation's pack path: [`normalize_script_path`] of `MotionFileName`.
    pub fn animation_path(&self) -> String {
        normalize_script_path(&self.motion_file_name)
    }
}

/// A path as scripts write it (`D:\Ymir Work\pc\a.GR2`) in the form the pack index uses: lowercase, `/` slashes.
pub fn normalize_script_path(path: &str) -> String {
    path.replace('\\', "/").to_ascii_lowercase()
}

/// The sound script of a motion: the `.msa` path without its extension plus `.mss`, with the first 13 characters
/// (`d:/ymir work/`) replaced by `sound/` (`CRaceMotionData::LoadMotionData`). `None` when the path is too short;
/// like the client this does not check that the cut part really is `d:/ymir work/`.
pub fn sound_script_path_for_motion(motion_script_path: &str) -> Option<String> {
    const CUT_LENGTH: usize = "d:/ymir work/".len();
    let path = normalize_script_path(motion_script_path);
    let without_extension = match path.rfind('.') {
        Some(dot) if !path[dot..].contains('/') => &path[..dot],
        _ => path.as_str(),
    };
    let with_extension = format!("{without_extension}.mss");
    (with_extension.len() > CUT_LENGTH).then(|| format!("sound/{}", with_extension.get(CUT_LENGTH..).unwrap_or_default()))
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/motion/motion_data.rs"]
mod tests;
