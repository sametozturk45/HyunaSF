//! Unit tests of `src/shared/protocol/src/management.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::message_codec::MessageCodec;

fn gift() -> ItemGift {
    ItemGift { vnum: 189, count: 1, bonuses: Some(vec![ItemBonus { kind: 72, value: -5 }]), stones: vec![28430] }
}

fn edit(count: Option<u32>, bonuses: Option<Vec<ItemBonus>>, stones: Option<Vec<u32>>) -> ManagementRequest {
    ManagementRequest::EditItem { player_id: 7, item_id: 5, count, bonuses, stones }
}

const MISSIONS: [BiologistMission; 2] = [BiologistMission { number: 0, item_count: 10 }, BiologistMission { number: 1, item_count: 15 }];
const UNDERWAY: BiologistProgress = BiologistProgress { mission: 0, collected: 4, ready_at: 500 };

fn give(gift: ItemGift) -> ManagementRequest {
    ManagementRequest::GiveItem { player_id: 7, gift }
}

#[test]
fn requests_and_answers_come_back_as_they_were_sent() {
    let requests = [
        ManagementRequest::ListCharacters,
        give(gift()),
        ManagementRequest::RemoveItem { player_id: 7, item_id: 4_280_000_001 },
        ManagementRequest::SetMoney { player_id: 7, gold: Some(0), cheque: None },
        ManagementRequest::Kick { player_id: 7 },
        ManagementRequest::Announce { text: "Bakım 10 dakika sonra".into() },
        edit(Some(5), Some(vec![ItemBonus { kind: 1, value: 2000 }]), Some(vec![0, 28430])),
        ManagementRequest::SetBiologist { player_id: 7, mission: Some(3), collected: None, end_wait: true },
    ];
    for request in requests {
        assert_eq!(ManagementRequest::from_message_bytes(&request.to_message_bytes()), Ok(request));
    }
    let row = PlayerItem { id: 5, vnum: 189, count: 1, ..PlayerItem::default() };
    let order = CoreOrder::PrepareGift { player_id: 7, items: vec![Packed(row.clone())], gift: gift() };
    assert_eq!(CoreOrder::from_message_bytes(&order.to_message_bytes()), Ok(order));
    let orders = [
        CoreOrder::PrepareEdit { item: Packed(row.clone()), edit: ItemEdit { count: Some(2), ..ItemEdit::default() } },
        CoreOrder::ToCharacter { player_id: 7, order: CharacterOrder::SetBiologist { change: BiologistChange { mission: Some(1), ..BiologistChange::default() }, missions: MISSIONS.to_vec() } },
    ];
    for order in orders {
        assert_eq!(CoreOrder::from_message_bytes(&order.to_message_bytes()), Ok(order));
    }
    let response = ManagementResponse::ItemEdited { before: ItemState::from(&row), item: ItemState::from(&row), in_game: true };
    assert_eq!(ManagementResponse::from_message_bytes(&response.to_message_bytes()), Ok(response));
    let response = ManagementResponse::BiologistSet { before: UNDERWAY, progress: UNDERWAY, in_game: false };
    assert_eq!(ManagementResponse::from_message_bytes(&response.to_message_bytes()), Ok(response));
    let answer = CoreAnswer::GiftPrepared { item: HandledItem { item_id: 5, vnum: 189, count: 1 }, row: Packed(row) };
    assert_eq!(CoreAnswer::from_message_bytes(&answer.to_message_bytes()), Ok(answer));
}

#[test]
fn a_gift_stays_within_what_an_item_can_hold() {
    assert_eq!(give(gift()).check(), Ok(()));
    assert_eq!(give(ItemGift { count: MAXIMUM_GIFT_COUNT, ..gift() }).check(), Ok(()));
    for count in [0, MAXIMUM_GIFT_COUNT + 1] {
        assert_eq!(give(ItemGift { count, ..gift() }).check(), Err(ManagementFailure::BadCount { maximum: 200 }));
    }
    let bonus = ItemBonus { kind: 1, value: 1 };
    assert_eq!(give(ItemGift { bonuses: Some(vec![bonus; 7]), ..gift() }).check(), Ok(()));
    assert_eq!(give(ItemGift { bonuses: Some(vec![bonus; 8]), ..gift() }).check(), Err(ManagementFailure::TooManyBonuses { maximum: 7 }));
    assert_eq!(give(ItemGift { bonuses: Some(vec![ItemBonus { kind: 0, value: 1 }]), ..gift() }).check(), Err(ManagementFailure::EmptyBonus));
    assert_eq!(give(ItemGift { bonuses: Some(vec![ItemBonus { kind: 1, value: 0 }]), ..gift() }).check(), Err(ManagementFailure::EmptyBonus));
    assert_eq!(give(ItemGift { stones: vec![28430; 4], ..gift() }).check(), Err(ManagementFailure::TooManyStones { sockets: 3 }));
}

#[test]
fn a_purse_holds_no_more_than_the_game_allows() {
    let set = |gold, cheque| ManagementRequest::SetMoney { player_id: 7, gold, cheque }.check();
    assert_eq!(set(Some(MAXIMUM_GOLD), Some(MAXIMUM_CHEQUE)), Ok(()));
    assert_eq!(set(Some(MAXIMUM_GOLD + 1), None), Err(ManagementFailure::BadAmount { maximum: 2_000_000_000 }));
    assert_eq!(set(None, Some(MAXIMUM_CHEQUE + 1)), Err(ManagementFailure::BadAmount { maximum: 1000 }));
    assert_eq!(set(None, None), Err(ManagementFailure::NothingToDo));
}

#[test]
fn an_announcement_is_one_line_with_something_in_it() {
    let announce = |text: String| ManagementRequest::Announce { text }.check();
    assert_eq!(announce("ğ".repeat(255)), Ok(()));
    for text in [String::new(), "  ".into(), "a".repeat(256), "iki\nsatır".into()] {
        assert_eq!(announce(text), Err(ManagementFailure::BadText { maximum: 255 }));
    }
}

#[test]
fn the_headers_are_free_in_the_original_lists() {
    let generated = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/generated/headers.rs"));
    let list = |name: &str| generated.split(&format!("pub mod {name}")).nth(1).unwrap().split("pub mod").next().unwrap();
    assert!(!list("db_to_game").contains(&format!("= {};", headers::DB_TO_GAME_ORDER)));
    assert!(!list("game_to_db").contains(&format!("= {};", headers::GAME_TO_DB_ORDER_ANSWER)));
    let reports = [crate::game_events::headers::GAME_TO_DB_LOG, crate::game_events::headers::GAME_TO_DB_PRESENCE, crate::game_events::headers::GAME_TO_DB_CORE_NAME];
    assert!(!reports.contains(&headers::GAME_TO_DB_ORDER_ANSWER));
}

/// Tools and servers of different days talk to each other: a number once given never changes.
#[test]
fn the_numbers_of_the_messages_stay() {
    let first_byte = |request: ManagementRequest| request.to_message_bytes()[0];
    let set_money = ManagementRequest::SetMoney { player_id: 7, gold: None, cheque: None };
    assert_eq!([ManagementRequest::ListCharacters, give(gift()), ManagementRequest::RemoveItem { player_id: 7, item_id: 1 }, set_money].map(first_byte), [1, 2, 3, 4]);
    assert_eq!([ManagementRequest::Kick { player_id: 7 }, ManagementRequest::Announce { text: "a".into() }].map(first_byte), [5, 6]);
    assert_eq!([edit(None, None, None), ManagementRequest::SetBiologist { player_id: 7, mission: None, collected: None, end_wait: false }].map(first_byte), [7, 8]);
    assert_eq!(ManagementResponse::Failed { failure: ManagementFailure::NoRoom }.to_message_bytes(), [7, 12]);
}

#[test]
fn an_edit_names_something_and_stays_within_what_an_item_can_hold() {
    let bonus = ItemBonus { kind: 1, value: 1 };
    assert_eq!(edit(None, None, None).check(), Err(ManagementFailure::NothingToDo));
    assert_eq!(edit(None, Some(vec![]), None).check(), Ok(()), "taking all bonuses away is a change");
    assert_eq!(edit(Some(200), Some(vec![bonus; 7]), Some(vec![0; 3])).check(), Ok(()));
    for count in [0, 201] {
        assert_eq!(edit(Some(count), None, None).check(), Err(ManagementFailure::BadCount { maximum: 200 }));
    }
    assert_eq!(edit(None, Some(vec![bonus; 8]), None).check(), Err(ManagementFailure::TooManyBonuses { maximum: 7 }));
    for bonus in [ItemBonus { kind: 0, value: 1 }, ItemBonus { kind: 1, value: 0 }] {
        assert_eq!(edit(None, Some(vec![bonus]), None).check(), Err(ManagementFailure::EmptyBonus));
    }
    assert_eq!(edit(None, None, Some(vec![0; 4])).check(), Err(ManagementFailure::TooManyStones { sockets: 3 }));
}

fn biologist(mission: Option<u8>, collected: Option<u16>, end_wait: bool) -> Result<BiologistProgress, ManagementFailure> {
    BiologistChange { mission, collected, end_wait }.apply(UNDERWAY, &MISSIONS)
}

#[test]
fn another_mission_of_the_biologist_starts_from_nothing() {
    assert_eq!(biologist(Some(1), None, false), Ok(BiologistProgress { mission: 1, collected: 0, ready_at: 0 }));
    assert_eq!(biologist(Some(1), Some(14), false), Ok(BiologistProgress { mission: 1, collected: 14, ready_at: 0 }));
    assert_eq!(biologist(Some(2), None, false), Ok(BiologistProgress { mission: 2, collected: 0, ready_at: 0 }), "one behind the last: all done");
}

#[test]
fn what_is_not_named_stays_with_the_biologist() {
    assert_eq!(biologist(None, None, false), Ok(UNDERWAY));
    assert_eq!(biologist(Some(0), None, false), Ok(UNDERWAY), "the same mission is no other one");
    assert_eq!(biologist(None, Some(9), false), Ok(BiologistProgress { collected: 9, ..UNDERWAY }));
    assert_eq!(biologist(None, None, true), Ok(BiologistProgress { ready_at: 0, ..UNDERWAY }));
    let nothing = ManagementRequest::SetBiologist { player_id: 7, mission: None, collected: None, end_wait: false };
    assert_eq!(nothing.check(), Err(ManagementFailure::NothingToDo));
}

#[test]
fn a_progress_the_biologist_could_not_go_on_with_is_refused() {
    assert_eq!(biologist(Some(3), None, false), Err(ManagementFailure::BadAmount { maximum: 2 }), "there are two missions");
    assert_eq!(biologist(None, Some(10), false), Err(ManagementFailure::BadAmount { maximum: 9 }), "a full count is never completed");
    assert_eq!(biologist(Some(2), Some(1), false), Err(ManagementFailure::BadAmount { maximum: 0 }), "nothing is left to collect");
}
