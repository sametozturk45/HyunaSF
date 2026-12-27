//! Unit tests of `src/client/app/src/game/condition_effects.rs`; compiled into that module as its `tests` child.

use super::*;

fn files(bits: &[u32], is_moving: bool, holds_two_handed: bool) -> Vec<&'static str> {
    effects_of_conditions(|bit| bits.contains(&bit), is_moving, holds_two_handed).map(|effect| effect.effect_file.rsplit('/').next().unwrap()).collect()
}

#[test]
fn every_condition_has_its_effect_in_the_client_table() {
    for ConditionEffect(affect_bit, name, _) in &CONDITION_EFFECTS {
        assert!(CLIENT_EFFECTS.iter().any(|effect| effect.index_name == *name), "{affect_bit}: {name}");
    }
}

#[test]
fn a_switched_on_skill_shows_its_aura_and_nobody_else_shows_anything() {
    assert_eq!(files(&[19], false, false), ["gwigeom_loop.mse"]);
    assert_eq!(files(&[affect_bit::GAME_MASTER, 21], false, false), ["gm.mse", "jumagap_loop.mse"]);
    assert!(files(&[], true, true).is_empty());
}

#[test]
fn quick_feet_show_only_on_the_way() {
    assert!(files(&[17, 24], false, false).is_empty());
    assert_eq!(files(&[17, 24], true, false), ["gyeonggong_loop.mse", "10kwaesok_loop.mse"]);
}

#[test]
fn the_aura_of_the_sword_has_the_shape_of_the_weapon() {
    assert_eq!(files(&[15], false, false), ["geom_sword_loop.mse"]);
    assert_eq!(files(&[15], false, true), ["geom_spear_loop.mse"]);
}
