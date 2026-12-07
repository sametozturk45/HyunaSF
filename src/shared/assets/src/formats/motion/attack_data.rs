//! Attack, hit and collision blocks shared by motion files (`.msa`) and race / item descriptions (`.msm`).
//! Port of `NRaceData::LoadAttackData`, `LoadMotionAttackData`, `THitData::Load`, `LoadCollisionData`,
//! `LoadEffectData`, `LoadObjectData` and `LoadAttachingData` (`GameLib/GameType.cpp`).
//!
//! ```text
//! Group AttackingData                  (in a .msa)
//! {
//!     AttackType 0  HittingType 2  StiffenTime 0.0  InvisibleTime 0.0  ExternalForce 3.0  [HitLimitCount 0]
//!     MotionType 2                     (older files: AttackingType)
//!     HitDataCount 2                   (missing: the group itself is the one hit window)
//!     Group HitData00 { AttackingStartTime 0.28  AttackingEndTime 0.39  AttackingBone "Bip01 R Hand"
//!                       WeaponLength 32  List HitPosition { time  last x y z  x y z ... } }
//! }
//! ```

use super::super::format_error::{FormatError, required};
use super::super::token_text::TokenGroup;

/// How hard and how far an attack hits (`NRaceData::SAttackData`).
#[derive(Debug, Clone, PartialEq)]
pub struct AttackData {
    /// 0 splash (hits everything in reach), 1 snipe (one target); default splash.
    pub attack_type: i32,
    /// 0 none, 1 great, 2 good (`EHitType`).
    pub hitting_type: i32,
    pub stiffen_time: f32,
    pub invisible_time: f32,
    /// Push back distance.
    pub external_force: f32,
    /// Most targets one swing hits; 0 = no limit.
    pub hit_limit_count: i32,
}

impl AttackData {
    /// `NRaceData::LoadAttackData`.
    pub fn read(group: &TokenGroup, file_kind: &str) -> Result<Self, FormatError> {
        Ok(Self {
            attack_type: group.integer("attacktype").unwrap_or(0),
            hitting_type: required(group.integer("hittingtype"), file_kind, "HittingType")?,
            stiffen_time: required(group.real("stiffentime"), file_kind, "StiffenTime")?,
            invisible_time: required(group.real("invisibletime"), file_kind, "InvisibleTime")?,
            external_force: required(group.real("externalforce"), file_kind, "ExternalForce")?,
            hit_limit_count: group.integer("hitlimitcount").unwrap_or(0),
        })
    }
}

/// Where the weapon tip was at one moment of a swing: the sphere swept from `last_position` to `position`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HitPosition {
    pub time: f32,
    pub last_position: [f32; 3],
    pub position: [f32; 3],
}

/// One window of a swing in which the weapon hits (`NRaceData::SHitData`).
#[derive(Debug, Clone, PartialEq)]
pub struct HitData {
    pub start_time: f32,
    pub end_time: f32,
    /// The bone the weapon follows; empty when the file names none.
    pub bone_name: String,
    pub weapon_length: f32,
    /// Sorted by time; one entry per time (the client keeps them in a `std::map`, a later duplicate replaces).
    pub positions: Vec<HitPosition>,
}

impl HitData {
    /// Values per `HitPosition` row: time, last x y z, x y z.
    const VALUES_PER_POSITION: usize = 7;

    /// `THitData::Load`. A trailing incomplete row (the client would read past the list) is dropped.
    pub fn read(group: &TokenGroup, file_kind: &str) -> Result<Self, FormatError> {
        let mut positions: Vec<HitPosition> = Vec::new();
        if let Some(tokens) = group.tokens("hitposition") {
            for row in tokens.as_chunks::<{ Self::VALUES_PER_POSITION }>().0 {
                let value = |index: usize| super::super::token_text::parse_real(&row[index]);
                let position = HitPosition { time: value(0), last_position: [value(1), value(2), value(3)], position: [value(4), value(5), value(6)] };
                match positions.binary_search_by(|existing| existing.time.total_cmp(&position.time)) {
                    Ok(index) => positions[index] = position,
                    Err(index) => positions.insert(index, position),
                }
            }
        }
        Ok(Self {
            start_time: required(group.real("attackingstarttime"), file_kind, "AttackingStartTime")?,
            end_time: required(group.real("attackingendtime"), file_kind, "AttackingEndTime")?,
            bone_name: group.text("attackingbone").unwrap_or_default().to_owned(),
            weapon_length: group.real("weaponlength").unwrap_or(0.0),
            positions,
        })
    }
}

/// The attack of a whole motion (`NRaceData::SMotionAttackData`).
#[derive(Debug, Clone, PartialEq)]
pub struct MotionAttackData {
    pub attack: AttackData,
    /// 0 none, 1 normal, 2 combo, 3 skill (`EMotionType`).
    pub motion_type: i32,
    pub hits: Vec<HitData>,
}

impl MotionAttackData {
    /// `NRaceData::LoadMotionAttackData`. With `HitDataCount` the hit windows are the first that many child groups
    /// whatever their names (the client walks children by index); without it the group itself is the only window.
    pub fn read(group: &TokenGroup, file_kind: &str) -> Result<Self, FormatError> {
        let attack = AttackData::read(group, file_kind)?;
        let motion_type = required(group.integer("motiontype").or_else(|| group.integer("attackingtype")), file_kind, "MotionType")?;
        let hits = match group.unsigned("hitdatacount") {
            None => vec![HitData::read(group, file_kind)?],
            Some(count) => (0..count as usize)
                .map(|index| {
                    let child = group.children.get(index).ok_or_else(|| FormatError::new(format!("{file_kind}: HitDataCount {count}, ama {} alt grup var", group.children.len())))?;
                    HitData::read(child, file_kind)
                })
                .collect::<Result<_, _>>()?,
        };
        Ok(Self { attack, motion_type, hits })
    }
}

/// One collision sphere relative to a bone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CollisionSphere {
    pub radius: f32,
    pub position: [f32; 3],
}

/// A set of collision spheres (`NRaceData::SCollisionData`).
#[derive(Debug, Clone, PartialEq)]
pub struct CollisionData {
    /// The kind of collision the spheres stand for (the client's `CollisionType`; real data uses 0 and 4).
    pub collision_type: i32,
    pub spheres: Vec<CollisionSphere>,
}

impl CollisionData {
    /// `NRaceData::LoadCollisionData`: `SphereDataCount` children named `SphereData00`, `SphereData01`, ...
    pub fn read(group: &TokenGroup, file_kind: &str) -> Result<Self, FormatError> {
        let collision_type = required(group.integer("collisiontype"), file_kind, "CollisionType")?;
        let count = required(group.unsigned("spheredatacount"), file_kind, "SphereDataCount")?;
        let spheres = (0..count as usize)
            .map(|index| {
                let child = required(group.numbered_child("spheredata", index), file_kind, &format!("SphereData{index:02}"))?;
                Ok(CollisionSphere { radius: required(child.real("radius"), file_kind, "Radius")?, position: required(child.reals::<3>("position"), file_kind, "Position")? })
            })
            .collect::<Result<_, FormatError>>()?;
        Ok(Self { collision_type, spheres })
    }
}

/// What an attaching entry hangs on the model.
#[derive(Debug, Clone, PartialEq)]
pub enum AttachedThing {
    Collision(CollisionData),
    /// An effect script (`.mse`) with its offset and rotation (degrees).
    Effect {
        effect_file: String,
        position: [f32; 3],
        rotation: [f32; 3],
    },
    /// Another model script.
    Object {
        object_file: String,
    },
    /// A type number the client does not know: nothing is attached.
    Nothing {
        attaching_type: u32,
    },
}

/// Something hung on a bone of the model: collision spheres, an effect or an object (`NRaceData::SAttachingData`).
#[derive(Debug, Clone, PartialEq)]
pub struct AttachingData {
    pub is_attaching: bool,
    pub attaching_model_index: u32,
    pub bone_name: String,
    pub thing: AttachedThing,
}

impl AttachingData {
    /// `NRaceData::LoadAttachingData`: `AttachingDataCount` children named `AttachingData00`, ...
    pub fn read_all(group: &TokenGroup, file_kind: &str) -> Result<Vec<Self>, FormatError> {
        let count = required(group.unsigned("attachingdatacount"), file_kind, "AttachingDataCount")?;
        (0..count as usize).map(|index| Self::read(required(group.numbered_child("attachingdata", index), file_kind, &format!("AttachingData{index:02}"))?, file_kind)).collect()
    }

    fn read(group: &TokenGroup, file_kind: &str) -> Result<Self, FormatError> {
        let attaching_type = required(group.unsigned("attachingdatatype"), file_kind, "AttachingDataType")?;
        let is_attaching = required(group.integer("isattaching"), file_kind, "isAttaching")? != 0;
        let attaching_model_index = required(group.unsigned("attachingmodelindex"), file_kind, "AttachingModelIndex")?;
        let bone_name = required(group.text("attachingbonename"), file_kind, "AttachingBoneName")?.to_owned();
        let thing = match attaching_type {
            1 => AttachedThing::Collision(CollisionData::read(group, file_kind)?),
            2 => AttachedThing::Effect {
                effect_file: required(group.text("effectscriptname"), file_kind, "EffectScriptName")?.to_owned(),
                position: group.reals::<3>("effectposition").unwrap_or_default(),
                rotation: group.reals::<3>("effectrotation").unwrap_or_default(),
            },
            3 => AttachedThing::Object { object_file: required(group.text("objectscriptname"), file_kind, "ObjectScriptName")?.to_owned() },
            other => AttachedThing::Nothing { attaching_type: other },
        };
        Ok(Self { is_attaching, attaching_model_index, bone_name, thing })
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/motion/attack_data.rs"]
mod tests;
