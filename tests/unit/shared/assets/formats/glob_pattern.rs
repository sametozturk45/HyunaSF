//! Unit tests of `src/shared/assets/src/formats/glob_pattern.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn patterns() {
    assert!(glob_matches("*.gr2", "d:/ymir work/item/sword.GR2"));
    assert!(glob_matches("icon/item/*", "icon/item/00010.tga"));
    assert!(glob_matches("icon/item/0001?.tga", "icon/item/00010.tga"));
    assert!(glob_matches("*item*sword*", "d:/ymir work/item/weapon/sword_01.gr2"));
    assert!(glob_matches("", ""));
    assert!(glob_matches("***", "anything"));
    assert!(!glob_matches("*.gr2", "sword.tga"));
    assert!(!glob_matches("icon", "icon/item"));
    assert!(!glob_matches("a?c", "ac"));
}
