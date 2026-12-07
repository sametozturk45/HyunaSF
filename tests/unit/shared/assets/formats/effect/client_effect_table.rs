//! Unit tests of `src/shared/assets/src/formats/effect/client_effect_table.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn the_tables_hold_the_basic_effects() {
    assert_eq!(CLIENT_EFFECTS[0], ClientEffect { index_name: "EFFECT_DUST", attach_bone: "", effect_file: "d:/ymir work/effect/etc/dust/dust.mse" });
    assert!(CLIENT_EFFECTS.iter().any(|effect| effect.index_name == "EFFECT_HIT"));
    assert!(CLIENT_EFFECTS.iter().chain(&EMOTICON_EFFECTS).all(|effect| effect.effect_file.to_ascii_lowercase().ends_with(".mse")));
    assert!(CLIENT_FLY_EFFECTS.iter().all(|fly| fly.fly_file.ends_with(".msf")));
    assert_eq!(EMOTICON_EFFECTS[0].index_name, "EFFECT_EMOTICON + 0");
}
