//! Readers for effects: what plays when a character attacks, levels up, or a map object burns.
//!
//! ```text
//! *.mse        effect script: mesh / particle / light elements with timing      -> effect_data
//! *.mde        effect mesh: triangles written out per animation frame           -> effect_mesh
//! *.msf        flying object: speed, homing, trail and explosion effects        -> fly_data
//! (key tables) keyframe tables and element paths shared by the elements         -> time_event
//! (in code)    effects the client registers under fixed indices                 -> client_effect_table
//! (index)      which motion / race / map object / fly script uses which effect  -> effect_usage
//! ```
//!
//! Textures are pictures (`crate::decoded_image`). Effect sounds come from `sound/<path>.mss` (`crate::formats::motion::sound_script`).
//! Source: the client's `EffectLib/*`, `GameLib/FlyingData.cpp`, `UserInterface/PythonLoading.hpp`.

pub mod client_effect_table;
pub mod effect_data;
pub mod effect_mesh;
pub mod effect_usage;
pub mod fly_data;
pub mod time_event;

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/effect/real_data_tests.rs"]
mod real_data_tests;
