//! Unit tests of `src/shared/assets/src/formats/code_page.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn every_client_language_has_its_code_page() {
    let expected = [("ae", CodePage::Windows1256), ("br", CodePage::Windows1252), ("cz", CodePage::Windows1250), ("de", CodePage::Windows1252), ("dk", CodePage::Windows1252), ("en", CodePage::Windows1252), ("es", CodePage::Windows1252), ("fr", CodePage::Windows1252), ("gr", CodePage::Windows1253), ("hu", CodePage::Windows1250), ("it", CodePage::Windows1252), ("nl", CodePage::Windows1252), ("pl", CodePage::Windows1250), ("pt", CodePage::Windows1252), ("ro", CodePage::Windows1250), ("ru", CodePage::Windows1251), ("tr", CodePage::Windows1254)];
    for (language_code, code_page) in expected {
        assert_eq!(CodePage::for_language_code(language_code), code_page, "{language_code}");
    }
    assert_eq!(CodePage::for_language_code("TR"), CodePage::Windows1254);
    assert_eq!(CodePage::for_language_code("xx"), CodePage::Windows1252);
}

/// Names taken byte for byte from the client's tables.
#[test]
fn real_names_decode_in_every_code_page() {
    assert_eq!(CodePage::Windows1254.decode(b"K\xFDl\xFD\xE7+9"), "Kılıç+9");
    assert_eq!(CodePage::Windows1254.decode(b"K\xFDrm\xFDz\xFD \xDDksir(K)"), "Kırmızı İksir(K)");
    assert_eq!(CodePage::Windows1254.decode(b"\xDE\xFE\xD0\xF0\xDD\xFD\xD6\xF6\xDC\xFC\xC7\xE7"), "ŞşĞğİıÖöÜüÇç");
    assert_eq!(CodePage::Windows1251.decode(b"\xCC\xE5\xF7+9"), "Меч+9");
    assert_eq!(CodePage::Windows1253.decode(b"\xD3\xF0\xE1\xE8\xDF+9"), "Σπαθί+9");
    assert_eq!(CodePage::Windows1250.decode(b"Me\xE8+9"), "Meč+9");
    assert_eq!(CodePage::Windows1250.decode(b"Ksi\xEAga Umiej\xEAtno\x9Cci"), "Księga Umiejętności");
    assert_eq!(CodePage::Windows1250.decode(b"Megb\xFBv\xF6l\xF5 t\xE1rgy"), "Megbűvölő tárgy");
    assert_eq!(CodePage::Windows1250.decode(b"Vr\xE3je\xBAte Obiectul"), "Vrăjeşte Obiectul");
    assert_eq!(CodePage::Windows1256.decode(b"\xD3\xED\xDD+9"), "سيف+9");
    assert_eq!(CodePage::Windows1252.decode(b"\xC9p\xE9e+9"), "Épée+9");
    assert_eq!(CodePage::Windows1252.decode(b"Sv\xE6rd +9"), "Sværd +9");
    assert_eq!(CodePage::Windows1252.decode(b"Po\xE7\xE3o Vermelha"), "Poção Vermelha");
}

#[test]
fn ascii_is_the_same_in_every_code_page_and_labels_are_distinct() {
    let ascii: Vec<u8> = (0x20..0x7f).collect();
    let mut labels = Vec::new();
    for code_page in CodePage::ALL {
        assert_eq!(code_page.decode(&ascii).as_bytes(), ascii);
        labels.push(code_page.label());
    }
    labels.sort_unstable();
    labels.dedup();
    assert_eq!(labels.len(), CodePage::ALL.len());
}

#[test]
fn undefined_bytes_never_fail() {
    for code_page in CodePage::ALL {
        let every_byte: Vec<u8> = (0..=255).collect();
        assert_eq!(code_page.decode(&every_byte).chars().count(), 256, "{}", code_page.label());
    }
}

#[test]
fn code_page_text_is_not_mistaken_for_utf8() {
    let names: [&[u8]; 4] = [b"K\xFDl\xFD\xE7+9", b"Dolunay K\xFDl\xFDc\xFD+9", b"Sword", b"\xDDksir"];
    assert_eq!(TextEncoding::detect(names, CodePage::Windows1254), TextEncoding::CodePage(CodePage::Windows1254));
    // Pure ASCII says nothing: the language's code page stays.
    assert_eq!(TextEncoding::detect([&b"Sword"[..], b"Bow"], CodePage::Windows1251), TextEncoding::CodePage(CodePage::Windows1251));
    assert_eq!(TextEncoding::detect(std::iter::empty(), CodePage::Windows1252), TextEncoding::CodePage(CodePage::Windows1252));
}

#[test]
fn utf8_text_is_detected() {
    let names: Vec<&[u8]> = vec!["Kılıç+9".as_bytes(), "Dolunay Kılıcı+9".as_bytes(), "Sword".as_bytes(), "İksir".as_bytes(), "Şeftali Çiçeği".as_bytes()];
    assert_eq!(TextEncoding::detect(names.clone(), CodePage::Windows1254), TextEncoding::Utf8);
    // One name cut in the middle of a character does not change the verdict.
    let mut with_cut_name = names;
    with_cut_name.push(&"Kılıç".as_bytes()[..2]);
    assert_eq!(TextEncoding::detect(with_cut_name, CodePage::Windows1254), TextEncoding::Utf8);

    assert_eq!(TextEncoding::detect_in_lines("19\tKılıç\r\n20\tÇiçek\r\n".as_bytes(), CodePage::Windows1254), TextEncoding::Utf8);
    assert_eq!(TextEncoding::detect_in_lines(b"\xEF\xBB\xBF19\tSword\n", CodePage::Windows1252), TextEncoding::Utf8);
    assert_eq!(TextEncoding::detect_in_lines(b"19\tK\xFDl\xFD\xE7\r\n", CodePage::Windows1254), TextEncoding::CodePage(CodePage::Windows1254));
}

#[test]
fn decoding_follows_the_encoding() {
    assert_eq!(TextEncoding::Utf8.decode(b"\xEF\xBB\xBFK\xC4\xB1l\xC4\xB1\xC3\xA7"), "Kılıç");
    assert_eq!(TextEncoding::Utf8.decode(b"a\xFFb"), "a\u{fffd}b");
    assert_eq!(TextEncoding::CodePage(CodePage::Windows1254).decode(b"K\xFDl\xFD\xE7"), "Kılıç");
    assert_eq!((TextEncoding::Utf8.label(), TextEncoding::CodePage(CodePage::Windows1256).label()), ("utf-8", "windows-1256"));
}

#[test]
fn typed_text_is_encoded_and_reads_the_same_again() {
    assert_eq!(CodePage::Windows1254.encode("Kılıç ğüşöİ"), b"K\xFDl\xFD\xE7 \xF0\xFC\xFE\xF6\xDD");
    let text = "Şu an 'yan' kanaldayım: 5€";
    assert_eq!(CodePage::Windows1254.decode(&CodePage::Windows1254.encode(text)), text);
    assert_eq!(CodePage::Windows1254.encode(""), b"");
}

#[test]
fn a_letter_the_code_page_lacks_becomes_a_question_mark() {
    assert_eq!(CodePage::Windows1254.encode("a漢b🙂c"), b"a?b?c");
    assert_eq!(CodePage::Windows1254.encode("Ж"), b"?");
}
