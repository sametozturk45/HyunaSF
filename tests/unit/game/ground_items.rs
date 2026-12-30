//! Unit tests of `src/game/src/ground_items.rs`; compiled into that module as its `tests` child.

use super::*;
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedReceiver;

fn headers(inbox: &mut UnboundedReceiver<Vec<u8>>) -> Vec<u8> {
    std::iter::from_fn(|| inbox.try_recv().ok()).map(|bytes| bytes[0]).collect()
}

fn owner() -> Option<Owner> {
    Some(Owner { player_id: 7, name: "Hyuna".into() })
}

#[test]
fn a_drop_appears_with_its_owner_and_belongs_to_the_owner_first() {
    let world = Arc::new(World::default());
    let (_member, mut inbox) = world.join(1, "hero", 1, 1_000, 1_000, b"hero".to_vec());
    let mut ground = GroundItems::default();
    ground.drop_item(&world, 50, GroundDrop::new(1, (1_100, 1_000), 27001, 3, owner(), false), 0);
    let appeared = inbox.try_recv().unwrap();
    assert_eq!(appeared[0], game_to_client::ITEM_GROUND_ADD);
    assert_eq!(appeared[<ItemGroundAdd as WireCodec>::WIRE_SIZE], game_to_client::ITEM_OWNERSHIP, "the owner's name follows the item");
    assert!(ground.check_pickup(50, 7, 1, (1_000, 1_000)).is_ok());
    assert_eq!(ground.check_pickup(50, 8, 1, (1_000, 1_000)).unwrap_err(), PickupRefusal::NotYours);
    assert_eq!(ground.check_pickup(50, 7, 1, (5_000, 1_000)).unwrap_err(), PickupRefusal::TooFar);
    assert_eq!(ground.check_pickup(51, 7, 1, (1_000, 1_000)).unwrap_err(), PickupRefusal::Gone);
}

#[test]
fn after_thirty_seconds_everybody_may_take_it_and_after_sixty_seconds_it_is_gone() {
    let world = Arc::new(World::default());
    let (_member, mut inbox) = world.join(1, "hero", 1, 1_000, 1_000, b"hero".to_vec());
    let mut ground = GroundItems::default();
    ground.drop_item(&world, 50, GroundDrop::new(1, (1_000, 1_000), 27001, 1, owner(), false), 0);
    headers(&mut inbox);
    ground.tick(&world, 29_000);
    assert_eq!(ground.check_pickup(50, 8, 1, (1_000, 1_000)).unwrap_err(), PickupRefusal::NotYours);
    ground.tick(&world, 31_000);
    assert!(ground.check_pickup(50, 8, 1, (1_000, 1_000)).is_ok(), "ownership ended");
    assert_eq!(headers(&mut inbox), [game_to_client::ITEM_OWNERSHIP], "the owner name goes away");
    ground.tick(&world, 59_000);
    assert_eq!(ground.len(), 1);
    ground.tick(&world, 61_000);
    assert!(ground.is_empty());
    assert_eq!(headers(&mut inbox), [game_to_client::ITEM_GROUND_DEL]);
}

#[test]
fn a_thrown_away_item_vanishes_after_five_seconds_and_taking_an_item_removes_it_for_everybody() {
    let world = Arc::new(World::default());
    let (_member, mut inbox) = world.join(1, "hero", 1, 1_000, 1_000, b"hero".to_vec());
    let mut ground = GroundItems::default();
    ground.drop_item(&world, 60, GroundDrop::new(1, (1_000, 1_000), 1, 500, None, true), 0);
    ground.drop_item(&world, 61, GroundDrop::new(1, (1_000, 1_000), 27001, 1, None, false), 0);
    headers(&mut inbox);
    let taken = ground.remove(&world, 61).unwrap();
    assert_eq!((taken.vnum, taken.count), (27001, 1));
    assert_eq!(headers(&mut inbox), [game_to_client::ITEM_GROUND_DEL]);
    let thrown = GroundDrop { lifetime_ms: PLAYER_DROP_LIFETIME_MS, ..GroundDrop::new(1, (1_000, 1_000), 27001, 1, None, false) };
    ground.drop_item(&world, 62, thrown, 0);
    ground.tick(&world, 4_000);
    assert_eq!(ground.len(), 2, "the thrown item is still there after four seconds");
    ground.tick(&world, 5_000);
    assert_eq!(ground.len(), 1, "the thrown item is gone after five seconds");
    ground.tick(&world, 61_000);
    assert!(ground.is_empty(), "the monster gold was there for 60 seconds");
}

#[test]
fn what_nobody_took_is_returned_and_only_a_players_item_is_recorded() {
    let world = Arc::new(World::default());
    let mut ground = GroundItems::default();
    let thrown = PlayerItem { id: 5, vnum: 19, count: 1, ..PlayerItem::default() };
    ground.drop_item(&world, 60, GroundDrop { original: Some(thrown), ..GroundDrop::new(1, (700, 800), 19, 1, None, false) }, 0);
    ground.drop_item(&world, 61, GroundDrop::new(1, (700, 800), 27001, 1, None, false), 0);
    assert!(ground.tick(&world, 1_000).is_empty());
    let vanished = ground.tick(&world, 61_000);
    assert_eq!(vanished.len(), 2);
    let events: Vec<_> = vanished.iter().filter_map(|item| crate::event_log::vanished_from_ground(item, 9)).collect();
    assert_eq!(events.len(), 1, "what monsters drop is left out");
    let item = events[0].item.unwrap();
    assert_eq!((item.id, item.vnum, item.count, events[0].subject.map_index, events[0].subject.character_id), (Some(5), 19, 1, 1, 0));
}

#[test]
fn a_private_map_is_cleared_of_what_lies_in_it() {
    let world = Arc::new(World::default());
    let mut ground = GroundItems::default();
    ground.drop_item(&world, 60, GroundDrop::new(1, (700, 800), 19, 1, None, false), 0);
    ground.drop_item(&world, 61, GroundDrop::new(10_000, (700, 800), 19, 1, None, false), 0);
    assert_eq!(ground.check_pickup(61, 7, 1, (700, 800)), Err(PickupRefusal::TooFar), "the same place of the shared map");
    assert_eq!(ground.clear_map(&world, 10_000).iter().map(|item| item.vid).collect::<Vec<_>>(), [61]);
    assert_eq!(ground.vids(), [60]);
}
