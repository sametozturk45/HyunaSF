//! What the server itself sends flying from one actor to another (`GC_CREATE_FLY`): the light of life or spirit drawn
//! out of a victim, a firework. This module knows which object of the client's own table a number stands for, where it
//! starts and what it flies to; [`flying_objects`](super::flying_objects) loads, flies and draws it.
//!
//! Source: `CFlyingManager::CreateIndexedFly` (`GameLib/FlyingObjectManager.cpp`).

use glam::{Quat, Vec3};
use hyunasf_assets::formats::effect::client_effect_table::{CLIENT_FLY_EFFECTS, ClientFlyEffect};

/// How high over the feet of its actor a firework and an automatic shot start; a light starts at the feet.
const FIREWORK_START_RISE: f32 = 200.0;
const AUTOMATIC_SHOT_START_RISE: f32 = 100.0;
/// How far from its actor, how high and how far off to a side (degrees) a firework goes, least and most.
const FIREWORK_DISTANCES: [f32; 2] = [2000.0, 5000.0];
const FIREWORK_HEIGHTS: [f32; 2] = [1000.0, 2500.0];
const FIREWORK_TURNS: [f32; 2] = [-30.0, 30.0];

/// The way an object of the table goes (`INDEX_FLY_TYPE_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FlightPath {
    Light,
    Firework,
    AutomaticShot,
}

/// An object the server can send flying.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SentFlight {
    /// The `.msf` script of the object.
    pub fly_file: &'static str,
    path: FlightPath,
}

impl SentFlight {
    /// The object the packet calls `kind`; `None` for a number the client has no object for.
    pub fn of_kind(kind: u8) -> Option<Self> {
        // The table is in the order of the numbers (`FLY_*`), which begin with `FLY_NONE`.
        let ClientFlyEffect { fly_type_name, fly_file, .. } = CLIENT_FLY_EFFECTS.get(usize::from(kind).checked_sub(1)?)?;
        let path = match *fly_type_name {
            "INDEX_FLY_TYPE_NORMAL" => FlightPath::Light,
            "INDEX_FLY_TYPE_FIRE_CRACKER" => FlightPath::Firework,
            "INDEX_FLY_TYPE_AUTO_FIRE" => FlightPath::AutomaticShot,
            _ => return None,
        };
        Some(Self { fly_file, path })
    }

    /// Where it starts when the actor it comes from stands at `feet`.
    pub fn start(&self, feet: Vec3) -> Vec3 {
        feet + Vec3::Z
            * match self.path {
                FlightPath::Light => 0.0,
                FlightPath::Firework => FIREWORK_START_RISE,
                FlightPath::AutomaticShot => AUTOMATIC_SHOT_START_RISE,
            }
    }

    /// The place in the sky a firework goes to, in front of the actor at `feet` that looks along `facing`; the three
    /// `chances` (0 to 1) pick the distance, the height and the side. `None` for everything that flies to an actor.
    pub fn place_in_the_sky(&self, feet: Vec3, facing: Vec3, chances: [f32; 3]) -> Option<Vec3> {
        let between = |[least, most]: [f32; 2], chance: f32| least + (most - least) * chance;
        (self.path == FlightPath::Firework).then(|| {
            let direction = Quat::from_rotation_z(between(FIREWORK_TURNS, chances[2]).to_radians()) * facing;
            feet + direction * between(FIREWORK_DISTANCES, chances[0]) + Vec3::Z * between(FIREWORK_HEIGHTS, chances[1])
        })
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/sent_flight.rs"]
mod tests;
