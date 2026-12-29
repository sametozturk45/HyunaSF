//! Unit tests of `src/shared/protocol/src/game_events.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::generated::headers::game_to_db;
use crate::message_codec::MessageCodec;

/// Every number from 1 on until the first one that is no event.
fn all_kinds() -> Vec<GameEventKind> {
    (1..=u8::MAX).map_while(|number| GameEventKind::from_message_bytes(&[number]).ok()).collect()
}

#[test]
fn every_event_has_a_code_of_its_own_in_the_form_the_database_accepts() {
    let kinds = all_kinds();
    assert_eq!(kinds.len(), 24);
    let codes: std::collections::HashSet<&str> = kinds.iter().map(|kind| kind.code()).collect();
    assert_eq!(codes.len(), kinds.len());
    // `ck_game_event_event_type`: a capital letter, then capitals, digits and underscores; the column has 32 characters.
    assert!(codes.iter().all(|code| code.len() <= 32 && code.starts_with(|first: char| first.is_ascii_uppercase()) && code.chars().all(|letter| letter.is_ascii_uppercase() || letter.is_ascii_digit() || letter == '_')));
}

/// The database document lists the codes; a code that is not there would be a row nobody can explain.
#[test]
fn every_code_is_described_in_the_document_of_the_database() {
    let document = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../db/scripts/mariadb/KURULUM.md")).unwrap();
    for kind in all_kinds() {
        assert!(document.contains(&format!("`{}`", kind.code())), "{} is missing", kind.code());
    }
}

#[test]
fn records_come_back_as_they_were_sent() {
    let subject = EventSubject { account_id: 5, character_id: 900, character_name: "Işık".into(), character_level: 12, ip_address: "192.0.2.7".into(), map_index: 1, x: 100, y: -5 };
    let event = GameEvent { happened_at_ms: 1_766_000_000_123, kind: GameEventKind::NpcShopBuy, operation_id: Some(1 << 40), subject: subject.clone(), item: Some(EventItem { id: Some(7), vnum: 27001, count: 3 }), gold_change: Some(-300), cheque_change: None, counterpart: Some(EventCounterpart { character_id: 901, name: "Ayşe".into() }), counterpart_vnum: Some(9003), detail: None };
    let chat = ChatRecord { happened_at_ms: 1, kind: ChatRecordKind::Talk, subject, message: "selam".into() };
    let records = vec![LogRecord::Event { event }, LogRecord::Chat { chat }];
    assert_eq!(Vec::<LogRecord>::from_message_bytes(&records.to_message_bytes()), Ok(records));
}

#[test]
fn the_headers_are_free_in_the_original_list() {
    let generated = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/generated/headers.rs"));
    let list = generated.split("pub mod game_to_db").nth(1).unwrap().split("pub mod").next().unwrap();
    assert!(list.contains(&format!("= {};", game_to_db::PLAYER_SAVE)), "the right list is read");
    for header in [headers::GAME_TO_DB_LOG, headers::GAME_TO_DB_PRESENCE, headers::GAME_TO_DB_CORE_NAME] {
        assert!(!list.contains(&format!("= {header};")), "{header} is taken");
    }
}
