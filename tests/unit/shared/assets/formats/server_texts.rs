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
