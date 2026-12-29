//! Unit tests of `src/game/src/trade.rs`; compiled into that module as its `tests` child.

use super::*;
use hyunasf_protocol::generated::tables::{ItemTable, PlayerTable};

const HERO: u32 = 1;
const FRIEND: u32 = 2;
const SWORD: u32 = 11;
const ARMOR: u32 = 12;
const HEIRLOOM: u32 = 13;

fn tables() -> BootTables {
    let proto = |vnum, size, anti_flags| (vnum, ItemTable { vnum, size, anti_flags, ..ItemTable::default() });
    BootTables { items: [proto(SWORD, 1, 0), proto(ARMOR, 2, 0), proto(HEIRLOOM, 1, ITEM_ANTIFLAG_GIVE)].into(), ..BootTables::default() }
}

fn item(id: u32, pos: u16, vnum: u32) -> PlayerItem {
    PlayerItem { id, window: inventory::WINDOW_INVENTORY, pos, vnum, count: 1, ..PlayerItem::default() }
}

fn character(player_id: u32, gold: i32, items: Vec<PlayerItem>) -> PlayerCharacter {
    let mut character = PlayerCharacter::new(player_id, PlayerTable { id: player_id, gold, level: 10, ..PlayerTable::default() }, 1);
    character.inventory.load(items, Some(&tables()));
    character
}

fn purse(gold: i64) -> Introduction {
    Introduction { name: "somebody".into(), character_id: 5, purse: Money { gold, cheque: 10, gem: 10 } }
}

/// A trade of the two, both with a purse of 1000 gold.
fn started() -> TradeRegistry {
    let mut trades = TradeRegistry::default();
    trades.start(HERO, FRIEND).unwrap();
    trades.introduce(HERO, purse(1_000));
    trades.introduce(FRIEND, purse(1_000));
    trades
}

/// The packets as `(vid, sub header, is me, value)`.
fn shown(deliveries: &[Delivery]) -> Vec<(u32, u32, u8, i64)> {
    let decode = |delivery: &Delivery| (delivery.vid, Exchange::decode(&mut &delivery.packet[..]).unwrap());
    deliveries.iter().map(decode).map(|(vid, packet)| (vid, u32::from(packet.sub_header), packet.is_me, packet.arg1)).collect()
}

#[test]
fn a_trade_opens_for_both_and_nobody_trades_twice_at_once() {
    let mut trades = TradeRegistry::default();
    assert_eq!(trades.start(HERO, HERO), Err(StartRefusal::Silent));
    let start = EXCHANGE_SUBHEADER_GC_START;
    assert_eq!(shown(&trades.start(HERO, FRIEND).unwrap()), [(FRIEND, start, 0, 1), (HERO, start, 0, 2)]);
    assert_eq!(trades.start(FRIEND, 3), Err(StartRefusal::Silent));
    let Err(StartRefusal::Packet(packet)) = trades.start(3, FRIEND) else { panic!("a packet was expected") };
    assert_eq!(u32::from(Exchange::decode(&mut &packet[..]).unwrap().sub_header), EXCHANGE_SUBHEADER_GC_ALREADY);
    assert_eq!((trades.partner_of(HERO), trades.partner_of(FRIEND), trades.partner_of(3)), (Some(FRIEND), Some(HERO), None));

    let end = EXCHANGE_SUBHEADER_GC_END;
    assert_eq!(shown(&trades.end(FRIEND)), [(HERO, end, 0, 0), (FRIEND, end, 0, 0)]);
    assert!(!trades.is_trading(HERO) && !trades.is_trading(FRIEND) && trades.end(HERO).is_empty());
    trades.start(FRIEND, HERO).unwrap();
}

#[test]
fn an_item_lies_on_free_cells_of_the_table_and_only_once() {
    let mut trades = started();
    let armor = PlayerItem { count: 3, look: 9, ..item(70, 6, ARMOR) };
    let deliveries = trades.lay_item(HERO, &armor, 2, 1).unwrap();
    let packets: Vec<Exchange> = deliveries.iter().map(|delivery| Exchange::decode(&mut &delivery.packet[..]).unwrap()).collect();
    assert_eq!((deliveries[0].vid, packets[0].is_me, deliveries[1].vid, packets[1].is_me), (HERO, 1, FRIEND, 0));
    assert_eq!((packets[1].arg1, packets[1].arg2.cell, packets[1].arg3, packets[1].look), (i64::from(ARMOR), 1, 3, 9));
    assert_eq!((packets[0].arg4.window_type, packets[0].arg4.cell), (inventory::WINDOW_INVENTORY, 6));

    assert!(trades.lay_item(HERO, &armor, 2, 2).is_none(), "the same item again");
    for (cell, size) in [(1, 1), (5, 1), (8, 2), (12, 1), (255, 1)] {
        assert!(trades.lay_item(HERO, &item(71, 7, SWORD), size, cell).is_none(), "cell {cell} size {size}");
    }
    assert!(trades.lay_item(HERO, &item(71, 7, SWORD), 1, 9).is_some());
    // The other side has a table of its own.
    assert!(trades.lay_item(FRIEND, &item(72, 7, SWORD), 1, 1).is_some());
    assert_eq!((trades.offered_by(HERO), trades.offered_by(FRIEND)), (BTreeSet::from([70, 71]), BTreeSet::from([72])));

    // Taken back by its cell; the cells are free again.
    let gone = EXCHANGE_SUBHEADER_GC_ITEM_DEL;
    assert_eq!(shown(&trades.take_item_back(HERO, 1).unwrap()), [(HERO, gone, 1, 1), (FRIEND, gone, 0, 1)]);
    assert!(trades.take_item_back(HERO, 1).is_none());
    assert!(trades.lay_item(HERO, &armor, 2, 1).is_some());
}

#[test]
fn money_is_laid_down_once_and_only_what_one_has_and_the_other_can_take() {
    let mut trades = started();
    assert_eq!(trades.lay_money(HERO, Currency::Gold, 0), Err(MoneyRefusal::Silent));
    assert_eq!(trades.lay_money(HERO, Currency::Gold, -5), Err(MoneyRefusal::Silent));
    assert!(matches!(trades.lay_money(HERO, Currency::Gold, 1_001), Err(MoneyRefusal::TooLittle(_))));
    assert!(matches!(trades.lay_money(HERO, Currency::Gold, i64::MAX), Err(MoneyRefusal::OtherPurseFull(_))));
    let added = EXCHANGE_SUBHEADER_GC_GOLD_ADD;
    assert_eq!(shown(&trades.lay_money(HERO, Currency::Gold, 1_000).unwrap()), [(HERO, added, 1, 1_000), (FRIEND, added, 0, 1_000)]);
    assert_eq!(trades.lay_money(HERO, Currency::Gold, 1), Err(MoneyRefusal::Silent));
    // The kinds of money do not get in each other's way.
    assert!(trades.lay_money(HERO, Currency::Cheque, 10).is_ok() && trades.lay_money(HERO, Currency::Gem, 10).is_ok());

    let mut trades = started();
    trades.introduce(FRIEND, purse(i64::from(GOLD_MAX) - 100));
    assert!(matches!(trades.lay_money(HERO, Currency::Gold, 100), Err(MoneyRefusal::OtherPurseFull(_))));
    assert!(trades.lay_money(HERO, Currency::Gold, 99).is_ok());
}

#[test]
fn every_change_asks_both_to_accept_again_and_nothing_changes_behind_an_acceptance() {
    let mut trades = started();
    let accepted = EXCHANGE_SUBHEADER_GC_ACCEPT;
    let Acceptance::Shown(deliveries) = trades.accept(HERO) else { panic!("only one accepted") };
    assert_eq!(shown(&deliveries), [(HERO, accepted, 1, 1), (FRIEND, accepted, 0, 1)]);
    assert_eq!(trades.accept(HERO), Acceptance::Nothing);
    // What the hero accepted stays as it is ...
    assert!(trades.lay_item(FRIEND, &item(72, 7, SWORD), 1, 0).is_none());
    assert_eq!(trades.lay_money(FRIEND, Currency::Gold, 5), Err(MoneyRefusal::Silent));
    // ... unless the hero changes something: then the acceptance is gone.
    let deliveries = trades.lay_item(HERO, &item(71, 7, SWORD), 1, 0).unwrap();
    assert_eq!(shown(&deliveries)[..2], [(HERO, accepted, 1, 0), (FRIEND, accepted, 0, 0)]);
    assert!(trades.lay_item(FRIEND, &item(72, 7, SWORD), 1, 0).is_some());
    assert!(matches!(trades.accept(FRIEND), Acceptance::Shown(_)));
    assert!(trades.take_item_back(HERO, 0).is_none());
}

#[test]
fn both_see_the_same_deal_from_their_side() {
    let mut trades = started();
    trades.lay_item(HERO, &item(71, 7, SWORD), 1, 0).unwrap();
    trades.lay_money(FRIEND, Currency::Gold, 300).unwrap();
    trades.accept(HERO);
    let Acceptance::Settles(for_friend) = trades.accept(FRIEND) else { panic!("both accepted") };
    let for_hero = trades.settlement_for(HERO, for_friend.trade_id).unwrap();
    assert_eq!((&for_hero.giving, &for_hero.receiving), (&for_friend.receiving, &for_friend.giving));
    assert_eq!((for_hero.partner_vid, for_friend.partner_vid), (FRIEND, HERO));
    assert_eq!((for_hero.giving.items.len(), for_hero.receiving.money.gold), (1, 300));
    // Nothing else happens on the table now, and a cancelled deal is no deal.
    assert_eq!(trades.accept(HERO), Acceptance::Nothing);
    assert!(trades.lay_item(HERO, &item(73, 8, SWORD), 1, 1).is_none());
    assert!(trades.settlement_for(3, for_friend.trade_id).is_none());
    trades.end(HERO);
    assert!(trades.settlement_for(HERO, for_friend.trade_id).is_none());
}

#[test]
fn a_deal_that_only_one_accepted_is_not_settled() {
    let mut trades = started();
    trades.accept(HERO);
    assert!((0..10).all(|trade_id| trades.settlement_for(HERO, trade_id).is_none()));
}

#[test]
fn who_may_be_asked_for_a_trade() {
    let near = TradeCandidate { map_index: 1, x: 1_100, y: 1_000, is_dead: false, is_shopping: false, block_mode: BlockMode::default() };
    let ask = |gold, is_shopping, candidate: TradeCandidate| check_start(gold, is_shopping, 1, (1_000, 1_000), &candidate);
    assert_eq!(ask(0, false, near), Ok(()));
    assert_eq!(ask(0, false, TradeCandidate { is_dead: true, ..near }), Err(StartRefusal::Silent));
    assert_eq!(ask(i64::from(GOLD_MAX), false, near), Err(StartRefusal::Line(OWN_PURSE_FULL_LINE)));
    assert_eq!(ask(0, true, near), Err(StartRefusal::Line(OWN_WINDOW_OPEN_LINE)));
    assert_eq!(ask(0, false, TradeCandidate { is_shopping: true, ..near }), Err(StartRefusal::Line(OTHER_WINDOW_OPEN_LINE)));
    assert_eq!(ask(0, false, TradeCandidate { x: 2_100, ..near }), Err(StartRefusal::Silent));
    assert_eq!(ask(0, false, TradeCandidate { map_index: 2, ..near }), Err(StartRefusal::Silent));
}

#[test]
fn worn_items_and_items_that_may_not_be_given_away_are_not_offered() {
    let tables = tables();
    let worn = PlayerItem { window: WINDOW_EQUIPMENT, pos: 4, ..item(72, 4, SWORD) };
    let hero = character(1, 0, vec![item(70, 0, ARMOR), item(71, 1, HEIRLOOM), worn]);
    let offer = |slot| item_to_offer(&hero.inventory, &inventory::client_cell(slot), &tables);
    assert_eq!(offer((inventory::WINDOW_INVENTORY, 0)).map(|(item, size)| (item.id, size)), Ok((70, 2)));
    assert_eq!(offer((inventory::WINDOW_INVENTORY, 1)), Err(Some(NOT_TO_GIVE_LINE)));
    assert_eq!(offer((inventory::WINDOW_INVENTORY, 2)), Err(None));
    assert_eq!(offer((WINDOW_EQUIPMENT, 4)), Err(None));
}

#[test]
fn a_deal_moves_items_and_money_and_makes_nothing_new() {
    let tables = tables();
    let (sword, armor) = (PlayerItem { sockets: [1, 2, 3, 0, 0, 0], ..item(70, 3, SWORD) }, item(80, 0, ARMOR));
    let mut hero = character(1, 500, vec![sword.clone(), item(71, 0, SWORD)]);
    let mut friend = character(2, 100, vec![armor.clone()]);
    let hero_gives = Offer { items: vec![sword], money: Money { gold: 400, ..Money::default() } };
    let friend_gives = Offer { items: vec![armor], money: Money { gold: 50, ..Money::default() } };
    let hero_places = check_side(&hero, &hero_gives, &friend_gives, &tables).unwrap();
    let friend_places = check_side(&friend, &friend_gives, &hero_gives, &tables).unwrap();
    let change = carry_out(&mut hero, &hero_gives, &friend_gives, &hero_places, &tables);
    let friend_change = carry_out(&mut friend, &friend_gives, &hero_gives, &friend_places, &tables);

    assert_eq!((hero.gold(), friend.gold()), (150, 450));
    let ids = |character: &PlayerCharacter| character.inventory.items().map(|item| item.id).collect::<BTreeSet<u32>>();
    assert_eq!((ids(&hero), ids(&friend)), (BTreeSet::from([71, 80]), BTreeSet::from([70])));
    // The stored rows change their owner; nothing is deleted.
    assert_eq!((change.saves.len(), change.saves[0].id, change.saves[0].owner, change.destroys.len()), (1, 80, 1, 0));
    assert_eq!((friend_change.saves[0].id, friend_change.saves[0].owner, friend_change.saves[0].sockets), (70, 2, [1, 2, 3, 0, 0, 0]));
}

#[test]
fn an_offer_that_changed_is_no_offer_any_more() {
    let tables = tables();
    let shown_item = item(70, 3, SWORD);
    let gives = Offer { items: vec![shown_item.clone()], money: Money { gold: 100, ..Money::default() } };
    let check = |gold, items| check_side(&character(1, gold, items), &gives, &Offer::default(), &tables);
    assert_eq!(check(100, vec![shown_item.clone()]), Ok(Vec::new()));
    assert_eq!(check(99, vec![shown_item.clone()]), Err(SideProblem::OfferGone));
    assert_eq!(check(100, vec![]), Err(SideProblem::OfferGone));
    assert_eq!(check(100, vec![PlayerItem { count: 2, ..shown_item.clone() }]), Err(SideProblem::OfferGone));
    assert_eq!(check(100, vec![PlayerItem { sockets: [9; 6], ..shown_item }]), Err(SideProblem::OfferGone));
}

#[test]
fn what_does_not_fit_ends_the_deal() {
    let tables = tables();
    // Every normal cell but the last one is taken.
    let full: Vec<PlayerItem> = (0..inventory::NORMAL_CELL_COUNT - 1).map(|cell| item(1_000 + u32::from(cell), cell, SWORD)).collect();
    let hero = character(1, 0, full.clone());
    let gets = |items: Vec<PlayerItem>| Offer { items, money: Money::default() };
    assert_eq!(check_side(&hero, &Offer::default(), &gets(vec![item(80, 0, SWORD)]), &tables), Ok(vec![(inventory::WINDOW_INVENTORY, inventory::NORMAL_CELL_COUNT - 1)]));
    assert_eq!(check_side(&hero, &Offer::default(), &gets(vec![item(80, 0, SWORD), item(81, 1, SWORD)]), &tables), Err(SideProblem::NoRoom));
    assert_eq!(check_side(&hero, &gets(vec![full[0].clone()]), &gets(vec![item(80, 0, SWORD), item(81, 1, SWORD)]), &tables), Err(SideProblem::NoRoom), "what is given makes no room");
    let gold = |gold| Offer { items: Vec::new(), money: Money { gold, ..Money::default() } };
    let rich = character(1, GOLD_MAX as i32 - 100, vec![]);
    assert_eq!(check_side(&rich, &Offer::default(), &gold(99), &tables), Ok(Vec::new()));
    assert_eq!(check_side(&rich, &Offer::default(), &gold(100), &tables), Err(SideProblem::PurseFull(Currency::Gold)));
}

#[test]
fn an_answer_nobody_waits_for_is_not_given() {
    let (reply, answer) = SettlementReply::new();
    drop(answer);
    assert!(!reply.answer(Ok(())));
    let (reply, mut answer) = SettlementReply::new();
    assert!(reply.answer(Ok(())) && !reply.clone().answer(Ok(())));
    assert_eq!(answer.try_recv(), Ok(Ok(())));
}
