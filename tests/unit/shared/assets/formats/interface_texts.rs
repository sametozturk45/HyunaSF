//! Unit tests of `src/shared/assets/src/formats/interface_texts.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn format_texts_take_their_arguments_in_order_and_keep_what_is_no_place() {
    let (twelve, fast) = (TextArgument::Integer(12), TextArgument::Text("Hızlı"));
    assert_eq!(format_text("Saldırı değeri %d - %d", &[twelve, TextArgument::Integer(18)]), "Saldırı değeri 12 - 18");
    assert_eq!(format_text("Max. HP +%%%d", &[twelve]), "Max. HP +%12");
    assert_eq!(format_text("Saldırı hızı %s", &[fast]), "Saldırı hızı Hızlı");
    assert_eq!(format_text("%10 hasar, %d kez, %d", &[TextArgument::Integer(-3)]), "%10 hasar, -3 kez, %d");
    assert_eq!(format_text("%", &[twelve]), "%");
    // Places for numbers with a point: as many digits after it as the place says.
    assert_eq!(format_text("Uzunluk: %.2fcm, kalan %.1f%%", &[TextArgument::Decimal(12.345), twelve]), "Uzunluk: 12.35cm, kalan 12.0%");
    assert_eq!(format_text("%.2f ve %.x", &[]), "%.2f ve %.x");
}

#[test]
fn texts_are_read_by_key_and_the_first_file_keeps_a_shared_key() {
    let mut texts = InterfaceTexts::default();
    // "Kapalı" in windows-1254: the dotless i is 0xFD.
    texts.add_file(b"INVENTORY_TITLE\tEnvanter\r\nSTATE\tKapal\xFD\r\n\r\nNO_TEXT\r\n", CodePage::for_language_code("tr"));
    texts.add_file(b"INVENTORY_TITLE\tSomething else\nUI_CLOSE\tKapat\tSA\n", CodePage::for_language_code("tr"));
    assert_eq!((texts.get("INVENTORY_TITLE"), texts.get("STATE"), texts.get("UI_CLOSE")), (Some("Envanter"), Some("Kapalı"), Some("Kapat")));
    assert_eq!((texts.get("NO_TEXT"), texts.len()), (None, 3));
}
