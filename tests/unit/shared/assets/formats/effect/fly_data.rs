//! Unit tests of `src/shared/assets/src/formats/effect/fly_data.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn a_firework_is_read() {
    let text = "SpreadingFlag 0\nInitialVelocity 500\nAngularVelocity 0 300 0\nBombRange 40\nBombEffect \"firecracker_1.mse\"\nRange 100000\nAcceleration 0 -800 0\nGroup AttachData\n{\n Type 1\n FlyType 2\n AttachFile \"firecracker_fly.mse\"\n TailFlag 1\n TailColor 1972240639d\n TailLength 1\n TailSize 2\n Period 0.4\n Amplitude 150\n}\nGroup AttachData\n{\n FlyType 1\n}\n";
    let fly = FlyData::parse(text.as_bytes(), "d:/ymir work/effect/etc/firecracker/firecracker_1.msf").unwrap();
    assert_eq!(fly.initial_velocity, 500.0);
    assert_eq!(fly.bomb_effect.as_deref(), Some("d:/ymir work/effect/etc/firecracker/firecracker_1.mse"));
    assert_eq!(fly.attachments.len(), 1, "the group without Type is skipped");
    let attachment = &fly.attachments[0];
    assert_eq!(attachment.tail.unwrap().color, 1_972_240_639);
    assert_eq!(attachment.period, 0.4);
    assert_eq!(fly.effect_files().count(), 2);
    assert!(FlyData::parse(b"InitialVelocity 1\n", "").is_err(), "Range is required");
}
