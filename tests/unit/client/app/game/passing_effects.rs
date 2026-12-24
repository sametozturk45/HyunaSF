//! Unit tests of `src/client/app/src/game/passing_effects.rs`; compiled into that module as its `tests` child.

use hyunasf_protocol::battle_codes::{DAMAGE_FLAG_NORMAL, DAMAGE_FLAG_PENETRATE};

use super::*;

#[test]
fn only_a_critical_hit_that_landed_shows_the_word_above_the_head() {
    let shown = EffectRequest::of_damage(7, DAMAGE_FLAG_NORMAL | DAMAGE_FLAG_CRITICAL).expect("a critical hit shows an effect");
    assert_eq!((shown.actor_vid, shown.place), (7, EffectPlace::AboveHead));
    assert!(shown.effect_file.ends_with("damagevalue/critical.mse"));
    assert_eq!(EffectRequest::of_damage(7, DAMAGE_FLAG_NORMAL), None);
    assert_eq!(EffectRequest::of_damage(7, DAMAGE_FLAG_PENETRATE), None, "a penetrating hit has only its effect on the body");
    assert_eq!(EffectRequest::of_damage(7, DAMAGE_FLAG_CRITICAL | DAMAGE_FLAG_DODGE), None);
    assert_eq!(EffectRequest::of_damage(7, DAMAGE_FLAG_CRITICAL | DAMAGE_FLAG_BLOCK), None);
}

#[test]
fn every_special_effect_is_in_the_effect_table_and_hangs_on_the_actor() {
    let file_of = |kind| {
        let request = EffectRequest::of_special_effect(9, kind).unwrap_or_else(|| panic!("{kind:?} is not in the table"));
        assert_eq!(request.actor_vid, 9);
        let EffectPlace::OnActor { bone_name } = request.place else { panic!("{kind:?} does not hang on the actor") };
        (bone_name, request.effect_file.rsplit('/').next().unwrap().to_owned())
    };
    assert_eq!(file_of(SpecialEffectKind::CriticalHit), ("Bip01 R Hand", "critical.mse".to_owned()));
    assert_eq!(file_of(SpecialEffectKind::PenetratingHit), ("Bip01", "gwantong.mse".to_owned()));
    assert_eq!(file_of(SpecialEffectKind::HitPointsUp), ("", "drugup_red.mse".to_owned()));
    assert_eq!(file_of(SpecialEffectKind::SpellPointsUp), ("", "drugup_blue.mse".to_owned()));
    assert_eq!(file_of(SpecialEffectKind::SpeedUp), ("", "drugup_green.mse".to_owned()));
    assert_eq!(file_of(SpecialEffectKind::DexterityUp), ("", "drugup_purple.mse".to_owned()));
    assert_eq!(file_of(SpecialEffectKind::AutomaticHitPointsUp), ("", "autodrugup_red.mse".to_owned()));
    assert_eq!(file_of(SpecialEffectKind::AutomaticSpellPointsUp), ("", "autodrugup_blue.mse".to_owned()));
}

#[test]
fn an_effect_file_the_server_names_plays_at_the_feet_of_the_actor() {
    let shown = EffectRequest::of_effect_file(9, "D:\\ymir work\\effect\\etc\\appear_die\\npc2_appear.mse").expect("the packet names a file");
    assert_eq!((shown.actor_vid, shown.place), (9, EffectPlace::OnActor { bone_name: "" }));
    assert_eq!(&*shown.effect_file, "d:/ymir work/effect/etc/appear_die/npc2_appear.mse", "as the packs keep the path");
    assert_eq!(EffectRequest::of_effect_file(9, ""), None);
}
