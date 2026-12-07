//! Unit tests of `src/shared/assets/src/formats/effect/effect_data.rs`; compiled into that module as its `tests` child.

use super::*;

const EFFECT: &str = "BoundingSphereRadius 10\nBoundingSpherePosition 0 0 70\n\nGroup Particle\n{\n StartTime 0.5\n List TimeEventPosition\n {\n  0 \"MOVING_TYPE_DIRECT\" 0 0 0\n }\n Group EmitterProperty\n {\n  MaxEmissionCount 20\n  EmitterShape 3\n  List TimeEventEmissionCountPerSecond\n  {\n   0 150\n  }\n  List TimeEventLifeTime\n  {\n   0 0.5\n  }\n  List TimeEventSizeX\n  {\n   0 10\n  }\n  List TimeEventSizeY\n  {\n   0 10\n  }\n }\n Group ParticleProperty\n {\n  BillboardType 1\n  RotationType 4\n  RotationSpeed 0\n  RotationRandomStartingBegin 0\n  RotationRandomStartingEnd 360\n  StretchEnable 0\n  TexAniType 0\n  TexAniDelay 0.03\n  TexAniRandomStartFrameEnable 0\n  Gravity -5\n  List TimeEventScaleX\n  {\n   0 1\n  }\n  List TimeEventScaleY\n  {\n   0 1\n  }\n  List TimeEventColorRed\n  {\n   0 1\n  }\n  List TimeEventColorGreen\n  {\n   0 0.5\n  }\n  List TimeEventColorBlue\n  {\n  }\n  List TimeEventAlpha\n  {\n   0 1\n   1 0\n  }\n  List TimeEventRotation\n  {\n  }\n  List TextureFiles\n  {\n   \"spark.dds\"\n   \"d:/ymir work/effect/x.dds\"\n  }\n }\n}\nGroup Mesh\n{\n MeshFileName \"ring.mde\"\n MeshAnimationLoopEnable 0\n MeshAnimationFrameDelay 0.033\n MeshElementCount 1\n Group MeshElement00\n {\n  BillboardType 0\n  BlendingEnable 1\n  BlendingSrcType 5\n  BlendingDestType 2\n  TextureAnimationLoopEnable 0\n  TextureAnimationFrameDelay 0.02\n }\n}\nGroup Particle\n{\n Group EmitterProperty\n {\n }\n}\n";

#[test]
fn particles_and_meshes_are_read() {
    let effect = EffectData::parse(EFFECT.as_bytes(), "d:/ymir work/effect/fire/fire.mse").unwrap();
    assert_eq!(effect.bounding_sphere_position, [0.0, 0.0, 70.0]);
    assert_eq!(effect.particles.len(), 1);
    assert_eq!(effect.unreadable_elements.len(), 1, "the second particle lacks its keys");
    let particle = &effect.particles[0];
    assert_eq!(particle.timing.start_time, 0.5);
    assert_eq!(particle.emitter.cycle_length, 0.05, "default");
    assert_eq!(particle.emitter.emitting_velocity, TimeEventTable::constant(0.0), "default table");
    assert_eq!(particle.particle.gravity, TimeEventTable::constant(-5.0));
    assert_eq!(particle.particle.texture_files, ["d:/ymir work/effect/fire/spark.dds", "d:/ymir work/effect/x.dds"]);
    assert_eq!(particle.particle.color_at(0.5), [1.0, 0.5, 1.0, 0.5]);
    assert_eq!(effect.meshes[0].mesh_file, "d:/ymir work/effect/fire/ring.mde");
    assert_eq!(effect.meshes[0].elements[0].color_factor, [1.0; 4]);
    assert_eq!(effect.last_start_time(), 0.5);
    assert_eq!(EffectData::sound_script_path("d:/ymir work/effect/fire/fire.mse").as_deref(), Some("sound/effect/fire/fire.mss"));
    assert_eq!(EffectData::sound_script_path("season1/effect/a.mse"), None);
}

#[test]
fn broken_scripts_fail() {
    assert!(EffectData::parse(b"Group Mesh\n{\n", "").is_err());
    assert_eq!(EffectData::parse(b"BoundingSphereRadius 1\n", "").unwrap().bounding_sphere_radius, 1.0);
}
