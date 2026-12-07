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
