//! How the played character fights. As in the old client the fight is decided here, on the client: the character
//! walks up to what it was told to attack, swings the steps of its combo one after the other while the player
//! keeps asking for it, and at the moment a swing connects the server is told whom it hit
//! (`CPythonPlayer::__ReserveProcess_ClickActor`, `CActorInstance::InputComboAttackCommand` / `ComboProcess`).
//!
//! With a bow in the hand the same swing is a shot: it needs somebody to aim at, begins from as far as the bow reaches
//! and lets the arrow go instead of connecting ([`super::archery`], the bow parts of `CPythonPlayer::NEW_Attack` and
//! `__OnPressActor`).
//!
//! Pure state: positions, timings and the clock come in, decisions go out ([`CombatStep`]); the scene turns them
//! into steps, motions and packets.

use glam::Vec2;
use hyunasf_assets::formats::character::appearance::WeaponType;

use super::archery::{ArcherSituation, ShotRefusal};
use super::world_state::facing_of_direction;

/// The character attacks what it was sent to once it is this close, in centimetres, measured to the rim of the
/// target's body (`CInstanceBase::NEW_IsClickableDistanceDestInstance`).
pub const MELEE_ENGAGE_DISTANCE: f32 = 150.0;
/// How far from the character a swing still connects, in centimetres to the rim of the victim's body, and how
/// far to either side of where the character looks. The old client sweeps the weapon's path through the
/// victims' bodies; a reach and an arc stand in for that.
pub const MELEE_HIT_REACH: f32 = 220.0;
pub const MELEE_HIT_HALF_ARC_DEGREES: f32 = 100.0;
/// How much further a rider's swing reaches with the short weapons, in centimetres (`CInstanceBase::SetWeapon`, the
/// part about `__EXTRA_ATTACK_RANGE__`): from the back of a mount they would not reach anybody.
const RIDER_DAGGER_REACH_BONUS: f32 = 160.0;
const RIDER_FAN_REACH_BONUS: f32 = 180.0;
const RIDER_BELL_REACH_BONUS: f32 = 80.0;
/// The combo of a rider goes on with this step after its last one, without an end (`CActorInstance::__OnEndCombo`).
const RIDER_COMBO_RESTART_INDEX: usize = 1;
/// A swing whose script names no hit window connects after this part of it.
const FALLBACK_HIT_FRACTION: f32 = 0.4;
/// A combo step whose script names no time for the next step can be followed after this part of it
/// (`InputComboAttackCommand`: 90 % of the motion).
const FALLBACK_NEXT_STEP_FRACTION: f32 = 0.9;

/// One step of the character's combo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ComboStep {
    /// The motion number the step is announced with.
    pub motion_name: u16,
    pub duration_seconds: f32,
    /// Seconds into the motion at which it connects, or at which the arrow of a shot leaves the string.
    pub hit_time_seconds: Option<f32>,
    /// Seconds into the motion from which the next step may follow.
    pub next_step_time_seconds: Option<f32>,
    /// Centimetres the whole motion carries the character forward (the script's `Accumulation`); a rider stays where
    /// it is.
    pub carry_distance: f32,
}

impl ComboStep {
    fn hit_time(&self) -> f32 {
        self.hit_time_seconds.unwrap_or(self.duration_seconds * FALLBACK_HIT_FRACTION)
    }

    fn next_step_time(&self) -> f32 {
        self.next_step_time_seconds.unwrap_or(self.duration_seconds * FALLBACK_NEXT_STEP_FRACTION)
    }
}

/// The one the character is fighting or was sent to fight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Opponent {
    pub vid: u32,
    pub position: Vec2,
    /// Distance from its middle to the rim of its body, in centimetres.
    pub body_radius: f32,
    /// Alive and of a kind that can be attacked.
    pub is_attackable: bool,
    /// It stands where nobody may fight (`CInstanceBase::IsInSafe`). Only archers ask.
    pub is_in_safe_zone: bool,
}

/// What the fight looks like this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CombatSituation<'combo> {
    pub position: Vec2,
    pub facing_degrees: f32,
    /// Playing speed of the swings (1 at the normal attack speed).
    pub attack_pace: f32,
    pub combo: &'combo [ComboStep],
    /// The one the character was sent to attack, as the world has it now; `None` when it is gone or nobody was
    /// named.
    pub pursued: Option<Opponent>,
    /// The player keeps asking for attacks (the attack key or the mouse button is held).
    pub attack_held: bool,
    /// Where the held direction keys point, as a facing; `None` when none is held. A swing that starts while
    /// they are held goes that way, so the player steers the combo without letting go of the attack key
    /// (`CPythonPlayer::NEW_Attack`: the keys' direction relative to the camera is handed to the attack).
    pub steered_facing_degrees: Option<f32>,
    /// The character is alive.
    pub can_fight: bool,
    /// The character sits on a mount.
    pub is_riding: bool,
    /// What shooting depends on; `None` without a bow in the hand.
    pub archer: Option<ArcherSituation>,
}

impl CombatSituation<'_> {
    /// How near the middle of `opponent` has to be for a swing or a shot at it.
    fn engage_distance(&self, opponent: &Opponent) -> f32 {
        self.archer.map_or(MELEE_ENGAGE_DISTANCE + opponent.body_radius, |archer| archer.engage_distance(opponent.body_radius))
    }

    fn is_in_reach(&self, opponent: &Opponent) -> bool {
        self.position.distance(opponent.position) <= self.engage_distance(opponent)
    }
}

/// A swing that begins this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StartedSwing {
    pub motion_name: u16,
    pub facing_degrees: f32,
}

/// What the fight asks of the rest of the game this frame.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CombatStep {
    /// Walk here (toward the one to attack).
    pub walk_to: Option<Vec2>,
    /// A swing is in progress: the character stays where it is.
    pub is_swinging: bool,
    pub started: Option<StartedSwing>,
    /// The running swing connects now.
    pub connects: bool,
    /// The swing that begins this frame is a shot at this one: the server is told now whom the arrow is for
    /// (`CNormalBowAttack_FlyEventHandler_AutoClear::OnSetFlyTarget`).
    pub aims_at: Option<u32>,
    /// The arrow of the running shot leaves the string now, at this one (`OnShoot`).
    pub shoots_at: Option<u32>,
    /// The player asked for a shot that cannot be.
    pub refusal: Option<ShotRefusal>,
    /// Centimetres the swing carries the character forward this frame, the way it looks: a swing is a step
    /// toward the opponent, spread evenly over its motion (`CActorInstance::AccumulationMovement`).
    pub carry_distance: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Swing {
    step_index: usize,
    /// Seconds of the motion played so far.
    motion_seconds: f32,
    has_connected: bool,
    /// Whom the arrow is for; `None` for a swing of anything but a bow. It stays the same until the shot is over,
    /// whoever is selected meanwhile (`CActorInstance::CanChangeTarget`).
    aimed_vid: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlayerCombat {
    /// Whom the character was sent to attack and has not swung at yet.
    pursued_vid: Option<u32>,
    swing: Option<Swing>,
}

impl PlayerCombat {
    /// Sends the character to attack `vid`: it walks up to it and swings once (and goes on while attacks are
    /// held).
    pub fn pursue(&mut self, vid: u32) {
        self.pursued_vid = Some(vid);
    }

    /// The player gave another order (a step somewhere else): nobody is walked up to any more. A swing in
    /// progress still finishes.
    pub fn stop_pursuing(&mut self) {
        self.pursued_vid = None;
    }

    pub fn pursued_vid(&self) -> Option<u32> {
        self.pursued_vid
    }

    pub fn is_swinging(&self) -> bool {
        self.swing.is_some()
    }

    fn start_swing(&mut self, step_index: usize, facing_degrees: f32, combo: &[ComboStep], aimed_vid: Option<u32>) -> Option<StartedSwing> {
        let step = combo.get(step_index)?;
        self.swing = Some(Swing { step_index, motion_seconds: 0.0, has_connected: false, aimed_vid });
        Some(StartedSwing { motion_name: step.motion_name, facing_degrees })
    }

    /// Whom an archer shoots at this frame, near enough or not: the one it was sent to attack, else the selected one
    /// while the attack key is held. Asking for a shot that cannot be is answered with the reason and ends the
    /// pursuit: nobody is walked up to in vain.
    fn choose_mark(&mut self, archer: &ArcherSituation, pursued: Option<Opponent>, attack_held: bool) -> Result<Option<Opponent>, ShotRefusal> {
        let mark = match (pursued, attack_held) {
            (Some(pursued), _) => pursued,
            (None, true) => archer.selected.ok_or(ShotRefusal::NeedsTarget)?,
            (None, false) => return Ok(None),
        };
        if !mark.is_attackable {
            return Ok(None);
        }
        archer.check_shot(&mark).inspect_err(|_| self.pursued_vid = None)?;
        Ok(Some(mark))
    }

    /// Advances the fight by `elapsed_seconds`.
    pub fn advance(&mut self, elapsed_seconds: f32, situation: &CombatSituation) -> CombatStep {
        if !situation.can_fight {
            *self = Self::default();
            return CombatStep::default();
        }
        // Somebody who is gone or dead is not walked up to.
        let pursued = situation.pursued.filter(|opponent| Some(opponent.vid) == self.pursued_vid && opponent.is_attackable);
        if pursued.is_none() {
            self.pursued_vid = None;
        }
        let facing_toward = |opponent: &Opponent| {
            let direction = opponent.position - situation.position;
            if direction.length_squared() > f32::EPSILON { facing_of_direction(direction) } else { situation.facing_degrees }
        };
        let is_in_reach = |opponent: &Opponent| situation.is_in_reach(opponent);
        // Without a bow a swing needs nobody to be there; a shot always has somebody it is for.
        let (pursued, refusal) = match situation.archer.as_ref().map(|archer| self.choose_mark(archer, pursued, situation.attack_held)) {
            None => (pursued, None),
            Some(Ok(mark)) => (mark, None),
            Some(Err(refusal)) => (None, Some(refusal)),
        };
        let wants_attack = situation.archer.is_none() && situation.attack_held || pursued.as_ref().is_some_and(is_in_reach);
        let aimed_vid = pursued.filter(|_| situation.archer.is_some()).map(|opponent| opponent.vid);
        // A swing turns toward the pursued one when it is near; otherwise it goes where the direction keys point,
        // and without them where the character looks. Like the old client the turn is taken when a step of the
        // combo starts, not in the middle of one (`CActorInstance::InputComboAttackCommand` keeps the direction
        // for `__RunNextCombo`).
        let swing_facing = pursued.as_ref().filter(|opponent| is_in_reach(opponent)).map(facing_toward).or(situation.steered_facing_degrees).unwrap_or(situation.facing_degrees);

        let mut step = CombatStep { refusal, ..CombatStep::default() };
        if let Some(swing) = &mut self.swing {
            let Some(combo_step) = situation.combo.get(swing.step_index).copied() else {
                // The combo changed under the swing (the weapon was taken off): the swing is over.
                self.swing = None;
                return step;
            };
            let played_seconds = elapsed_seconds.max(0.0) * situation.attack_pace.max(0.0);
            // A rider goes where its mount goes, and no mount leaves its place in an attack (`AccumulationMovement`).
            if combo_step.duration_seconds > 0.0 && !situation.is_riding {
                // Only the part of the frame the motion still had to play carries the character.
                let carrying_seconds = played_seconds.min((combo_step.duration_seconds - swing.motion_seconds).max(0.0));
                step.carry_distance = combo_step.carry_distance * carrying_seconds / combo_step.duration_seconds;
            }
            swing.motion_seconds += played_seconds;
            if !swing.has_connected && swing.motion_seconds >= combo_step.hit_time() {
                swing.has_connected = true;
                step.shoots_at = swing.aimed_vid;
                step.connects = swing.aimed_vid.is_none();
            }
            let motion_seconds = swing.motion_seconds;
            let next_index = match swing.step_index + 1 {
                past_the_last if situation.is_riding && past_the_last == situation.combo.len() => RIDER_COMBO_RESTART_INDEX,
                next_index => next_index,
            };
            if wants_attack && next_index < situation.combo.len() && motion_seconds >= combo_step.next_step_time() {
                // The next step of the combo follows without waiting for the end of this one.
                step.started = self.start_swing(next_index, swing_facing, situation.combo, aimed_vid);
                self.pursued_vid = None;
            } else if motion_seconds >= combo_step.duration_seconds {
                self.swing = None;
            }
        }
        if self.swing.is_none() && wants_attack {
            // A fresh combo starts with its first step.
            step.started = self.start_swing(0, swing_facing, situation.combo, aimed_vid);
            if step.started.is_some() {
                self.pursued_vid = None;
            }
        }
        step.aims_at = aimed_vid.filter(|_| step.started.is_some());
        step.is_swinging = self.swing.is_some();
        // The direction keys lead an archer away from a mark that is too far, also while the attack key is held.
        let is_led_elsewhere = situation.archer.is_some() && situation.steered_facing_degrees.is_some();
        if !step.is_swinging && !is_led_elsewhere {
            let far_opponent = pursued.filter(|opponent| !is_in_reach(opponent));
            step.walk_to = far_opponent.map(|opponent| opponent.position);
            // One the attack key was held for is walked up to even when the key is let go (`__ReserveClickActor`).
            self.pursued_vid = far_opponent.map(|opponent| opponent.vid).or(self.pursued_vid);
        }
        step
    }
}

/// Seconds a starting swing takes to turn the character to where it goes (`CActorInstance::ComboAttack` calls
/// `BlendRotation` with 0.1 seconds).
pub const SWING_TURN_SECONDS: f32 = 0.1;

/// The turn of the character's body into a swing that just started. The swing itself counts as going its new way
/// from the first moment (the hit is worked out with that facing); only what is drawn turns over a short time
/// instead of jumping.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SwingTurn {
    from_degrees: f32,
    /// How far to turn, along the shorter way round: between -180 and 180 degrees.
    arc_degrees: f32,
    elapsed_seconds: f32,
}

impl SwingTurn {
    pub fn new(from_degrees: f32, to_degrees: f32) -> Self {
        Self { from_degrees, arc_degrees: (to_degrees - from_degrees + 180.0).rem_euclid(360.0) - 180.0, elapsed_seconds: 0.0 }
    }

    pub fn advance(&mut self, elapsed_seconds: f32) {
        self.elapsed_seconds += elapsed_seconds.max(0.0);
    }

    pub fn is_finished(&self) -> bool {
        self.elapsed_seconds >= SWING_TURN_SECONDS
    }

    /// Where the body looks now, between 0 and 360 degrees.
    pub fn facing_degrees(&self) -> f32 {
        let progress = (self.elapsed_seconds / SWING_TURN_SECONDS).clamp(0.0, 1.0);
        (self.from_degrees + self.arc_degrees * progress).rem_euclid(360.0)
    }
}

/// How far a swing with this weapon connects, in centimetres to the rim of the victim's body.
pub fn swing_reach(weapon_type: Option<WeaponType>, is_riding: bool) -> f32 {
    let bonus = match weapon_type.filter(|_| is_riding) {
        Some(WeaponType::Dagger) => RIDER_DAGGER_REACH_BONUS,
        Some(WeaponType::Fan) => RIDER_FAN_REACH_BONUS,
        Some(WeaponType::Bell) => RIDER_BELL_REACH_BONUS,
        _ => 0.0,
    };
    MELEE_HIT_REACH + bonus
}

/// Whether a swing of a character at `position` looking along `facing_degrees` that reaches `reach` far connects with
/// a body of `body_radius` at `victim_position`.
pub fn swing_connects(position: Vec2, facing_degrees: f32, reach: f32, victim_position: Vec2, body_radius: f32) -> bool {
    let to_victim = victim_position - position;
    let distance = to_victim.length();
    if distance > reach + body_radius {
        return false;
    }
    // Standing inside the victim's body there is no direction to it: it is hit.
    if distance <= body_radius.max(1.0) {
        return true;
    }
    let off_axis_degrees = (facing_of_direction(to_victim) - facing_degrees + 180.0).rem_euclid(360.0) - 180.0;
    off_axis_degrees.abs() <= MELEE_HIT_HALF_ARC_DEGREES
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/player_combat.rs"]
mod tests;
