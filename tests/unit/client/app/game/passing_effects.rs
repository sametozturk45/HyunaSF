//! Unit tests of `src/client/app/src/game/passing_effects.rs`; compiled into that module as its `tests` child.

use hyunasf_protocol::battle_codes::{DAMAGE_FLAG_NORMAL, DAMAGE_FLAG_PENETRATE};

use super::*;

#[test]
fn only_a_critical_hit_that_landed_shows_the_word_above_the_head() {
    let shown = EffectRequest::of_damage(7, DAMAGE_FLAG_NORMAL | DAMAGE_FLAG_CRITICAL).expect("a critical hit shows an effect");
    assert_eq!((shown.actor_vid, shown.place), (7, EffectPlace::AboveHead));
    assert!(shown.client_effect.effect_file.ends_with("damagevalue/critical.mse"));
    assert_eq!(EffectRequest::of_damage(7, DAMAGE_FLAG_NORMAL), None);
    assert_eq!(EffectRequest::of_damage(7, DAMAGE_FLAG_PENETRATE), None, "a penetrating hit has only its effect on the body");
    assert_eq!(EffectRequest::of_damage(7, DAMAGE_FLAG_CRITICAL | DAMAGE_FLAG_DODGE), None);
    assert_eq!(EffectRequest::of_damage(7, DAMAGE_FLAG_CRITICAL | DAMAGE_FLAG_BLOCK), None);
}

#[test]
fn every_special_effect_is_in_the_effect_table_and_hangs_on_the_actor() {
    let file_of = |kind| {
        let request = EffectRequest::of_special_effect(9, kind).unwrap_or_else(|| panic!("{kind:?} is not in the table"));
        assert_eq!((request.actor_vid, request.place), (9, EffectPlace::OnActor));
        (request.client_effect.attach_bone, request.client_effect.effect_file.rsplit('/').next().unwrap())
    };
    assert_eq!(file_of(SpecialEffectKind::CriticalHit), ("Bip01 R Hand", "critical.mse"));
    assert_eq!(file_of(SpecialEffectKind::PenetratingHit), ("Bip01", "gwantong.mse"));
    assert_eq!(file_of(SpecialEffectKind::HitPointsUp), ("", "drugup_red.mse"));
    assert_eq!(file_of(SpecialEffectKind::SpellPointsUp), ("", "drugup_blue.mse"));
    assert_eq!(file_of(SpecialEffectKind::SpeedUp), ("", "drugup_green.mse"));
    assert_eq!(file_of(SpecialEffectKind::DexterityUp), ("", "drugup_purple.mse"));
    assert_eq!(file_of(SpecialEffectKind::AutomaticHitPointsUp), ("", "autodrugup_red.mse"));
    assert_eq!(file_of(SpecialEffectKind::AutomaticSpellPointsUp), ("", "autodrugup_blue.mse"));
}
