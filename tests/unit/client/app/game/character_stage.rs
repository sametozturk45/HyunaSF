//! Unit tests of `src/client/app/src/game/character_stage.rs`; compiled into that module as its `tests` child.

use glam::Vec2;

use super::*;

fn clothes() -> CharacterClothes {
    CharacterClothes { body: 11299, hair: 5, sash: 86111, costume_body: 0, costume_hair: 0, costume_weapon: 0 }
}

#[test]
fn a_costume_comes_before_what_it_hides() {
    assert_eq!(staged_parts(&clothes(), |_| None), [11299, 0, 0, 5, 86111]);
    let dressed = CharacterClothes { costume_body: 41001, costume_weapon: 40101, ..clothes() };
    assert_eq!(staged_parts(&dressed, |_| None), [41001, 40101, 0, 5, 86111]);
}

#[test]
fn a_hair_costume_that_is_in_no_table_leaves_the_plain_hair() {
    let dressed = CharacterClothes { costume_hair: 45001, ..clothes() };
    assert_eq!(staged_parts(&dressed, |_| None)[3], 5);
}

#[test]
fn the_whole_character_is_in_the_picture_and_stands_in_its_middle() {
    let viewport = Vec2::new(600.0, 1000.0);
    let camera = stage_camera(0.6);
    let feet = camera.project_to_screen(Vec3::ZERO, viewport).unwrap();
    let head = camera.project_to_screen(Vec3::Z * 200.0, viewport).unwrap();
    assert!((feet.x - 300.0).abs() < 1.0 && (head.x - 300.0).abs() < 1.0);
    assert!(head.y > 0.0 && head.y < 200.0 && feet.y > 800.0 && feet.y < 1000.0, "{head} {feet}");
    // The character looks along -Y, toward whoever looks at it.
    assert!(camera.pose.eye.y < -1000.0);
}

#[test]
fn setting_out_is_no_other_look() {
    let waiting = StagedCharacter { race: 2, clothes: clothes(), is_setting_out: false };
    let setting_out = StagedCharacter { is_setting_out: true, ..waiting.clone() };
    assert!(waiting.looks_like(&setting_out));
    assert!(!waiting.looks_like(&StagedCharacter { race: 6, ..waiting.clone() }));
}

#[test]
fn the_picture_has_the_pixels_of_its_part() {
    let size = CharacterStage::picture_size([200.5, 0.0], 2.0);
    assert_eq!((size.width, size.height), (401, 1));
}
