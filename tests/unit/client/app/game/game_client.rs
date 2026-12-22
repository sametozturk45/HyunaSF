//! Unit tests of `src/client/app/src/game/game_client.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn typed_text_skips_control_characters_and_respects_the_limit() {
    let mut field = String::from("ab");
    append_typed(&mut field, "c\r\td\u{8}", 5);
    assert_eq!(field, "abcd");
    append_typed(&mut field, "efgh", 5);
    assert_eq!(field, "abcde");
    // The limit counts characters, not bytes.
    let mut turkish = String::new();
    append_typed(&mut turkish, "şğıöü", 3);
    assert_eq!(turkish, "şğı");
}

#[test]
fn the_login_form_edits_the_focused_field() {
    let mut form = LoginForm::new(None);
    append_typed(form.focused_field().0, "hero", MAXIMUM_LOGIN_LENGTH);
    form.switch_field();
    append_typed(form.focused_field().0, "secret", MAXIMUM_PASSWORD_LENGTH);
    assert_eq!((form.login.as_str(), form.password.as_str()), ("hero", "secret"));
    form.switch_field();
    assert_eq!(form.focus, LoginField::Login);
}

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
