//! Which effect is used where: an index from effect file (pack form) to the places that trigger it. It answers
//! "what plays `blow_1_low.mse`?" and gives the client every effect it has to preload, like the client's
//! `CEffectManager::RegisterEffect` calls spread over the loaders:
//!
//! * motion events (`.msa`, types 1 effect and 10 effect on target; type 6 launches a `.msf`),
//! * race descriptions (`.msm`: attached effects and smoke slots),
//! * map objects (`property/*.pre`),
//! * flying objects (`.msf`: trail effects and the explosion),
//! * the client's own tables ([`super::client_effect_table`]).
//!
//! The index is pure: the caller parses the files and adds them.

use std::collections::BTreeMap;

use super::client_effect_table::{CLIENT_EFFECTS, CLIENT_FLY_EFFECTS, EMOTICON_EFFECTS};
use super::fly_data::FlyData;
use crate::formats::motion::attack_data::AttachedThing;
use crate::formats::motion::motion_data::{MotionData, MotionEventKind, normalize_script_path};
use crate::formats::motion::race_data::RaceData;
use crate::formats::terrain::property::{ObjectProperty, PropertyKind};

/// One place an effect (or fly script) is used.
#[derive(Debug, Clone, PartialEq)]
pub enum EffectUsage {
    /// A motion plays it `start_time` seconds in, on the actor (or on the target).
    MotionEvent { motion_file: String, start_time: f32, on_target: bool, bone_name: String },
    /// A motion launches this fly script.
    MotionFly { motion_file: String, start_time: f32 },
    /// A race keeps it attached to a bone.
    RaceAttachment { race_file: String, bone_name: String },
    /// A race's smoke slot (`SmokeFileName`).
    RaceSmoke { race_file: String, slot: usize },
    /// A map object (`.pre` property) shows it; the area files place it by this CRC.
    MapObject { property_crc: u32 },
    /// A flying object carries it (trail) or explodes with it.
    FlyingObject { fly_file: String },
    /// The client registers it under a fixed index (`EFFECT_HIT`, `FLY_EXP`, ...).
    ClientTable { index_name: &'static str, attach_bone: &'static str },
}

#[derive(Debug, Clone, Default)]
pub struct EffectUsageIndex {
    usages: BTreeMap<String, Vec<EffectUsage>>,
}

impl EffectUsageIndex {
    /// An index holding the client's own tables.
    pub fn with_client_tables() -> Self {
        let mut index = Self::default();
        for effect in CLIENT_EFFECTS.iter().chain(&EMOTICON_EFFECTS) {
            index.add(effect.effect_file, EffectUsage::ClientTable { index_name: effect.index_name, attach_bone: effect.attach_bone });
        }
        for fly in &CLIENT_FLY_EFFECTS {
            index.add(fly.fly_file, EffectUsage::ClientTable { index_name: fly.index_name, attach_bone: "" });
        }
        index
    }

    fn add(&mut self, file: &str, usage: EffectUsage) {
        if !file.is_empty() {
            self.usages.entry(normalize_script_path(file)).or_default().push(usage);
        }
    }

    pub fn add_motion(&mut self, motion_file: &str, motion: &MotionData) {
        let motion_file = normalize_script_path(motion_file);
        for event in &motion.events {
            match &event.kind {
                MotionEventKind::Effect { effect_file, bone_name, .. } => self.add(effect_file, EffectUsage::MotionEvent { motion_file: motion_file.clone(), start_time: event.start_time, on_target: false, bone_name: bone_name.clone() }),
                MotionEventKind::EffectToTarget { effect_file, .. } => self.add(effect_file, EffectUsage::MotionEvent { motion_file: motion_file.clone(), start_time: event.start_time, on_target: true, bone_name: String::new() }),
                MotionEventKind::Fly { fly_file, .. } => self.add(fly_file, EffectUsage::MotionFly { motion_file: motion_file.clone(), start_time: event.start_time }),
                _ => {}
            }
        }
    }

    pub fn add_race(&mut self, race_file: &str, race: &RaceData) {
        let race_file = normalize_script_path(race_file);
        for attaching in &race.attaching_data {
            if let AttachedThing::Effect { effect_file, .. } = &attaching.thing {
                self.add(effect_file, EffectUsage::RaceAttachment { race_file: race_file.clone(), bone_name: attaching.bone_name.clone() });
            }
        }
        for (slot, effect_file) in &race.smoke_effects {
            self.add(effect_file, EffectUsage::RaceSmoke { race_file: race_file.clone(), slot: *slot });
        }
    }

    pub fn add_property(&mut self, property: &ObjectProperty) {
        if let PropertyKind::Effect { effect_file } = &property.kind {
            self.add(effect_file, EffectUsage::MapObject { property_crc: property.crc });
        }
    }

    pub fn add_fly(&mut self, fly_file: &str, fly: &FlyData) {
        let fly_file = normalize_script_path(fly_file);
        for effect_file in fly.effect_files() {
            self.add(effect_file, EffectUsage::FlyingObject { fly_file: fly_file.clone() });
        }
    }

    /// The usages of `effect_file` (any case / slash form).
    pub fn usages(&self, effect_file: &str) -> &[EffectUsage] {
        self.usages.get(&normalize_script_path(effect_file)).map_or(&[], Vec::as_slice)
    }

    /// Every referenced effect / fly file (pack form) with its usages, sorted by path.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &[EffectUsage])> {
        self.usages.iter().map(|(file, usages)| (file.as_str(), usages.as_slice()))
    }

    pub fn len(&self) -> usize {
        self.usages.len()
    }

    pub fn is_empty(&self) -> bool {
        self.usages.is_empty()
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/effect/effect_usage.rs"]
mod tests;
