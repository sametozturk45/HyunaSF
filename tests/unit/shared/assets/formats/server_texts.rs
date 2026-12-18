//! Unit tests of `src/shared/assets/src/formats/server_texts.rs`; compiled into that module as its `tests` child.

use super::*;

fn texts() -> ServerTexts {
    let mut texts = ServerTexts::default();
    // "taşı" in windows-1254: ş is 0xFE, ı is 0xFD.
    texts.add_file(b"429\tZihin ta\xFE\xFDn\xFD takt\xFDn.\r\n24\t%s ald\xFDn, %d adet.\r\n\r\nno number\tx\r\n429\tsecond\r\n", CodePage::for_language_code("tr"));
    texts
}

#[test]
fn numbered_texts_are_written_out_and_unknown_numbers_stay() {
    let texts = texts();
    assert_eq!(texts.len(), 2);
    assert_eq!(texts.translate("[LS;429]"), "Zihin taşını taktın.");
    assert_eq!(texts.translate("Bilgi: [LS;429] [LS;7] son"), "Bilgi: Zihin taşını taktın. [LS;7] son");
    assert_eq!(texts.translate("[LS;24;Kılıç;3]"), "Kılıç aldın, 3 adet.");
    assert_eq!(texts.translate("hero : merhaba"), "hero : merhaba");
    assert_eq!(texts.translate("[LS;429"), "[LS;429", "a mark that never ends is no mark");
    assert_eq!(texts.translate("[LS;x] [LS;]"), "[LS;x] [LS;]");
}

#[test]
fn quest_texts_have_their_own_mark_and_marks_may_stand_inside_marks() {
    let mut texts = texts();
    texts.add_quest_file(b"1407\tD\xFCkkan\r\n38\tArena Sorumlusu\r\n", CodePage::for_language_code("tr"));
    assert_eq!((texts.len(), texts.quest_text_count()), (2, 2));
    // What a choice of a quest's talk looks like on the wire.
    assert_eq!(texts.translate("[QUESTION 1;[LC;1407]|2;[LC;9]|3;[LC;38] ]"), "[QUESTION 1;Dükkan|2;[LC;9]|3;Arena Sorumlusu ]");
    // The two tables do not share numbers.
    assert_eq!(texts.translate("[LS;1407] [LC;429]"), "[LS;1407] [LC;429]");
    // A field of a mark may be a mark of the same table: the inner one is written out first.
    assert_eq!(texts.translate("[LS;24;[LS;429];3]"), "Zihin taşını taktın. aldın, 3 adet.");
    // Brackets that are no mark of the table belong to the fields (a name the caller writes out beforehand).
    assert_eq!(texts.translate("[LS;24;[x];3]"), "[x] aldın, 3 adet.");
}

#[test]
fn marks_of_other_tables_are_replaced_by_what_the_caller_knows() {
    let item_name = |fields: &str| (mark_number(fields)? == 27_001).then(|| "Kırmızı İksir".to_owned());
    assert_eq!(replace_marks("Al: [IN;27001], [IN;5] ve [IN;27001].", "[IN;", &item_name), "Al: Kırmızı İksir, [IN;5] ve Kırmızı İksir.");
    assert_eq!(replace_marks("[IN;27001", "[IN;", &item_name), "[IN;27001");
    assert_eq!((mark_number(" 12 ;a"), mark_number("x")), (Some(12), None));
}
