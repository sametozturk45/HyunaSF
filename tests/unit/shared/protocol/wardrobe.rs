//! Unit tests of `src/shared/protocol/src/wardrobe.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn the_messages_survive_the_way() {
    let looks = vec![ChosenLook { slot: LookSlot::Body, vnum: 41_003 }, ChosenLook { slot: LookSlot::TwoHanded, vnum: 40_102 }];
    let preset = LookPreset { number: 3, name: "Kış şöleni".into(), looks: looks.clone() };
    for request in [
        WardrobeRequest::Break { player_id: 900, item_id: 77, vnum: 41_003 },
        WardrobeRequest::KeepLooks { player_id: 900, looks: looks.clone() },
        WardrobeRequest::KeepPreset { player_id: 900, preset: preset.clone() },
        WardrobeRequest::DeletePreset { player_id: 900, number: 3 },
        WardrobeRequest::Empty { player_id: 900 },
    ] {
        assert_eq!(WardrobeRequest::from_message_bytes(&request.to_message_bytes()), Ok(request));
    }
    let wardrobe = StoredWardrobe { collected: vec![40_102, 41_003], looks, presets: vec![preset] };
    let refused = [BreakRefusal::Owned, BreakRefusal::Gone, BreakRefusal::Failed].map(|refusal| WardrobeAnswer::NotBroken { item_id: 77, refusal });
    for answer in refused.into_iter().chain([WardrobeAnswer::Delivered { wardrobe }, WardrobeAnswer::Broken { item_id: 77, vnum: 41_003 }]) {
        assert_eq!(WardrobeAnswer::from_message_bytes(&answer.to_message_bytes()), Ok(answer));
    }
}

/// The numbers are in the database of every player: a changed one would turn a hairdo into a mount.
#[test]
fn the_stored_numbers_of_the_slots_never_change() {
    let numbers: Vec<u8> = LookSlot::ALL.into_iter().map(LookSlot::number).collect();
    assert_eq!(numbers, (1..=12).collect::<Vec<u8>>());
    assert_eq!((LookSlot::Body.number(), LookSlot::Pet.number(), LookSlot::Sword.number(), LookSlot::Claw.number()), (1, 5, 6, 12));
    assert_eq!(LookSlot::from_number(9), Some(LookSlot::TwoHanded));
    assert_eq!((LookSlot::from_number(0), LookSlot::from_number(13)), (None, None));
}
