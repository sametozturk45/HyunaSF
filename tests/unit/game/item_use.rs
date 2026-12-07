//! Unit tests of `src/game/src/item_use.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn potions_have_a_handler_and_other_kinds_do_not_yet() {
    let registry = ItemUseRegistry::standard();
    let potion = ItemTable { kind: ITEM_USE as u8, sub_type: USE_POTION as u8, ..ItemTable::default() };
    let book = ItemTable { kind: ITEM_USE as u8, sub_type: 99, ..ItemTable::default() };
    assert!(registry.handler_for(&potion).is_some());
    assert!(registry.handler_for(&book).is_none());
}
