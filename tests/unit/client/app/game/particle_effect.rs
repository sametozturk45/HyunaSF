//! Unit tests of `src/client/app/src/game/particle_effect.rs`; compiled into that module as its `tests` child.

use super::*;

/// One frame of the old client.
const FRAME_SECONDS: f32 = 1.0 / 60.0;

/// A script with one particle system: `emitter` and `particle` are the lines of the two property groups that
/// differ from a plain, still, white, one second particle of 10 x 20 emitted ten times a second.
fn effect_with(element: &str, emitter: &str, particle: &str) -> Arc<EffectData> {
    let script = format!(
        "Group Particle
{{
    {element}
    Group EmitterProperty
    {{
        MaxEmissionCount 100
        CycleLength 1.0
        CycleLoopEnable 0
        LoopCount 0
        EmitterShape 0
        List TimeEventEmissionCountPerSecond
        {{
            0.0 10.0
        }}
        List TimeEventLifeTime
        {{
            0.0 1.0
        }}
        List TimeEventSizeX
        {{
            0.0 10.0
        }}
        List TimeEventSizeY
        {{
            0.0 20.0
        }}
        {emitter}
    }}
    Group ParticleProperty
    {{
        SrcBlendType 5
        DestBlendType 6
        ColorOperationType 4
        BillboardType 1
        RotationType 0
        RotationSpeed 0.0
        RotationRandomStartingBegin 0
        RotationRandomStartingEnd 0
        AttachEnable 0
        StretchEnable 0
        TexAniType 0
        TexAniDelay 0.0
        TexAniRandomStartFrameEnable 0
        List TimeEventScaleX
        {{
            0.0 1.0
        }}
        List TimeEventScaleY
        {{
            0.0 1.0
        }}
        List TimeEventColorRed
        {{
            0.0 1.0
        }}
        List TimeEventColorGreen
        {{
            0.0 1.0
        }}
        List TimeEventColorBlue
        {{
            0.0 1.0
        }}
        List TimeEventAlpha
        {{
            0.0 1.0
        }}
        List TimeEventRotation
        {{
            0.0 0.0
        }}
        List TextureFiles
        {{
            \"spark.tga\"
        }}
        {particle}
    }}
}}
"
    );
    let effect = EffectData::parse(script.as_bytes(), "d:/ymir work/effect/test/test.mse").expect("the test script parses");
    assert_eq!(effect.unreadable_elements, Vec::<String>::new());
    assert_eq!(effect.particles.len(), 1);
    Arc::new(effect)
}

/// Later lines of a group win in the test scripts only if the earlier one is absent, so overrides are applied to
/// the parsed data instead.
fn modified(effect: Arc<EffectData>, change: impl FnOnce(&mut ParticleSystem)) -> Arc<EffectData> {
    let mut effect = Arc::unwrap_or_clone(effect);
    change(&mut effect.particles[0]);
    Arc::new(effect)
}

fn plain_effect() -> Arc<EffectData> {
    effect_with("", "", "")
}

fn table(keys: &[(f32, f32)]) -> TimeEventTable {
    TimeEventTable { events: keys.iter().map(|&(time, value)| hyunasf_assets::formats::effect::time_event::TimeEvent { time, value }).collect() }
}

/// Makes the system emit a single particle, in its first step.
fn emit_one_particle(system: &mut ParticleSystem) {
    system.emitter.emission_count_per_second = table(&[(0.0, 90.0)]);
    system.emitter.maximum_emission_count = 1;
}

fn play(instance: &mut EffectInstance, seconds: f32, origin: Mat4) {
    for _ in 0..(seconds / FRAME_SECONDS).round() as u32 {
        instance.advance(FRAME_SECONDS, origin);
    }
}

fn all_particles(instance: &EffectInstance) -> Vec<DrawnParticle> {
    instance.particle_batches().into_iter().flat_map(|batch| batch.particles).collect()
}

fn assert_close(actual: Vec3, expected: Vec3) {
    assert!((actual - expected).length() < 1e-2, "{actual} is not {expected}");
}

#[test]
fn random_numbers_repeat_for_a_seed_and_stay_in_range() {
    let (mut first, mut second, mut other) = (EffectRandom::new(7), EffectRandom::new(7), EffectRandom::new(8));
    let numbers: Vec<u64> = (0..5).map(|_| first.next_number()).collect();
    assert_eq!(numbers, (0..5).map(|_| second.next_number()).collect::<Vec<_>>());
    assert_ne!(numbers, (0..5).map(|_| other.next_number()).collect::<Vec<_>>());
    let fractions: Vec<f32> = (0..1000).map(|_| first.fraction()).collect();
    assert!(fractions.iter().all(|fraction| (0.0..1.0).contains(fraction)));
    let below_half = fractions.iter().filter(|fraction| **fraction < 0.5).count();
    assert!((400..600).contains(&below_half), "{below_half} of 1000 below one half");
    assert!((0..1000).all(|_| (-3.0..5.0).contains(&first.between(-3.0, 5.0))));
    assert!((0..1000).all(|_| first.index(4) < 4));
    assert_eq!(first.index(0), 0);
    let heads = (0..1000).filter(|_| first.coin()).count();
    assert!((400..600).contains(&heads), "{heads} heads of 1000");
}

#[test]
fn billboard_numbers_follow_the_old_clients_switch() {
    assert_eq!([0, 1, 2, 3, 4, 5, 9].map(BillboardType::from_number), [BillboardType::None, BillboardType::AllAxes, BillboardType::AroundVertical, BillboardType::Lying, BillboardType::TwoFaces, BillboardType::ThreeFaces, BillboardType::AllAxes]);
}

#[test]
fn an_element_follows_its_path() {
    let key = |time: f32, position: [f32; 3], moving_type: MovingType| PositionKey { time, position, moving_type };
    assert_eq!(element_position(&[], 1.0), Vec3::ZERO);
    assert_eq!(element_position(&[key(0.5, [1.0, 2.0, 3.0], MovingType::Direct)], 9.0), Vec3::new(1.0, 2.0, 3.0));
    let path = [key(1.0, [0.0, 0.0, 0.0], MovingType::Direct), key(2.0, [10.0, 0.0, 0.0], MovingType::BezierCurve { control_point: [0.0, 10.0, 0.0] }), key(4.0, [10.0, 0.0, 20.0], MovingType::Direct)];
    assert_close(element_position(&path, 0.0), Vec3::ZERO);
    assert_close(element_position(&path, 1.25), Vec3::new(2.5, 0.0, 0.0));
    assert_close(element_position(&path, 2.0), Vec3::new(10.0, 0.0, 0.0));
    // Half way along the curve: a quarter of each end and half of the control point (relative to the start key).
    assert_close(element_position(&path, 3.0), Vec3::new(10.0, 5.0, 5.0));
    assert_close(element_position(&path, 99.0), Vec3::new(10.0, 0.0, 20.0));
}

#[test]
fn particles_are_emitted_at_the_rate_of_the_emitter() {
    let mut instance = EffectInstance::new(plain_effect(), 1);
    assert_eq!(instance.particle_count(), 0);
    assert!(!instance.is_over());
    play(&mut instance, 0.5, Mat4::IDENTITY);
    // Ten a second for half a second; the fractions carry over from frame to frame.
    assert!((4..=5).contains(&instance.particle_count()), "{} particles", instance.particle_count());
    let batches = instance.particle_batches();
    assert_eq!(batches.len(), 1);
    let batch = &batches[0];
    assert_eq!((batch.texture_path, batch.blending_source, batch.blending_destination, batch.color_operation, batch.billboard_type, batch.stretched), ("d:/ymir work/effect/test/spark.tga", 5, 6, 4, BillboardType::AllAxes, false));
    assert!(batch.particles.iter().all(|particle| particle.half_size == Vec2::new(10.0, 20.0) && particle.color == [1.0; 4] && particle.position == Vec3::ZERO));
}

#[test]
fn no_more_particles_live_at_once_than_the_emitter_allows() {
    let effect = modified(plain_effect(), |system| {
        system.emitter.maximum_emission_count = 3;
        system.emitter.emission_count_per_second = table(&[(0.0, 600.0)]);
    });
    let mut instance = EffectInstance::new(effect, 1);
    play(&mut instance, 0.5, Mat4::IDENTITY);
    assert_eq!(instance.particle_count(), 3);
}

#[test]
fn an_effect_that_does_not_loop_ends_when_its_last_particle_is_gone() {
    let mut instance = EffectInstance::new(plain_effect(), 1);
    play(&mut instance, 0.9, Mat4::IDENTITY);
    assert!(!instance.is_over());
    // The cycle (one second) is over, the particles born late in it still live.
    play(&mut instance, 0.6, Mat4::IDENTITY);
    assert!(!instance.is_over());
    assert!(instance.particle_count() > 0 && instance.particle_count() < 9);
    play(&mut instance, 0.7, Mat4::IDENTITY);
    assert!(instance.is_over());
    assert_eq!(instance.particle_count(), 0);
    assert!(instance.particle_batches().is_empty());
    // Nothing comes back afterwards.
    play(&mut instance, 2.0, Mat4::IDENTITY);
    assert!(instance.is_over());
    assert_eq!(instance.particle_count(), 0);
}

#[test]
fn a_looping_effect_goes_on_without_end() {
    let effect = modified(plain_effect(), |system| system.emitter.cycle_loop = true);
    let mut instance = EffectInstance::new(effect, 1);
    for _ in 0..30 {
        play(&mut instance, 1.0, Mat4::IDENTITY);
        assert!(!instance.is_over());
        // Ten a second living one second each.
        assert!((8..=11).contains(&instance.particle_count()), "{} particles", instance.particle_count());
    }
}

#[test]
fn a_loop_count_limits_the_cycles() {
    let effect = modified(plain_effect(), |system| {
        system.emitter.cycle_loop = true;
        system.emitter.loop_count = 2;
    });
    let mut instance = EffectInstance::new(effect, 1);
    play(&mut instance, 1.9, Mat4::IDENTITY);
    let during_second_cycle = instance.particle_count();
    assert!((8..=11).contains(&during_second_cycle), "{during_second_cycle} particles");
    play(&mut instance, 1.0, Mat4::IDENTITY);
    assert!(instance.particle_count() < 3);
    play(&mut instance, 0.3, Mat4::IDENTITY);
    assert!(instance.is_over());
}

#[test]
fn stopping_the_emission_lets_a_looping_effect_play_out() {
    let effect = modified(plain_effect(), |system| system.emitter.cycle_loop = true);
    let mut instance = EffectInstance::new(effect, 1);
    play(&mut instance, 2.0, Mat4::IDENTITY);
    instance.set_emitting(false);
    assert!(!instance.is_over());
    play(&mut instance, 1.1, Mat4::IDENTITY);
    assert_eq!(instance.particle_count(), 0);
    assert!(instance.is_over());
}

#[test]
fn an_element_waits_for_its_start_time() {
    let mut instance = EffectInstance::new(effect_with("StartTime 0.5", "", ""), 1);
    play(&mut instance, 0.45, Mat4::IDENTITY);
    assert_eq!(instance.particle_count(), 0);
    assert!(!instance.is_over());
    play(&mut instance, 0.5, Mat4::IDENTITY);
    assert!(instance.particle_count() >= 3);
}

#[test]
fn the_same_seed_plays_the_same_effect() {
    let effect = modified(plain_effect(), |system| {
        system.emitter.shape = 3;
        system.emitter.emitting_radius = 50.0;
        system.emitter.advanced_type = 1;
        system.emitter.emitting_velocity = table(&[(0.0, 1.0)]);
    });
    let run = |seed: u64| {
        let mut instance = EffectInstance::new(Arc::clone(&effect), seed);
        play(&mut instance, 0.7, Mat4::IDENTITY);
        all_particles(&instance)
    };
    assert_eq!(run(5), run(5));
    assert_ne!(run(5), run(6));
    // Born inside the sphere and flying outward at one metre a second.
    for particle in run(5) {
        assert!(particle.position.length() <= 50.0 + 100.0 * 0.7 + 1e-2, "{}", particle.position);
        assert!((particle.movement.length() - 100.0 * FRAME_SECONDS).abs() < 1e-2 || particle.movement == Vec3::ZERO, "{}", particle.movement);
    }
}

#[test]
fn particles_move_with_their_velocity_and_fall_with_gravity() {
    let effect = modified(plain_effect(), |system| {
        emit_one_particle(system);
        system.emitter.emitting_direction_x = table(&[(0.0, 30.0)]);
        system.emitter.emitting_velocity = table(&[(0.0, 2.0)]);
        system.particle.gravity = table(&[(0.0, 100.0)]);
    });
    let mut instance = EffectInstance::new(effect, 1);
    instance.advance(FRAME_SECONDS, Mat4::IDENTITY);
    assert_eq!(instance.particle_count(), 1);
    play(&mut instance, 0.5, Mat4::IDENTITY);
    let particle = all_particles(&instance)[0];
    // 60 cm a second sideways; the fall is that of half a second of gravity (stepped, so a little more).
    assert!((particle.position.x - 30.0).abs() < 0.1, "{}", particle.position);
    assert!((particle.position.z - -0.5 * 100.0 * 0.25).abs() < 0.6, "{}", particle.position);
    assert!(particle.movement.x > 0.0 && particle.movement.z < 0.0);
}

#[test]
fn air_resistance_slows_particles_alike_at_any_frame_rate() {
    let effect = modified(plain_effect(), |system| {
        emit_one_particle(system);
        system.emitter.emitting_direction_x = table(&[(0.0, 100.0)]);
        system.emitter.emitting_velocity = table(&[(0.0, 1.0)]);
        system.particle.air_resistance = table(&[(0.0, 0.05)]);
    });
    let position_after_half_a_second = |steps_per_frame: u32| {
        let mut instance = EffectInstance::new(Arc::clone(&effect), 1);
        instance.advance(FRAME_SECONDS, Mat4::IDENTITY);
        for _ in 0..30 * steps_per_frame {
            instance.advance(FRAME_SECONDS / steps_per_frame as f32, Mat4::IDENTITY);
        }
        all_particles(&instance)[0].position.x
    };
    let (at_sixty, at_two_hundred_forty) = (position_after_half_a_second(1), position_after_half_a_second(4));
    // Without resistance it would be 50 cm away.
    assert!(at_sixty > 20.0 && at_sixty < 40.0, "{at_sixty}");
    assert!((at_sixty - at_two_hundred_forty).abs() < 1.0, "{at_sixty} at 60 frames a second, {at_two_hundred_forty} at 240");
}

#[test]
fn scale_and_color_follow_the_life_of_a_particle() {
    let effect = modified(plain_effect(), |system| {
        emit_one_particle(system);
        system.particle.scale_x = table(&[(0.0, 1.0), (1.0, 3.0)]);
        system.particle.scale_y = table(&[(0.0, 2.0), (0.5, 2.0), (1.0, 0.0)]);
        system.particle.red = table(&[(0.0, 1.0), (1.0, 0.0)]);
        system.particle.alpha = table(&[(0.0, 0.0), (0.25, 1.0), (1.0, 0.0)]);
    });
    let mut instance = EffectInstance::new(effect, 1);
    instance.advance(FRAME_SECONDS, Mat4::IDENTITY);
    let newborn = all_particles(&instance)[0];
    assert_eq!((newborn.half_size, newborn.color), (Vec2::new(10.0, 40.0), [1.0, 1.0, 1.0, 0.0]));
    play(&mut instance, 0.5, Mat4::IDENTITY);
    let half_way = all_particles(&instance)[0];
    assert!((half_way.half_size - Vec2::new(20.0, 40.0)).length() < 0.1, "{}", half_way.half_size);
    assert!((half_way.color[0] - 0.5).abs() < 0.01 && (half_way.color[3] - 2.0 / 3.0).abs() < 0.01, "{:?}", half_way.color);
    assert_eq!((half_way.color[1], half_way.color[2]), (1.0, 1.0));
}

#[test]
fn particles_rotate_as_their_rotation_type_says() {
    let rotation_after_half_a_second = |rotation_type: u8, rotation_speed: f32| {
        let effect = modified(plain_effect(), |system| {
            emit_one_particle(system);
            system.particle.rotation_type = rotation_type;
            system.particle.rotation_speed = rotation_speed;
            system.particle.rotation_random_start = (10, 10);
            system.particle.rotation = table(&[(0.0, 40.0)]);
        });
        let mut instance = EffectInstance::new(effect, 3);
        instance.advance(FRAME_SECONDS, Mat4::IDENTITY);
        play(&mut instance, 0.5, Mat4::IDENTITY);
        all_particles(&instance)[0].rotation_degrees
    };
    let close = |actual: f32, expected: f32| (actual - expected).abs() < 0.01;
    assert!(close(rotation_after_half_a_second(0, 90.0), 10.0));
    assert!(close(rotation_after_half_a_second(1, 0.0), 30.0));
    assert!(close(rotation_after_half_a_second(2, 90.0), 55.0));
    assert!(close(rotation_after_half_a_second(3, 90.0), -35.0));
    let random_direction = rotation_after_half_a_second(4, 90.0);
    assert!(close(random_direction, 55.0) || close(random_direction, -35.0), "{random_direction}");
    // A direction without a speed is no rotation.
    assert!(close(rotation_after_half_a_second(2, 0.0), 10.0));
}

#[test]
fn texture_frames_advance_and_split_the_particles_into_batches() {
    let effect = modified(plain_effect(), |system| {
        emit_one_particle(system);
        system.particle.texture_files = vec!["a.tga".into(), "b.tga".into(), "c.tga".into()];
        system.particle.texture_animation_type = 1;
        system.particle.texture_animation_delay = 0.1;
    });
    let frame_after = |effect: &Arc<EffectData>, seconds: f32| {
        let mut instance = EffectInstance::new(Arc::clone(effect), 1);
        instance.advance(FRAME_SECONDS, Mat4::IDENTITY);
        play(&mut instance, seconds, Mat4::IDENTITY);
        let batches = instance.particle_batches();
        assert_eq!(batches.len(), 1);
        batches[0].texture_path.to_owned()
    };
    assert_eq!([0.05, 0.15, 0.25, 0.35].map(|seconds| frame_after(&effect, seconds)), ["a.tga", "b.tga", "c.tga", "a.tga"]);
    let backward = modified(Arc::clone(&effect), |system| system.particle.texture_animation_type = 2);
    assert_eq!([0.05, 0.15, 0.25].map(|seconds| frame_after(&backward, seconds)), ["a.tga", "c.tga", "b.tga"]);
    // Without a delay the first frame stays.
    let still = modified(Arc::clone(&effect), |system| system.particle.texture_animation_delay = 0.0);
    assert_eq!(frame_after(&still, 0.35), "a.tga");

    // Particles of different ages are at different frames: one batch per frame, in frame order.
    let steady = modified(effect, |system| {
        system.emitter.emission_count_per_second = table(&[(0.0, 30.0)]);
        system.emitter.maximum_emission_count = 100;
    });
    let mut instance = EffectInstance::new(steady, 1);
    play(&mut instance, 0.5, Mat4::IDENTITY);
    let batches = instance.particle_batches();
    assert_eq!(batches.iter().map(|batch| batch.texture_path).collect::<Vec<_>>(), ["a.tga", "b.tga", "c.tga"]);
    assert_eq!(batches.iter().map(|batch| batch.particles.len()).sum::<usize>(), instance.particle_count());
}

#[test]
fn attached_particles_follow_the_origin_and_free_ones_stay_behind() {
    let burst = |attached: bool| {
        modified(plain_effect(), |system| {
            emit_one_particle(system);
            system.timing.path = vec![PositionKey { time: 0.0, position: [0.0, 0.0, 50.0], moving_type: MovingType::Direct }];
            system.particle.attached = attached;
        })
    };
    let first_origin = Mat4::from_translation(Vec3::new(1000.0, 2000.0, 0.0));
    let second_origin = Mat4::from_translation(Vec3::new(1300.0, 2000.0, 10.0)) * Mat4::from_rotation_z(1.0);
    for (attached, expected) in [(true, Vec3::new(1300.0, 2000.0, 60.0)), (false, Vec3::new(1000.0, 2000.0, 50.0))] {
        let mut instance = EffectInstance::new(burst(attached), 1);
        instance.advance(FRAME_SECONDS, first_origin);
        assert_close(all_particles(&instance)[0].position, Vec3::new(1000.0, 2000.0, 50.0));
        instance.advance(FRAME_SECONDS, second_origin);
        assert_close(all_particles(&instance)[0].position, expected);
    }
}

#[test]
fn the_emitting_direction_of_free_particles_turns_with_the_origin() {
    let effect = modified(plain_effect(), |system| {
        emit_one_particle(system);
        system.emitter.emitting_direction_x = table(&[(0.0, 60.0)]);
        system.emitter.emitting_velocity = table(&[(0.0, 1.0)]);
    });
    // The origin's X points along the world's Y.
    let origin = Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2);
    let mut instance = EffectInstance::new(effect, 1);
    instance.advance(FRAME_SECONDS, origin);
    play(&mut instance, 0.5, origin);
    assert_close(all_particles(&instance)[0].position, Vec3::new(0.0, 30.0, 0.0));
}

#[test]
fn the_angular_velocity_of_the_emitter_turns_particles_around_it() {
    let effect = modified(plain_effect(), |system| {
        emit_one_particle(system);
        system.emitter.shape = 1;
        system.emitter.emitting_radius = 40.0;
        system.emitter.emit_from_edge = true;
        // Three degrees a frame: half a turn in a second.
        system.emitter.emitting_angular_velocity = table(&[(0.0, 3.0)]);
        system.particle.attached = true;
    });
    let mut instance = EffectInstance::new(effect, 1);
    instance.advance(FRAME_SECONDS, Mat4::IDENTITY);
    let born_at = all_particles(&instance)[0].position;
    assert!((born_at.length() - 40.0).abs() < 1e-2 && born_at.z == 0.0);
    play(&mut instance, 0.5, Mat4::IDENTITY);
    let quarter_turn_later = all_particles(&instance)[0].position;
    // Clockwise seen from above.
    assert_close(quarter_turn_later, Vec3::new(born_at.y, -born_at.x, 0.0));
}

#[test]
fn a_long_step_is_played_as_several_short_ones() {
    let effect = modified(plain_effect(), |system| system.emitter.cycle_loop = true);
    let mut stepped = EffectInstance::new(Arc::clone(&effect), 1);
    play(&mut stepped, 3.0, Mat4::IDENTITY);
    let mut jumped = EffectInstance::new(effect, 1);
    jumped.advance(3.0, Mat4::IDENTITY);
    assert!((8..=11).contains(&jumped.particle_count()), "{} particles", jumped.particle_count());
    assert!(stepped.particle_count().abs_diff(jumped.particle_count()) <= 1);
    // Time that does not pass changes nothing.
    let before = jumped.clone();
    jumped.advance(0.0, Mat4::IDENTITY);
    jumped.advance(f32::NAN, Mat4::IDENTITY);
    assert_eq!(jumped, before);
}

#[test]
fn a_system_without_textures_or_an_effect_without_particles_is_over_at_once() {
    let textureless = modified(plain_effect(), |system| system.particle.texture_files.clear());
    let mut instance = EffectInstance::new(textureless, 1);
    instance.advance(FRAME_SECONDS, Mat4::IDENTITY);
    assert!(instance.is_over());
    assert!(EffectInstance::new(Arc::new(EffectData::default()), 1).is_over());
}

#[test]
fn lying_particles_are_born_turned_like_the_origin() {
    let effect = modified(plain_effect(), |system| {
        emit_one_particle(system);
        system.particle.billboard_type = 3;
        system.particle.attached = true;
    });
    let rotation_under = |origin: Mat4| {
        let mut instance = EffectInstance::new(Arc::clone(&effect), 1);
        instance.advance(FRAME_SECONDS, origin);
        all_particles(&instance)[0].rotation_degrees
    };
    assert_eq!(rotation_under(Mat4::IDENTITY), 0.0);
    assert!((rotation_under(Mat4::from_rotation_z(30f32.to_radians())) - -30.0).abs() < 1e-3);
}

#[test]
fn meshes_keep_an_effect_alive_until_they_are_over_or_it_is_stopped() {
    let effect = || Arc::new(EffectData::parse(b"BoundingSphereRadius 1.0\nBoundingSpherePosition 0.0 0.0 0.0\n", "").unwrap());
    let mut instance = EffectInstance::new(effect(), 1).with_meshes_until(0.5);
    instance.advance(0.3, Mat4::IDENTITY);
    assert!(!instance.is_over() && instance.shows_meshes());
    instance.advance(0.3, Mat4::IDENTITY);
    assert!(instance.is_over());
    assert!((instance.age_seconds() - 0.6).abs() < 1e-5);
    // An endless one ends when it is stopped, and its meshes are gone at once.
    let mut endless = EffectInstance::new(effect(), 1).with_meshes_until(f32::INFINITY);
    endless.advance(1000.0, Mat4::IDENTITY);
    assert!(!endless.is_over());
    endless.set_emitting(false);
    assert!(endless.is_over() && !endless.shows_meshes());
}
