//! Unit tests of `src/game/src/auto_recovery.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn the_elixir_vnums_know_their_pool() {
    assert_eq!(auto_recovery_item(72723), Some(AutoRecoveryItem { kind: AutoRecoveryKind::HitPoints, special: false }));
    assert_eq!(auto_recovery_item(72730), Some(AutoRecoveryItem { kind: AutoRecoveryKind::SpellPoints, special: true }));
    assert_eq!(auto_recovery_item(39040).map(|item| item.kind), Some(AutoRecoveryKind::SpellPoints));
    assert_eq!(auto_recovery_item(27001), None);
}

#[test]
fn a_refill_takes_what_is_missing_until_the_store_is_empty() {
    assert_eq!(refill(0, 1_000, 300), Some(Refill { amount: 300, used_after: 300, used_up: false }));
    assert_eq!(refill(900, 1_000, 300), Some(Refill { amount: 100, used_after: 1_000, used_up: true }), "only 100 are left");
    assert_eq!(refill(0, 1_000, 0), None, "nothing is missing");
}
