//! Unit tests of `src/db/src/money_log.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn sums_per_type_and_vnum_then_resets() {
    let log = MoneyLogAggregator::default();
    log.add(1, 100, 50);
    log.add(1, 100, -20);
    log.add(2, 5, 7);
    log.add(200, 1, 1); // unknown type
    let packets = log.drain();
    assert_eq!(packets, vec![MoneyLog { kind: 1, vnum: 100, gold: 30 }, MoneyLog { kind: 2, vnum: 5, gold: 7 }]);
    assert!(log.drain().is_empty());
}
