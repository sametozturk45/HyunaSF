//! Playing `.mse` effects: the particle systems of an [`EffectData`] simulated step by step, and what they show in a
//! frame. Pure: no GPU, no files, and every random choice comes from the instance's own seeded [`EffectRandom`].
//!
//! Port of the old client's `EffectLib`: `CEffectInstance::OnUpdate` (an effect lives while any element does),
//! `CEffectElementBaseInstance::Update` (an element waits for its start time), `CParticleSystemInstance::OnUpdate` /
//! `CreateParticles` (cycles, loops, emission), `CParticleSystemData::BuildDecorator` with the decorators of
//! `EffectUpdateDecorator.h` (what changes over a particle's life), `CParticleInstance::Update` (movement) and
//! `CEffectElementBase::GetPosition` (the emitter's path).
//!
//! Spaces: an effect lives in the space of whatever it is attached to (centimetres, Z up); `origin` takes that
//! space to drawn space. Particles of an "attached" system (`AttachEnable`) are kept in effect space and follow the
//! origin; the others are placed in drawn space when they are born and stay behind when the origin moves on.
//!
//! Mesh and light elements are not played yet; [`EffectInstance::advance`] marks where they belong.

use std::sync::Arc;

use glam::{Mat4, Quat, Vec2, Vec3};
use hyunasf_assets::formats::effect::effect_data::{EffectData, ParticleSystem};
use hyunasf_assets::formats::effect::time_event::{MovingType, PositionKey, TimeEventTable};

/// The frame rate the old client's effects were made for. Two of its rules count per frame instead of per second
/// (air resistance, the emitter's angular velocity); they are applied as if frames were this long, whatever the
/// real frame rate is.
pub const REFERENCE_FRAMES_PER_SECOND: f32 = 60.0;
/// Longest single simulation step; a longer time is played as several steps, so that a slow frame (or a jump to a
/// moment of the effect) emits and moves particles as a run of ordinary frames would.
pub const MAXIMUM_STEP_SECONDS: f32 = 1.0 / 30.0;

/// Half the side of the cube random directions are picked from before they are made unit length
/// (`frandom(-500.0f, 500.0f)` in `CreateParticles`).
const DIRECTION_SAMPLING_EXTENT: f32 = 500.0;
/// Speed of the particles of "inner" / "outer" emitters along their direction, before the emitting velocity
/// multiplies it.
const ADVANCED_EMITTER_SPEED: f32 = 100.0;
/// What the random spread of the emitting direction is multiplied with.
const EMITTING_DIRECTION_SPREAD_SCALE: f32 = 1000.0;
/// Texture animations with a shorter frame delay stand still (`BuildDecorator`).
const MINIMUM_TEXTURE_ANIMATION_DELAY: f32 = 1e-6;
/// Below this cosine of the origin's tilt a lying particle does not take over the origin's heading.
const MINIMUM_LYING_TILT_COSINE: f32 = 0.00001;

const EMITTER_SHAPE_POINT: u8 = 0;
const EMITTER_SHAPE_ELLIPSE: u8 = 1;
const EMITTER_SHAPE_SQUARE: u8 = 2;
const EMITTER_SHAPE_SPHERE: u8 = 3;
const EMITTER_ADVANCED_TYPE_OUTER: u8 = 1;
const EMITTER_ADVANCED_TYPE_INNER: u8 = 2;
const ROTATION_TYPE_TIME_EVENT: u8 = 1;
const ROTATION_TYPE_CLOCKWISE: u8 = 2;
const ROTATION_TYPE_COUNTER_CLOCKWISE: u8 = 3;
const ROTATION_TYPE_RANDOM_DIRECTION: u8 = 4;
const TEXTURE_ANIMATION_TYPE_FORWARD: u8 = 1;
const TEXTURE_ANIMATION_TYPE_BACKWARD: u8 = 2;
const TEXTURE_ANIMATION_TYPE_RANDOM_FRAME: u8 = 3;
const TEXTURE_ANIMATION_TYPE_RANDOM_DIRECTION: u8 = 4;

/// The random numbers of one effect instance (SplitMix64): small, fast, and the same run for the same seed, so
/// tests and screenshots repeat. Stands in for the old client's global `random()` / `frandom()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectRandom {
    state: u64,
}

impl EffectRandom {
    const INCREMENT: u64 = 0x9E37_79B9_7F4A_7C15;
    const FIRST_MULTIPLIER: u64 = 0xBF58_476D_1CE4_E5B9;
    const SECOND_MULTIPLIER: u64 = 0x94D0_49BB_1331_11EB;
    /// Bits of a fraction: as many as an `f32` holds exactly.
    const FRACTION_BITS: u32 = 24;

    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    pub fn next_number(&mut self) -> u64 {
        self.state = self.state.wrapping_add(Self::INCREMENT);
        let mut mixed = self.state;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(Self::FIRST_MULTIPLIER);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(Self::SECOND_MULTIPLIER);
        mixed ^ (mixed >> 31)
    }

    /// Evenly spread in `0.0..1.0`.
    pub fn fraction(&mut self) -> f32 {
        (self.next_number() >> (u64::BITS - Self::FRACTION_BITS)) as f32 / (1u32 << Self::FRACTION_BITS) as f32
    }

    /// Evenly spread between the two bounds (`frandom`).
    pub fn between(&mut self, minimum: f32, maximum: f32) -> f32 {
        minimum + (maximum - minimum) * self.fraction()
    }

    /// One of `0..count` (`random_range(0, count - 1)`); zero for an empty range.
    pub fn index(&mut self, count: usize) -> usize {
        if count == 0 { 0 } else { (self.next_number() % count as u64) as usize }
    }

    /// Heads or tails (`random() & 1`).
    pub fn coin(&mut self) -> bool {
        self.next_number() & 1 == 1
    }
}

/// How a particle's quad is turned (`BILLBOARD_TYPE_*`, `EffectLib/Type.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BillboardType {
    /// `BILLBOARD_TYPE_NONE`; the old client draws it like [`Self::AllAxes`].
    None,
    /// Faces the camera.
    AllAxes,
    /// Upright, turning around the vertical toward the camera.
    AroundVertical,
    /// Flat on the ground.
    Lying,
    /// Two upright crossed quads.
    TwoFaces,
    /// Three upright crossed quads.
    ThreeFaces,
}

impl BillboardType {
    /// Unknown numbers fall into the old client's `default:` branch, which is the camera facing one.
    pub fn from_number(number: u8) -> Self {
        match number {
            0 => Self::None,
            2 => Self::AroundVertical,
            3 => Self::Lying,
            4 => Self::TwoFaces,
            5 => Self::ThreeFaces,
            _ => Self::AllAxes,
        }
    }
}

/// Where an element is on its path `time` seconds after it started, relative to the effect's origin. Port of
/// `CEffectElementBase::GetPosition`: the keys' positions joined by straight lines or quadratic Bézier curves
/// (the control point is relative to the key the segment starts at), the first / last position outside them.
pub fn element_position(path: &[PositionKey], time: f32) -> Vec3 {
    let (Some(first), Some(last)) = (path.first(), path.last()) else {
        return Vec3::ZERO;
    };
    if path.len() == 1 || first.time > time {
        return Vec3::from_array(first.position);
    }
    if last.time < time {
        return Vec3::from_array(last.position);
    }
    // The first key at or after the time (`std::lower_bound`), and the one before it.
    let next_index = path.partition_point(|key| key.time < time);
    let Some(previous_index) = next_index.checked_sub(1) else {
        return Vec3::from_array(first.position);
    };
    let (previous, next) = (&path[previous_index], &path[next_index]);
    let (previous_position, next_position) = (Vec3::from_array(previous.position), Vec3::from_array(next.position));
    let progress = (time - previous.time) / (next.time - previous.time);
    match previous.moving_type {
        MovingType::Direct => previous_position.lerp(next_position, progress),
        MovingType::BezierCurve { control_point } => previous_position * (1.0 - progress) * (1.0 - progress) + (previous_position + Vec3::from_array(control_point)) * (1.0 - progress) * progress * 2.0 + next_position * progress * progress,
    }
}

/// How a particle's rotation changes (`CRotationDecorator` with or without `CRotationSpeedValueDecorator`).
#[derive(Debug, Clone, Copy, PartialEq)]
enum RotationChange {
    None,
    /// Degrees per second from the rotation table, by the fraction of the particle's life.
    FromTable,
    /// Degrees per second.
    Constant(f32),
}

/// How a particle steps through its texture frames (`CTextureAnimation*Decorator`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextureAnimation {
    None,
    Forward,
    Backward,
    RandomFrame,
}

/// What the particles born in one step share: the old client builds the first one's decorators and clones them for
/// the rest, so the random choices among them are made once per step.
#[derive(Debug, Clone, Copy, PartialEq)]
struct BirthTraits {
    rotation_change: RotationChange,
    texture_animation: TextureAnimation,
}

/// One particle (`CParticleInstance`). Positions are in effect space for attached systems, else in drawn space.
#[derive(Debug, Clone, PartialEq)]
struct Particle {
    position: Vec3,
    last_position: Vec3,
    /// Where the emitter was when the particle was born; the emitter's angular velocity turns the particle around
    /// it.
    start_position: Vec3,
    velocity: Vec3,
    half_size: Vec2,
    scale: Vec2,
    rotation_degrees: f32,
    rotation_change: RotationChange,
    color: [f32; 4],
    life_time: f32,
    remaining_life: f32,
    frame_index: usize,
    texture_animation: TextureAnimation,
    /// Seconds until the texture animation takes its next step.
    frame_countdown: f32,
}

impl Particle {
    /// One step of a particle's life; `false` when it is over. Port of `CParticleInstance::Update` with the
    /// decorator chain in its order: rotation, texture animation, scale, color, gravity, air resistance.
    fn update(&mut self, system: &ParticleSystem, elapsed_seconds: f32, angular_velocity_degrees: f32, vertical: Vec3, random: &mut EffectRandom) -> bool {
        self.remaining_life -= elapsed_seconds;
        if self.remaining_life < 0.0 {
            return false;
        }
        let property = &system.particle;
        let life_fraction = (self.life_time - self.remaining_life) / self.life_time;

        let rotation_speed = match self.rotation_change {
            RotationChange::None => 0.0,
            RotationChange::FromTable => property.rotation.sample(life_fraction).unwrap_or(0.0),
            RotationChange::Constant(degrees_per_second) => degrees_per_second,
        };
        self.rotation_degrees += rotation_speed * elapsed_seconds;
        self.step_texture_animation(property.texture_files.len(), property.texture_animation_delay, elapsed_seconds, random);
        self.scale = Vec2::new(property.scale_x.sample(life_fraction).unwrap_or(0.0), property.scale_y.sample(life_fraction).unwrap_or(0.0));
        self.color = property.color_at(life_fraction);
        if let Some(gravity) = property.gravity.sample(life_fraction) {
            self.velocity.z -= gravity * elapsed_seconds;
        }
        if let Some(air_resistance) = property.air_resistance.sample(life_fraction) {
            // The old client multiplies by (1 - resistance) once per frame.
            self.velocity *= (1.0 - air_resistance).max(0.0).powf(elapsed_seconds * REFERENCE_FRAMES_PER_SECOND);
        }

        self.last_position = self.position;
        self.position += self.velocity * elapsed_seconds;
        if angular_velocity_degrees != 0.0 {
            // Degrees per frame in the old client; it turns against the mathematical direction around the
            // emitter's vertical (`vertical`: the effect's own Z for attached particles).
            let turn = Quat::from_axis_angle(vertical, -(angular_velocity_degrees * elapsed_seconds * REFERENCE_FRAMES_PER_SECOND).to_radians());
            if property.attached {
                // Attached particles turn in the level plane only: their height above the emitter stays.
                let turned = turn * (self.position - self.start_position).truncate().extend(0.0);
                self.position = Vec3::new(turned.x + self.start_position.x, turned.y + self.start_position.y, self.position.z);
            } else {
                self.position = turn * (self.position - self.start_position) + self.start_position;
            }
        }
        true
    }

    fn step_texture_animation(&mut self, frame_count: usize, frame_delay: f32, elapsed_seconds: f32, random: &mut EffectRandom) {
        if self.texture_animation == TextureAnimation::None {
            return;
        }
        self.frame_countdown -= elapsed_seconds;
        if self.texture_animation == TextureAnimation::RandomFrame && self.frame_countdown < 0.0 {
            self.frame_index = random.index(frame_count);
        }
        while self.frame_countdown < 0.0 {
            self.frame_countdown += frame_delay;
            match self.texture_animation {
                TextureAnimation::Forward => self.frame_index = (self.frame_index + 1) % frame_count,
                TextureAnimation::Backward => self.frame_index = self.frame_index.checked_sub(1).unwrap_or(frame_count - 1),
                TextureAnimation::None | TextureAnimation::RandomFrame => {}
            }
        }
    }
}

/// A particle as it is drawn this frame, in drawn space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawnParticle {
    /// The middle of the particle's quad.
    pub position: Vec3,
    /// Half the quad's extent: the script's size x / y times the scale x / y of this moment. As in the old client
    /// x is the extent across the texture's V (up and down on screen for an unturned camera facing particle) and
    /// y the one across U.
    pub half_size: Vec2,
    /// Turn in the quad's own plane, degrees.
    pub rotation_degrees: f32,
    /// RGBA, each 0..1.
    pub color: [f32; 4],
    /// How far the particle moved in its last step (stretched particles point along it).
    pub movement: Vec3,
}

/// The particles of one system that show the same texture frame: what one draw call needs.
#[derive(Debug, Clone, PartialEq)]
pub struct ParticleBatch<'effect> {
    /// Pack path of the texture (the animation frame these particles are at).
    pub texture_path: &'effect str,
    /// Direct3D 9 `D3DBLEND_*` numbers, as written in the script.
    pub blending_source: u8,
    pub blending_destination: u8,
    /// Direct3D 9 `D3DTOP_*` number: how the particle color and the texture are combined.
    pub color_operation: u8,
    pub billboard_type: BillboardType,
    /// The quads point along their movement instead of following the billboard type.
    pub stretched: bool,
    pub particles: Vec<DrawnParticle>,
}

/// One particle element being played (`CParticleSystemInstance` on top of `CEffectElementBaseInstance`).
#[derive(Debug, Clone, PartialEq)]
struct ParticleSystemInstance {
    /// Which of the effect's particle elements this plays.
    system_index: usize,
    /// Seconds left until the element starts; it starts on the step after this runs out.
    remaining_start_delay: f32,
    started: bool,
    /// Seconds into the current emission cycle.
    local_time: f32,
    /// Cycles left; zero loops without end.
    loop_count: i32,
    /// The fraction of a particle the emission rate has earned but not yet emitted.
    emission_residue: f32,
    particles: Vec<Particle>,
    alive: bool,
}

impl ParticleSystemInstance {
    fn new(system_index: usize, system: &ParticleSystem) -> Self {
        let start_time = system.timing.start_time;
        Self { system_index, remaining_start_delay: start_time, started: start_time <= 0.0, local_time: 0.0, loop_count: system.emitter.loop_count, emission_residue: 0.0, particles: Vec::new(), alive: true }
    }

    /// One step. Port of `CEffectElementBaseInstance::Update` and `CParticleSystemInstance::OnUpdate`.
    fn update(&mut self, system: &ParticleSystem, elapsed_seconds: f32, origin: &Mat4, emitting: bool, random: &mut EffectRandom) {
        if !self.alive {
            return;
        }
        if !self.started {
            self.remaining_start_delay -= elapsed_seconds;
            self.started = self.remaining_start_delay <= 0.0;
            return;
        }
        // The old client keeps a system without textures alive without ever updating or drawing its particles;
        // here it simply ends.
        if system.particle.texture_files.is_empty() {
            self.alive = false;
            return;
        }
        self.local_time += elapsed_seconds;
        let emitter = &system.emitter;
        let mut cycle_is_running = true;
        if self.local_time >= emitter.cycle_length {
            let loops_on = emitter.cycle_loop && {
                self.loop_count -= 1;
                self.loop_count != 0
            };
            if loops_on {
                // A count that went below zero belongs to an endless loop.
                self.loop_count = self.loop_count.max(0);
                self.local_time -= emitter.cycle_length;
            } else {
                cycle_is_running = false;
                self.loop_count = 1;
                if self.particles.is_empty() {
                    self.alive = false;
                    return;
                }
            }
        }

        let angular_velocity = emitter.emitting_angular_velocity.sample(self.local_time).unwrap_or(0.0);
        let vertical = if system.particle.attached { Vec3::Z } else { origin.transform_vector3(Vec3::Z).try_normalize().unwrap_or(Vec3::Z) };
        self.particles.retain_mut(|particle| particle.update(system, elapsed_seconds, angular_velocity, vertical, random));
        if emitting && cycle_is_running {
            self.create_particles(system, elapsed_seconds, origin, random);
        }
    }

    /// Emits what the emission rate allows in this step. Port of `CParticleSystemInstance::CreateParticles`.
    fn create_particles(&mut self, system: &ParticleSystem, elapsed_seconds: f32, origin: &Mat4, random: &mut EffectRandom) {
        let (emitter, property) = (&system.emitter, &system.particle);
        let sample = |table: &TimeEventTable| table.sample(self.local_time).unwrap_or(0.0);
        let creating_value = sample(&emitter.emission_count_per_second) * elapsed_seconds + self.emission_residue;
        let earned_count = creating_value as i64;
        self.emission_residue = creating_value - earned_count as f32;
        // Never more alive at once than the emitter allows.
        let room = i64::from(emitter.maximum_emission_count) - self.particles.len() as i64;
        let creating_count = earned_count.min(room);
        if creating_count <= 0 {
            return;
        }
        let life_time = sample(&emitter.life_time);
        if life_time == 0.0 {
            return;
        }
        let emitting_size = sample(&emitter.emitting_size_over_time);
        let emitter_position = element_position(&system.timing.path, self.local_time);
        let emitting_direction = Vec3::new(sample(&emitter.emitting_direction_x), sample(&emitter.emitting_direction_y), sample(&emitter.emitting_direction_z));
        let emitting_velocity = sample(&emitter.emitting_velocity);
        let half_size = Vec2::new(sample(&emitter.size_x), sample(&emitter.size_y));
        let billboard_type = BillboardType::from_number(property.billboard_type);
        let lying_rotation = if billboard_type == BillboardType::Lying { lying_heading_degrees(origin) } else { 0.0 };
        let frame_count = property.texture_files.len();
        let texture_animates = frame_count > 1;
        // Particles that are not attached leave effect space at birth.
        let (start_position, emitting_direction) = if property.attached { (emitter_position, emitting_direction) } else { (origin.transform_point3(emitter_position), origin.transform_vector3(emitting_direction)) };
        let mut traits: Option<BirthTraits> = None;

        for _ in 0..creating_count {
            let offset = emitter_offset(system, emitting_size, random);
            let position = if property.attached { offset + emitter_position } else { origin.transform_point3(offset + emitter_position) };

            let mut velocity = match emitter.advanced_type {
                EMITTER_ADVANCED_TYPE_INNER => (position - start_position).normalize_or_zero() * -ADVANCED_EMITTER_SPEED,
                EMITTER_ADVANCED_TYPE_OUTER if emitter.shape != EMITTER_SHAPE_POINT => (position - start_position).normalize_or_zero() * ADVANCED_EMITTER_SPEED,
                EMITTER_ADVANCED_TYPE_OUTER => Vec3::new(random.between(-ADVANCED_EMITTER_SPEED, ADVANCED_EMITTER_SPEED), random.between(-ADVANCED_EMITTER_SPEED, ADVANCED_EMITTER_SPEED), random.between(-ADVANCED_EMITTER_SPEED, ADVANCED_EMITTER_SPEED)),
                _ => Vec3::ZERO,
            };
            velocity += emitting_direction;
            for axis in 0..3 {
                let spread = emitter.emitting_direction[axis];
                if spread > 0.0 {
                    velocity[axis] += random.between(-spread / 2.0, spread / 2.0) * EMITTING_DIRECTION_SPREAD_SCALE;
                }
            }
            velocity *= emitting_velocity;

            let rotation_degrees = random.between(f32::from(property.rotation_random_start.0), f32::from(property.rotation_random_start.1)) + lying_rotation;

            // Texture animation: the direction and the frame a particle starts at.
            let mut frame_index = 0;
            let mut texture_animation = match property.texture_animation_type {
                TEXTURE_ANIMATION_TYPE_FORWARD => TextureAnimation::Forward,
                TEXTURE_ANIMATION_TYPE_BACKWARD => TextureAnimation::Backward,
                TEXTURE_ANIMATION_TYPE_RANDOM_FRAME => TextureAnimation::RandomFrame,
                _ => TextureAnimation::None,
            };
            if texture_animates {
                if property.texture_animation_type == TEXTURE_ANIMATION_TYPE_RANDOM_DIRECTION {
                    if random.coin() {
                        texture_animation = TextureAnimation::Forward;
                    } else {
                        frame_index = frame_count - 1;
                        texture_animation = TextureAnimation::Backward;
                    }
                }
                if property.texture_animation_random_start {
                    frame_index = random.index(frame_count);
                }
            }
            if !texture_animates || property.texture_animation_delay <= MINIMUM_TEXTURE_ANIMATION_DELAY {
                texture_animation = TextureAnimation::None;
            }
            let traits = *traits.get_or_insert_with(|| BirthTraits { rotation_change: rotation_change_of(system, random), texture_animation });

            self.particles.push(Particle {
                position,
                last_position: position - velocity * elapsed_seconds,
                start_position,
                velocity,
                half_size,
                scale: Vec2::new(property.scale_x.sample(0.0).unwrap_or(0.0), property.scale_y.sample(0.0).unwrap_or(0.0)),
                rotation_degrees,
                rotation_change: traits.rotation_change,
                color: property.color_at(0.0),
                life_time,
                remaining_life: life_time,
                frame_index,
                texture_animation: traits.texture_animation,
                frame_countdown: property.texture_animation_delay,
            });
        }
    }

    /// The system's live particles in drawn space, one batch per texture frame in frame order.
    fn append_batches<'effect>(&self, system: &'effect ParticleSystem, origin: &Mat4, batches: &mut Vec<ParticleBatch<'effect>>) {
        if !self.started || self.particles.is_empty() {
            return;
        }
        let property = &system.particle;
        for (frame_index, texture_path) in property.texture_files.iter().enumerate() {
            let particles: Vec<DrawnParticle> = self
                .particles
                .iter()
                .filter(|particle| particle.frame_index == frame_index)
                .map(|particle| {
                    let movement = particle.position - particle.last_position;
                    let (position, movement) = if property.attached { (origin.transform_point3(particle.position), origin.transform_vector3(movement)) } else { (particle.position, movement) };
                    DrawnParticle { position, half_size: particle.half_size * particle.scale, rotation_degrees: particle.rotation_degrees, color: particle.color, movement }
                })
                .collect();
            if !particles.is_empty() {
                batches.push(ParticleBatch { texture_path, blending_source: property.blending_source, blending_destination: property.blending_destination, color_operation: property.color_operation, billboard_type: BillboardType::from_number(property.billboard_type), stretched: property.stretched, particles });
            }
        }
    }
}

/// Where in the emitter's shape a particle is born, relative to the emitter (`EMITTER_SHAPE_*`).
fn emitter_offset(system: &ParticleSystem, emitting_size: f32, random: &mut EffectRandom) -> Vec3 {
    let emitter = &system.emitter;
    let mut direction = |level_only: bool| {
        let (x, y) = (random.between(-DIRECTION_SAMPLING_EXTENT, DIRECTION_SAMPLING_EXTENT), random.between(-DIRECTION_SAMPLING_EXTENT, DIRECTION_SAMPLING_EXTENT));
        let z = if level_only { 0.0 } else { random.between(-DIRECTION_SAMPLING_EXTENT, DIRECTION_SAMPLING_EXTENT) };
        let distance = if emitter.emit_from_edge { emitter.emitting_radius } else { random.between(0.0, emitter.emitting_radius) };
        Vec3::new(x, y, z).normalize_or_zero() * (distance + emitting_size)
    };
    match emitter.shape {
        EMITTER_SHAPE_ELLIPSE => direction(true),
        EMITTER_SHAPE_SQUARE => {
            let mut along = |size: f32| random.between(-size / 2.0, size / 2.0) + emitting_size;
            Vec3::new(along(emitter.emitting_size[0]), along(emitter.emitting_size[1]), along(emitter.emitting_size[2]))
        }
        EMITTER_SHAPE_SPHERE => direction(false),
        _ => Vec3::ZERO,
    }
}

/// How the particles born in a step rotate (`BuildDecorator`): nothing without a speed, unless the speed comes
/// from the rotation table; "random direction" picks one of the two directions.
fn rotation_change_of(system: &ParticleSystem, random: &mut EffectRandom) -> RotationChange {
    let property = &system.particle;
    if property.rotation_type == ROTATION_TYPE_TIME_EVENT {
        return RotationChange::FromTable;
    }
    if property.rotation_speed == 0.0 {
        return RotationChange::None;
    }
    match property.rotation_type {
        ROTATION_TYPE_CLOCKWISE => RotationChange::Constant(property.rotation_speed),
        ROTATION_TYPE_COUNTER_CLOCKWISE => RotationChange::Constant(-property.rotation_speed),
        ROTATION_TYPE_RANDOM_DIRECTION => RotationChange::Constant(if random.coin() { property.rotation_speed } else { -property.rotation_speed }),
        _ => RotationChange::None,
    }
}

/// The heading of the origin around the vertical, in degrees: lying particles are born turned by it, so that a
/// mark on the ground turns with the character it belongs to. Zero when the origin is tilted on its side (the old
/// client reads `-_12` and `_22` of the Direct3D matrix; its rows are the columns here).
fn lying_heading_degrees(origin: &Mat4) -> f32 {
    let tilt_sine = origin.z_axis.y;
    let tilt_cosine = (1.0 - tilt_sine * tilt_sine).sqrt();
    if tilt_cosine >= MINIMUM_LYING_TILT_COSINE { (-origin.x_axis.y).atan2(origin.y_axis.y).to_degrees() } else { 0.0 }
}

/// One playing effect (`CEffectInstance`): call [`Self::advance`] every frame, then draw
/// [`Self::particle_batches`] and the effect's meshes as they are at [`Self::age_seconds`]; drop it once [`Self::is_over`].
#[derive(Debug, Clone, PartialEq)]
pub struct EffectInstance {
    effect: Arc<EffectData>,
    particle_systems: Vec<ParticleSystemInstance>,
    random: EffectRandom,
    /// Effect space to drawn space, as of the last step.
    origin: Mat4,
    emitting: bool,
    /// Seconds played so far.
    age_seconds: f32,
    /// The age at which the last of the effect's meshes is over; 0 without meshes.
    meshes_end_at: f32,
}

impl EffectInstance {
    /// Starts playing `effect` from its beginning. Instances with the same seed play exactly alike.
    pub fn new(effect: Arc<EffectData>, seed: u64) -> Self {
        let particle_systems = effect.particles.iter().enumerate().map(|(system_index, system)| ParticleSystemInstance::new(system_index, system)).collect();
        Self { effect, particle_systems, random: EffectRandom::new(seed), origin: Mat4::IDENTITY, emitting: true, age_seconds: 0.0, meshes_end_at: 0.0 }
    }

    /// The same for an effect with meshes: they keep it alive until it is `meshes_end_at` seconds old.
    pub fn with_meshes_until(mut self, meshes_end_at: f32) -> Self {
        self.meshes_end_at = meshes_end_at;
        self
    }

    pub fn age_seconds(&self) -> f32 {
        self.age_seconds
    }

    /// Effect space to drawn space, as of the last step.
    pub fn origin(&self) -> Mat4 {
        self.origin
    }

    /// Its meshes show; they are gone at once when it is stopped, while the living particles play out.
    pub fn shows_meshes(&self) -> bool {
        self.emitting
    }

    pub fn effect(&self) -> &Arc<EffectData> {
        &self.effect
    }

    /// Plays `elapsed_seconds` more of the effect. `origin` takes effect space (what the effect is attached to:
    /// a character's bone, a place on the map) to drawn space at this moment. Long times are played as steps of
    /// at most [`MAXIMUM_STEP_SECONDS`].
    pub fn advance(&mut self, elapsed_seconds: f32, origin: Mat4) {
        self.origin = origin;
        if !elapsed_seconds.is_finite() || elapsed_seconds <= 0.0 {
            return;
        }
        self.age_seconds += elapsed_seconds;
        let step_count = (elapsed_seconds / MAXIMUM_STEP_SECONDS).ceil().max(1.0);
        let step_seconds = elapsed_seconds / step_count;
        for _ in 0..step_count as u32 {
            for system_instance in &mut self.particle_systems {
                system_instance.update(&self.effect.particles[system_instance.system_index], step_seconds, &origin, self.emitting, &mut self.random);
            }
            // Light elements (`CLightInstance`) are updated here once they are played; they keep the effect alive
            // like the particle systems do.
        }
    }

    /// Stops (or resumes) the birth of particles; the living ones play out (`CEffectInstance::SetDeactive`). A
    /// looping effect is ended softly this way: it is over once its last particle is gone.
    pub fn set_emitting(&mut self, emitting: bool) {
        self.emitting = emitting;
    }

    /// Whether everything the effect shows has ended (`!CEffectInstance::isAlive`). Looping effects never end by
    /// themselves. An effect is not over before its first step, and one that is not emitting ends when its
    /// particles do.
    pub fn is_over(&self) -> bool {
        let meshes_are_over = !self.emitting || self.age_seconds >= self.meshes_end_at;
        meshes_are_over && self.particle_systems.iter().all(|system_instance| !system_instance.alive || (!self.emitting && system_instance.started && system_instance.particles.is_empty()))
    }

    /// How many particles are alive in all systems together.
    pub fn particle_count(&self) -> usize {
        self.particle_systems.iter().map(|system_instance| system_instance.particles.len()).sum()
    }

    /// What to draw this frame: per particle system and texture frame the live particles in drawn space, in the
    /// order the old client draws them (systems in file order, frames in order).
    pub fn particle_batches(&self) -> Vec<ParticleBatch<'_>> {
        let mut batches = Vec::new();
        for system_instance in &self.particle_systems {
            system_instance.append_batches(&self.effect.particles[system_instance.system_index], &self.origin, &mut batches);
        }
        batches
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/particle_effect.rs"]
mod tests;
