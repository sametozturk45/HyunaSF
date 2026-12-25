//! Unit tests of `src/db/src/management/server.rs`; compiled into that module as its `tests` child. The port itself
//! is exercised in `tests/database/management_flow.rs`.

use super::*;
use crate::repository::character::CharacterIdentity;
use hyunasf_management::session::ToolKind;
use hyunasf_protocol::management::{BiologistProgress, HandledItem, ItemGift, ManagementFailure, MoneyChange};

fn described(request: ManagementRequest, response: ManagementResponse, is_known: bool) -> ManagementAction {
    let target = is_known.then(|| CharacterIdentity { account_id: 5, name: "Hyuna".into() });
    let action = describe(&request, &Outcome { response, target }, &Operator { name: "somebody".into(), tool: ToolKind::Tools }, "127.0.0.1");
    assert_eq!((action.operator_name.as_str(), action.ip_address.as_str()), ("somebody", "127.0.0.1"));
    assert!(action.happened_at_ms > 0);
    action
}

#[test]
fn a_gift_is_recorded_with_what_it_became() {
    let gift = ItemGift { vnum: 19, count: 1, bonuses: Some(vec![ItemBonus { kind: 1, value: 2000 }, ItemBonus { kind: 9, value: 20 }]), stones: vec![28430] };
    let action = described(ManagementRequest::GiveItem { player_id: 7, gift }, ManagementResponse::ItemGiven { item: HandledItem { item_id: 100, vnum: 19, count: 1 }, in_game: true }, true);
    assert_eq!((action.action_type, action.is_success), ("GIVE_ITEM", true));
    assert_eq!((action.target_account_id, action.target_character_id, action.target_character_name.as_deref()), (Some(5), Some(7), Some("Hyuna")));
    assert_eq!((action.item_id, action.item_vnum, action.item_count), (Some(100), Some(19), Some(1)));
    assert_eq!(action.detail.as_deref(), Some("bonuses 1:2000 9:20, stones 28430"));
}

#[test]
fn money_is_recorded_as_a_change_with_the_old_and_the_new_amount() {
    let money = MoneyChange { gold_before: 1_000, cheque_before: 3, gold: 400, cheque: 3 };
    let action = described(ManagementRequest::SetMoney { player_id: 7, gold: Some(400), cheque: None }, ManagementResponse::MoneySet { money, in_game: false }, true);
    assert_eq!((action.gold_change, action.cheque_change), (Some(-600), None), "no change is no value");
    assert_eq!(action.detail.as_deref(), Some("gold 1000 -> 400, cheque 3 -> 3"));
}

#[test]
fn what_was_refused_is_recorded_with_the_reason_and_the_wish() {
    let refused = |request, failure, is_known| described(request, ManagementResponse::Failed { failure }, is_known);
    let action = refused(ManagementRequest::SetMoney { player_id: 7, gold: Some(5), cheque: None }, ManagementFailure::CharacterBusy, true);
    assert!(!action.is_success);
    assert_eq!(action.detail, Some(format!("{}; gold -> 5, cheque -> unchanged", ManagementFailure::CharacterBusy)));
    let action = refused(ManagementRequest::Kick { player_id: 7 }, ManagementFailure::UnknownCharacter, false);
    assert_eq!((action.action_type, action.target_character_id, action.target_account_id), ("KICK", Some(7), None));
    assert_eq!(action.detail, Some(ManagementFailure::UnknownCharacter.to_string()));
}

#[test]
fn an_announcement_is_recorded_with_its_text() {
    let action = described(ManagementRequest::Announce { text: "Bakım 5 dakika sonra".into() }, ManagementResponse::Announced { reached: 4 }, false);
    assert_eq!((action.action_type, action.target_character_id, action.detail.as_deref()), ("ANNOUNCE", None, Some("Bakım 5 dakika sonra")));
}

#[test]
fn an_edited_item_is_recorded_with_what_differs() {
    let request = || ManagementRequest::EditItem { player_id: 7, item_id: 100, count: None, bonuses: Some(vec![]), stones: Some(vec![28430, 0]) };
    let before = ItemState { item_id: 100, vnum: 19, count: 1, bonuses: vec![ItemBonus { kind: 1, value: 2000 }], sockets: vec![1, 1, 0, 0, 0, 0] };
    let item = ItemState { bonuses: vec![], sockets: vec![28430, 1, 0, 0, 0, 0], ..before.clone() };
    let action = described(request(), ManagementResponse::ItemEdited { before, item, in_game: true }, true);
    assert_eq!((action.action_type, action.item_id, action.item_vnum, action.item_count), ("EDIT_ITEM", Some(100), Some(19), Some(1)));
    assert_eq!(action.detail.as_deref(), Some("bonuses 1:2000 -> none; sockets [1, 1, 0, 0, 0, 0] -> [28430, 1, 0, 0, 0, 0]"));

    let action = described(request(), ManagementResponse::Failed { failure: ManagementFailure::ItemNotFound }, true);
    assert_eq!((action.is_success, action.item_id), (false, Some(100)));
    assert_eq!(action.detail, Some(format!("{}; bonuses -> none; stones -> 28430 0", ManagementFailure::ItemNotFound)));
}

#[test]
fn the_progress_with_the_biologist_is_recorded_before_and_after() {
    let request = ManagementRequest::SetBiologist { player_id: 7, mission: Some(2), collected: None, end_wait: false };
    let response = ManagementResponse::BiologistSet { before: BiologistProgress { mission: 1, collected: 4, ready_at: 500 }, progress: BiologistProgress { mission: 2, collected: 0, ready_at: 0 }, in_game: false };
    let action = described(request, response, true);
    assert_eq!((action.action_type, action.target_character_id), ("SET_BIOLOGIST", Some(7)));
    assert_eq!(action.detail.as_deref(), Some("mission 1 -> 2, collected 4 -> 0, ready at 500 -> 0"));
}
