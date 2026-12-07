//! `.msf` flying object scripts: arrows, spells and fireworks launched by motion events (type 6) or by the client
//! (`g_vFlyEffectData`). Port of `CFlyingData::LoadScriptFile` (`GameLib/FlyingData.cpp`).
//!
//! ```text
//! InitialVelocity 500.0   Range 100000.0          required
//! SpreadingFlag  ConeAngle  RollAngle  AngularVelocity x y z  Gravity  Acceleration x y z
//! HitOnBackground  HitOnAnotherMonster  PierceCount  BombRange  BombEffect "boom.mse"
//! HomingFlag  HomingStartTime  HomingMaxAngle
//! Group AttachData { Type 1  FlyType 2  AttachFile "fly.mse"  TailFlag 1  TailColor 1972240639d
//!                    TailLength  TailSize  TailShapeRect  Roll  Distance  Period  Amplitude }
//! ```

use super::effect_data::{folder_of, resolve};
use crate::formats::format_error::{FormatError, required};
use crate::formats::token_text::TokenGroup;

const FILE_KIND: &str = "msf";

/// The trail drawn behind a flying object.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlyingTail {
    /// ARGB as the client stores it (`TailColor` read with `atoi`; the trailing `d` of the files is ignored).
    pub color: u32,
    pub length: f32,
    pub size: f32,
    pub rectangle_shape: bool,
}

/// Something drawn on the flying object (`TFlyingAttachData`).
#[derive(Debug, Clone, PartialEq)]
pub struct FlyingAttachment {
    /// `Type`: 0 none, 1 effect, 2 object (not implemented in the client) (`FLY_ATTACH_*`).
    pub attach_type: i32,
    /// `FlyType`: 0 none, 1 line, 2 multi line, 3 sine wave, 4 exponential (`FLY_ATTACH_TYPE_*`).
    pub fly_type: i32,
    /// Resolved effect file; empty when none.
    pub attach_file: String,
    pub tail: Option<FlyingTail>,
    pub roll: f32,
    pub distance: f32,
    pub period: f32,
    pub amplitude: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FlyData {
    pub spreading: bool,
    pub maintain_parallel: bool,
    pub initial_velocity: f32,
    pub cone_angle: f32,
    pub roll_angle: f32,
    pub angular_velocity: [f32; 3],
    pub gravity: f32,
    pub hit_on_background: bool,
    pub hit_on_another_monster: bool,
    pub pierce_count: i32,
    pub bomb_range: f32,
    /// Resolved explosion effect; `None` when none.
    pub bomb_effect: Option<String>,
    pub homing: bool,
    pub homing_start_time: f32,
    pub homing_maximum_angle: f32,
    pub range: f32,
    pub acceleration: [f32; 3],
    pub attachments: Vec<FlyingAttachment>,
}

impl FlyData {
    /// Reads a fly script; `script_path` resolves relative effect names (pass `""` to keep them).
    pub fn parse(data: &[u8], script_path: &str) -> Result<Self, FormatError> {
        let top = TokenGroup::parse(data)?;
        let folder = folder_of(script_path);
        let flag = |key: &str| top.integer(key).is_some_and(|value| value != 0);
        let attachments = top
            .children
            .iter()
            .filter(|child| child.name == "attachdata")
            .filter_map(|child| {
                // Without `Type` the client skips the group.
                let attach_type = child.integer("type")?;
                let tail = (child.integer("tailflag").unwrap_or(0) != 0).then(|| FlyingTail {
                    color: child.unsigned("tailcolor").unwrap_or(0xffff_ffff),
                    length: child.real("taillength").unwrap_or(1.0),
                    size: child.real("tailsize").unwrap_or(10.0),
                    rectangle_shape: child.integer("tailshaperect").unwrap_or(0) != 0,
                });
                Some(FlyingAttachment {
                    attach_type,
                    fly_type: child.integer("flytype").unwrap_or(0),
                    attach_file: child.text("attachfile").filter(|file| !file.is_empty()).map(|file| resolve(file, &folder)).unwrap_or_default(),
                    tail,
                    roll: child.real("roll").unwrap_or(0.0),
                    distance: child.real("distance").unwrap_or(0.0),
                    period: child.real("period").unwrap_or(1.0),
                    amplitude: child.real("amplitude").unwrap_or(0.0),
                })
            })
            .collect();
        Ok(Self {
            spreading: flag("spreadingflag"),
            maintain_parallel: flag("maintainparallelflag"),
            initial_velocity: required(top.real("initialvelocity"), FILE_KIND, "InitialVelocity")?,
            cone_angle: top.real("coneangle").unwrap_or(0.0),
            roll_angle: top.real("rollangle").unwrap_or(0.0),
            angular_velocity: top.reals::<3>("angularvelocity").unwrap_or_default(),
            gravity: top.real("gravity").unwrap_or(0.0),
            hit_on_background: flag("hitonbackground"),
            hit_on_another_monster: flag("hitonanothermonster"),
            pierce_count: top.integer("piercecount").unwrap_or(0),
            bomb_range: top.real("bombrange").unwrap_or(10.0),
            bomb_effect: top.text("bombeffect").filter(|file| !file.is_empty()).map(|file| resolve(file, &folder)),
            homing: flag("homingflag"),
            homing_start_time: top.real("homingstarttime").unwrap_or(0.0),
            homing_maximum_angle: top.real("homingmaxangle").unwrap_or(0.0),
            range: required(top.real("range"), FILE_KIND, "Range")?,
            acceleration: top.reals::<3>("acceleration").unwrap_or_default(),
            attachments,
        })
    }

    /// Every effect file the flying object uses (attachments, then the explosion).
    pub fn effect_files(&self) -> impl Iterator<Item = &str> {
        self.attachments.iter().map(|attachment| attachment.attach_file.as_str()).filter(|file| !file.is_empty()).chain(self.bomb_effect.as_deref())
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/effect/fly_data.rs"]
mod tests;
