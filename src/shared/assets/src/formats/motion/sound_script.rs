//! `.mss` sound scripts: the sounds a motion plays and when (`ScriptType CharacterSoundInformation`). Port of
//! `NSound::LoadSoundInformationPiece` and `NSound::DataToInstance` (`MilesLib/Type.cpp`). A motion
//! `d:/ymir work/<path>.msa` finds its sounds in `sound/<path>.mss`
//! ([`super::motion_data::sound_script_path_for_motion`]).
//!
//! ```text
//! ScriptType        CharacterSoundInformation
//! SoundDataCount    2
//! SoundData00       0.132000 "sound/common/swing/w_1h_c_1.wav"
//! SoundData01       0.099000 "sound/pc/warrior/voice/1_soft1.wav"
//! ```
//!
//! About a sixth of the `.mss` files in the packs say `ScriptType MotionScript` and hold nothing else; they have no
//! `SoundDataCount`, so the client's load fails and the motion is silent. [`SoundScript::parse`] fails the same way.

use super::super::format_error::{FormatError, required};
use super::super::token_text::{TokenGroup, parse_real};

const FILE_KIND: &str = "mss";

/// One sound of a motion.
#[derive(Debug, Clone, PartialEq)]
pub struct MotionSound {
    /// Seconds from the motion start.
    pub time: f32,
    /// The `.wav` / `.mp3` as written (usually already `sound/...`).
    pub sound_file: String,
}

impl MotionSound {
    /// The frame the client plays the sound on (`dwFrame = time / (1 / fps)`, truncated).
    pub fn frame(&self, frames_per_second: f32) -> u32 {
        (self.time * frames_per_second) as u32
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SoundScript {
    /// In file order (the client does not sort them).
    pub sounds: Vec<MotionSound>,
}

impl SoundScript {
    pub fn parse(data: &[u8]) -> Result<Self, FormatError> {
        let top = TokenGroup::parse(data)?;
        let count = required(top.integer("sounddatacount"), FILE_KIND, "SoundDataCount")?;
        let sounds = (0..count.max(0) as usize)
            .map(|index| {
                let key = format!("sounddata{index:02}");
                let tokens = required(top.tokens(&key), FILE_KIND, &key)?;
                match tokens {
                    [time, sound_file] => Ok(MotionSound { time: parse_real(time), sound_file: sound_file.clone() }),
                    _ => Err(FormatError::new(format!("{FILE_KIND}: {key} {} değer (beklenen 2)", tokens.len()))),
                }
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { sounds })
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/motion/sound_script.rs"]
mod tests;
