//! Unit tests of `src/client/app/src/game/game_client.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn the_special_inventory_opens_with_k_and_no_other_key_of_the_game_is_k() {
    // The user's choice (2026-12-18): `K`, where the old client had `J`.
    assert_eq!(SPECIAL_INVENTORY_KEY, KeyCode::KeyK);
    let single_keys = [PICK_UP_KEY, CAMERA_TURN_LEFT_KEY, CAMERA_TURN_RIGHT_KEY, INVENTORY_KEY, CHARACTER_KEY, AREA_MAP_KEY, NEXT_THEME_KEY, KeyCode::KeyR, KeyCode::KeyT];
    let key_groups = [MOVE_FORWARD_KEYS, MOVE_BACKWARD_KEYS, MOVE_RIGHT_KEYS, MOVE_LEFT_KEYS, CONTROL_KEYS, SPLIT_KEYS];
    let other_keys = single_keys.into_iter().chain(key_groups.into_iter().flatten()).chain(QUICK_SLOT_KEYS).chain(QUICK_SLOT_PAGE_KEYS);
    assert!(other_keys.into_iter().all(|key| key != SPECIAL_INVENTORY_KEY && key != KeyCode::KeyJ), "K is the special inventory's alone, J is free");
}

#[test]
fn control_and_g_is_the_old_clients_way_onto_a_mount() {
    assert_eq!((RIDE_KEY, RIDE_COMMAND), (KeyCode::KeyG, "/ride"));
}
