//! Unit tests of `src/game/src/event_log.rs`; compiled into that module as its `tests` child.

use super::*;
use hyunasf_protocol::generated::tables::PlayerTable;
use hyunasf_protocol::wire::FixedCString;

fn item(id: u32, pos: u16, vnum: u32, count: u32) -> PlayerItem {
    PlayerItem { id, window: 1, pos, vnum, count, ..PlayerItem::default() }
}

fn holdings(gold: i32, items: &[PlayerItem]) -> Holdings {
    let mut character = PlayerCharacter::new(7, PlayerTable { gold, ..PlayerTable::default() }, 1);
    character.inventory.load(items.to_vec(), None);
    Holdings::of(&character)
}

fn piece(id: u32, vnum: u32, count: u32) -> EventItem {
    EventItem { id: Some(id), vnum, count }
}

fn change(gained: &[EventItem], lost: &[EventItem], gold: i64) -> HoldingsChange {
    HoldingsChange { gained: gained.to_vec(), lost: lost.to_vec(), gold }
}

#[test]
fn a_change_names_new_and_vanished_items_and_the_difference_of_stacks() {
    let before = holdings(1_000, &[item(1, 0, 19, 1), item(2, 1, 27001, 10), item(3, 2, 27002, 5)]);
    let after = holdings(400, &[item(2, 1, 27001, 7), item(3, 3, 27002, 9), item(4, 0, 29, 1)]);
    assert_eq!(before.change_to(&after), change(&[piece(3, 27002, 4), piece(4, 29, 1)], &[piece(1, 19, 1), piece(2, 27001, 3)], -600));
    assert_eq!(before.change_to(&before), HoldingsChange::default());
}

#[test]
fn an_item_that_became_another_one_is_lost_and_gained() {
    let change = holdings(0, &[item(1, 0, 10, 1)]).change_to(&holdings(0, &[item(1, 0, 11, 1)]));
    assert_eq!((change.lost, change.gained), (vec![piece(1, 10, 1)], vec![piece(1, 11, 1)]));
}

#[test]
fn the_subject_is_the_character_as_it_is_now() {
    let table = PlayerTable { id: 900, name: FixedCString::from_bytes(b"Y\xfdld\xfdz"), level: 30, x: 1_000, y: 2_000, ..PlayerTable::default() };
    let subject = subject_of(&PlayerCharacter::new(7, table, 1), 5, "192.0.2.7", 21);
    assert_eq!((subject.account_id, subject.character_id, subject.character_name.as_str(), subject.character_level), (5, 900, "Yıldız", 30));
    assert_eq!((subject.ip_address.as_str(), subject.map_index, subject.x, subject.y), ("192.0.2.7", 21, 1_000, 2_000));
}

#[test]
fn a_deal_with_a_shopkeeper_is_one_event_with_the_gold() {
    let bought = shop_deal(GameEventKind::NpcShopBuy, &change(&[piece(4, 27001, 5)], &[], -500), Some(9003));
    assert_eq!(bought, [EventDraft::new(GameEventKind::NpcShopBuy).item(piece(4, 27001, 5)).gold(-500).counterpart(Some(9003))]);
    let sold = shop_deal(GameEventKind::NpcShopSell, &change(&[], &[piece(1, 19, 1)], 50), None);
    assert_eq!(sold, [EventDraft::new(GameEventKind::NpcShopSell).item(piece(1, 19, 1)).gold(50)]);
    assert!(shop_deal(GameEventKind::NpcShopBuy, &HoldingsChange::default(), Some(9003)).is_empty(), "a refused deal is none");
}

#[test]
fn a_quest_gives_rewards_and_takes_what_was_handed_in() {
    let drafts = quest_effects("hunter", &change(&[piece(4, 27001, 5)], &[piece(1, 30053, 2)], 700), 90);
    let expected = [
        EventDraft::new(GameEventKind::QuestReward).item(piece(4, 27001, 5)).detail("hunter"),
        EventDraft::new(GameEventKind::ItemUse).item(piece(1, 30053, 2)).detail("hunter"),
        EventDraft::new(GameEventKind::QuestReward).gold(700).detail("hunter"),
        EventDraft::new(GameEventKind::QuestReward).detail("hunter (exp 90)"),
    ];
    assert_eq!(drafts, expected);
    assert_eq!(quest_effects("toll", &change(&[], &[], -5), 0), [EventDraft::new(GameEventKind::GoldChange).gold(-5).detail("toll")]);
    assert!(quest_effects("talk", &HoldingsChange::default(), 0).is_empty());
}

#[test]
fn a_refine_is_a_success_only_when_the_better_item_came_out() {
    let sword = item(1, 0, 10, 1);
    let outcome = |change: HoldingsChange| {
        let draft = refine_attempt(&sword, 11, &change);
        assert_eq!((draft.item, draft.gold_change), (Some(piece(1, 10, 1)), Some(-600)));
        (draft.kind, draft.detail.unwrap())
    };
    assert_eq!(outcome(change(&[piece(9, 11, 1)], &[piece(1, 10, 1), piece(2, 30053, 1)], -600)), (GameEventKind::RefineSuccess, "10 -> 11".into()));
    assert_eq!(outcome(change(&[piece(9, 9, 1)], &[piece(1, 10, 1)], -600)), (GameEventKind::RefineFail, "10 -> 9".into()), "one grade down");
    assert_eq!(outcome(change(&[], &[piece(1, 10, 1)], -600)), (GameEventKind::RefineFail, "10 -> DESTROYED".into()));
    assert_eq!(outcome(change(&[], &[piece(2, 30053, 1)], -600)), (GameEventKind::RefineFail, "10 -> UNCHANGED".into()));
}

#[test]
fn a_dragon_soul_refine_that_took_nothing_was_refused() {
    assert_eq!(dragon_soul_refine(true, &HoldingsChange::default()), None);
    let used = change(&[piece(9, 110_100, 1)], &[piece(1, 110_000, 1), piece(2, 110_000, 1)], -30_000);
    let draft = dragon_soul_refine(true, &used).unwrap();
    assert_eq!((draft.kind, draft.item, draft.gold_change), (GameEventKind::RefineSuccess, Some(piece(1, 110_000, 1)), Some(-30_000)));
    assert_eq!(draft.detail.as_deref(), Some("110000 x1, 110000 x1 -> 110100"));
    assert_eq!(dragon_soul_refine(false, &used).unwrap().kind, GameEventKind::RefineFail);
}

fn with_bonuses(bonuses: &[(u8, i16)]) -> PlayerItem {
    let mut sword = item(1, 0, 10, 1);
    for (slot, (kind, value)) in sword.attr.iter_mut().zip(bonuses) {
        *slot = PlayerItemAttribute { kind: *kind, value: *value };
    }
    sword
}

#[test]
fn a_bonus_scroll_is_an_event_of_the_item_it_changed() {
    let used = change(&[], &[piece(5, 71085, 1)], 0);
    let one = with_bonuses(&[(1, 500)]);
    let two = with_bonuses(&[(1, 500), (9, 10)]);
    let event = |scroll, before: &PlayerItem, after: &PlayerItem| {
        let drafts = item_used_on_item(Some(scroll), before, Some(after), &used);
        assert_eq!((drafts.len(), drafts[0].item), (1, Some(piece(1, 10, 1))));
        (drafts[0].kind, drafts[0].detail.clone().unwrap())
    };
    assert_eq!(event(AttributeScroll::Add, &one, &two), (GameEventKind::AttributeAddSuccess, "1:500 9:10".into()));
    assert_eq!(event(AttributeScroll::Add, &one, &one), (GameEventKind::AttributeAddFail, "1:500".into()));
    assert_eq!(event(AttributeScroll::Change, &one, &with_bonuses(&[(3, 4)])), (GameEventKind::AttributeChange, "1:500 -> 3:4".into()));
    assert!(item_used_on_item(Some(AttributeScroll::Add), &one, Some(&one), &HoldingsChange::default()).is_empty(), "a refused scroll is still there");
}

#[test]
fn anything_else_put_onto_an_item_is_a_use_of_what_was_used_up() {
    let sword = item(1, 0, 10, 1);
    let drafts = item_used_on_item(None, &sword, Some(&sword), &change(&[], &[piece(5, 28430, 1)], 0));
    assert_eq!(drafts, [EventDraft::new(GameEventKind::ItemUse).item(piece(5, 28430, 1)).detail("on 1 (10)")]);
}

#[test]
fn a_game_master_command_is_recorded_with_what_it_brought() {
    let draft = game_master_command("item 27001 25", &change(&[piece(4, 27001, 25)], &[], 0), None);
    assert_eq!(draft, EventDraft::new(GameEventKind::GmCommand).item(piece(4, 27001, 25)).detail("/item 27001 25"));
    assert_eq!(game_master_command("gold 5", &change(&[], &[], 5), None).gold_change, Some(5));
    let target = EventCounterpart { character_id: 901, name: "Nova".into() };
    assert_eq!(game_master_command("warp nova", &change(&[], &[], 0), Some(target.clone())).counterpart, Some(target));
}
