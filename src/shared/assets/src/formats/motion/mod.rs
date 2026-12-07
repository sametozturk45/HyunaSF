//! Readers for character motions: what a race can do and how each motion plays.
//!
//! ```text
//! npclist.txt                          vnum -> race name -> folder                       -> race_table
//! <race folder>/<race>.msm             base model, shapes, hair, attached spheres/effects -> race_data
//! <race folder>/motlist.txt            mob / NPC motions: type -> .msa file + percentage  -> motion_list
//! player races (built into the client) mode -> motion -> .msa file + percentage           -> player_motion_table
//! <motion>.msa                         .gr2 animation, duration, combo / attack timing, events -> motion_data
//! sound/<motion path>.mss              sounds of a motion with their times              -> sound_script
//! <motion>.gr2                         the animation itself                              -> crate::formats::granny::animation
//! ```
//!
//! A motion is addressed by `(mode, name)` ([`motion_names`]); one name may have several `.msa` files with a
//! percentage for the random pick. Every reader is pure (bytes in, model out). The grouped text layout they share
//! is [`crate::formats::token_text::TokenGroup`].
//!
//! Source: the client's `GameLib/RaceMotionData.cpp`, `RaceMotionDataEvent.h`, `RaceDataFile.cpp`, `RaceData.cpp`,
//! `RaceManager.cpp`, `GameType.cpp`, `MilesLib/Type.cpp` and `UserInterface/PythonLoading.cpp` / `.hpp`.

pub mod attack_data;
pub mod motion_data;
pub mod motion_list;
pub mod motion_names;
pub mod player_motion_table;
pub mod race_data;
pub mod race_table;
pub mod sound_script;

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/motion/real_data_tests.rs"]
mod real_data_tests;
