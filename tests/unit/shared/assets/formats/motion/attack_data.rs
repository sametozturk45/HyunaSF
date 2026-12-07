//! Unit tests of `src/shared/assets/src/formats/motion/attack_data.rs`; compiled into that module as its `tests` child.

use super::*;

fn group(text: &str) -> TokenGroup {
    TokenGroup::parse(text.as_bytes()).unwrap()
}

#[test]
fn hit_windows_come_from_numbered_or_inline_groups() {
    let numbered = group("AttackType 0\nHittingType 2\nStiffenTime 0.1\nInvisibleTime 0\nExternalForce 3\nMotionType 2\nHitDataCount 1\nGroup HitData00\n{\nAttackingStartTime 0.2\nAttackingEndTime 0.4\nAttackingBone \"Bip01 R Hand\"\nWeaponLength 32\nList HitPosition\n{\n0.3 1 2 3 4 5 6\n0.2 0 0 0 1 1 1\n0.3 9 9 9 9 9 9\n0.4 1\n}\n}\n");
    let attack = MotionAttackData::read(&numbered, "test").unwrap();
    assert_eq!(attack.attack.hitting_type, 2);
    assert_eq!(attack.attack.hit_limit_count, 0);
    assert_eq!(attack.motion_type, 2);
    assert_eq!(attack.hits.len(), 1);
    let hit = &attack.hits[0];
    assert_eq!(hit.bone_name, "Bip01 R Hand");
    assert_eq!(hit.positions.len(), 2, "sorted, duplicate time replaced, incomplete row dropped");
    assert_eq!(hit.positions[0].time, 0.2);
    assert_eq!(hit.positions[1].position, [9.0, 9.0, 9.0]);

    let inline = group("HittingType 1\nStiffenTime 0\nInvisibleTime 0\nExternalForce 0\nAttackingType 1\nAttackingStartTime 0.1\nAttackingEndTime 0.2\n");
    let attack = MotionAttackData::read(&inline, "test").unwrap();
    assert_eq!(attack.motion_type, 1, "AttackingType stands in for MotionType");
    assert_eq!(attack.hits[0].weapon_length, 0.0);
    assert!(MotionAttackData::read(&group("HittingType 1\n"), "test").is_err());
}

#[test]
fn attaching_data_reads_every_kind() {
    let text = "AttachingDataCount 3\nGroup AttachingData00\n{\nAttachingDataType 1\nisAttaching 0\nAttachingModelIndex 0\nAttachingBoneName \"\"\nCollisionType 0\nSphereDataCount 1\nGroup SphereData00\n{\nRadius 50\nPosition 0 0 80\n}\n}\nGroup AttachingData01\n{\nAttachingDataType 2\nisAttaching 1\nAttachingModelIndex 0\nAttachingBoneName \"Bip01 Head\"\nEffectScriptName \"fire.mse\"\n}\nGroup AttachingData02\n{\nAttachingDataType 7\nisAttaching 0\nAttachingModelIndex 2\nAttachingBoneName \"x\"\n}\n";
    let attached = AttachingData::read_all(&group(text), "test").unwrap();
    assert_eq!(attached.len(), 3);
    assert_eq!(attached[0].thing, AttachedThing::Collision(CollisionData { collision_type: 0, spheres: vec![CollisionSphere { radius: 50.0, position: [0.0, 0.0, 80.0] }] }));
    assert_eq!(attached[1].thing, AttachedThing::Effect { effect_file: "fire.mse".to_owned(), position: [0.0; 3], rotation: [0.0; 3] });
    assert!(attached[1].is_attaching);
    assert_eq!(attached[2].thing, AttachedThing::Nothing { attaching_type: 7 });
    assert!(AttachingData::read_all(&group("AttachingDataCount 1\n"), "test").is_err());
}
