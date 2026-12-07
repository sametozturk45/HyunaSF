//! Unit tests of `src/client/app/src/game/item_on_item.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::client_proto::ClientItemDetails;
use hyunasf_protocol::generated::constants::{ITEM_ARMOR, ITEM_WEAPON, USE_ADD_COSTUME_SHINE_PVP, USE_POTION};

use super::*;

fn item(vnum: u32, item_type: u32, sub_type: u32, flags: u32) -> ItemEntry {
    ItemEntry { vnum, details: ClientItemDetails { item_type: item_type as u8, sub_type: sub_type as u8, flags, ..ClientItemDetails::default() }, ..ItemEntry::default() }
}

#[test]
fn what_an_item_does_to_another_follows_from_its_kind() {
    let effect = |vnum: u32, item_type: u32, sub_type: u32| effect_on_items(&item(vnum, item_type, sub_type, 0));
    assert_eq!(effect(25040, ITEM_USE, USE_TUNING), EffectOnItems::Refines);
    assert_eq!(effect(28030, ITEM_METIN, 0), EffectOnItems::SetsStone);
    assert_eq!(effect(25100, ITEM_USE, USE_DETACHMENT), EffectOnItems::RemovesStones);
    for sub_type in [USE_CLEAN_SOCKET, USE_CHANGE_ATTRIBUTE, USE_ADD_ATTRIBUTE2, USE_PUT_INTO_BELT_SOCKET, USE_CHANGE_COSTUME_ATTR, USE_ADD_COSTUME_SHINE_PVP, USE_DELETE_ATTR_COSTUME] {
        assert_eq!(effect(1, ITEM_USE, sub_type), EffectOnItems::Applies, "sub type {sub_type}");
    }
    assert_eq!(effect(50001, ITEM_TREASURE_KEY, 0), EffectOnItems::Applies);
    assert_eq!(effect(LOOK_TRANSFER_VNUM, ITEM_USE, USE_POTION), EffectOnItems::Applies);
    assert_eq!(effect(71085, 0, 0), EffectOnItems::Applies);
    assert_eq!(effect_on_items(&item(9, ITEM_USE, USE_POTION, ITEM_FLAG_APPLICABLE)), EffectOnItems::Applies);
    // The sub type numbers mean something only for usable items.
    assert_eq!(effect(19, ITEM_WEAPON, USE_TUNING), EffectOnItems::None);
    assert_eq!(effect(11200, ITEM_ARMOR, USE_CHANGE_ATTRIBUTE), EffectOnItems::None);
    assert_eq!(effect(27001, ITEM_USE, USE_POTION), EffectOnItems::None);
}
