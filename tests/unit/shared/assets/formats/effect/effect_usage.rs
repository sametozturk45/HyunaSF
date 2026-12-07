//! Unit tests of `src/shared/assets/src/formats/effect/effect_usage.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn usages_are_collected_from_every_source() {
    let mut index = EffectUsageIndex::with_client_tables();
    assert!(index.usages("D:\\Ymir Work\\effect\\etc\\dust\\dust.mse").iter().any(|usage| matches!(usage, EffectUsage::ClientTable { index_name: "EFFECT_DUST", .. })));
    let motion = MotionData::parse(b"MotionFileName \"a.gr2\"\nMotionDuration 1\nGroup MotionEventData\n{\nMotionEventDataCount 2\nGroup Event00\n{\nMotionEventType 10\nStartingTime 0.3\nEffectFileName \"d:/ymir work/effect/hit.mse\"\nEffectPosition 0 0 0\n}\nGroup Event01\n{\nMotionEventType 6\nStartingTime 0.4\nAttachingEnable 0\nAttachingBoneName \"\"\nFlyFileName \"d:/ymir work/arrow.msf\"\nFlyPosition 0 0 0\n}\n}\n").unwrap();
    index.add_motion("d:/ymir work/pc/a/attack.msa", &motion);
    assert!(matches!(index.usages("d:/ymir work/effect/hit.mse"), [EffectUsage::MotionEvent { on_target: true, .. }]));
    assert!(matches!(index.usages("d:/ymir work/arrow.msf"), [EffectUsage::MotionFly { .. }]));
    let fly = FlyData::parse(b"InitialVelocity 1\nRange 2\nBombEffect \"boom.mse\"\n", "d:/ymir work/arrow.msf").unwrap();
    index.add_fly("d:/ymir work/arrow.msf", &fly);
    assert!(matches!(index.usages("d:/ymir work/boom.mse"), [EffectUsage::FlyingObject { .. }]));
    let property = ObjectProperty::parse(b"YPRT\r\n7\r\npropertytype \"Effect\"\r\neffectfile \"d:/ymir work/fire.mse\"\r\n").unwrap();
    index.add_property(&property);
    assert_eq!(index.usages("d:/ymir work/fire.mse"), [EffectUsage::MapObject { property_crc: 7 }]);
    assert!(index.usages("nothing.mse").is_empty());
    assert!(index.len() > 200);
}
