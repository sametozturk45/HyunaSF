//! What a hit looks like to the clients: the flags of the damage number and the rays of critical and penetrating hits.

#[path = "../common/mod.rs"]
mod common;
use common::*;

use std::collections::HashMap;

use hyunasf_client::events::{ServerEvent, SpecialEffectKind};
use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_protocol::battle_codes::{DAMAGE_FLAG_CRITICAL, DAMAGE_FLAG_NORMAL, DAMAGE_FLAG_PENETRATE, DAMAGE_FLAG_POISON, FLY_HP_SMALL};
use hyunasf_protocol::generated::client_to_game::Attack;
use hyunasf_protocol::generated::constants::{APPLY_CRITICAL_PCT, APPLY_PENETRATE_PCT, APPLY_POISON_PCT, APPLY_STEAL_HP, ITEM_WEAPON, WEARABLE_WEAPON};
use hyunasf_protocol::generated::tables::{ItemApply, ItemTable, MobTable};

const DUMMY: u32 = 101;
/// Cell of the weapon the fake db service delivers.
const WEAPON_CELL: u16 = 6;

/// Publishes a sword (the item the hero carries) that always does the same damage and carries these bonuses, and
/// puts a monster with a defense of 20 and a resistance against swords of 50 percent next to the hero.
fn prepare(context: &ServiceContext, bonuses: &[(u32, i32)]) -> u32 {
    let mut sword = ItemTable { vnum: 11, size: 1, kind: ITEM_WEAPON as u8, wear_flags: WEARABLE_WEAPON, values: [0, 0, 0, 50, 50, 0], ..ItemTable::default() };
    for (slot, (kind, value)) in sword.applies.iter_mut().zip(bonuses) {
        *slot = ItemApply { kind: *kind as u8, value: *value };
    }
    let mut dummy = MobTable::decode(&mut &vec![0u8; MobTable::WIRE_SIZE][..]).unwrap();
    (dummy.vnum, dummy.max_hp, dummy.def, dummy.resists[0]) = (DUMMY, 1_000_000, 20, 50);
    let mobs: HashMap<u32, MobTable> = [(DUMMY, dummy)].into();
    context.tables.publish(BootTables { items: [(11, sword)].into(), mobs: mobs.clone(), ..BootTables::default() });
    let mut population = context.population.lock().unwrap();
    let mut next_vid = 70_000;
    population.summon_around(&context.world, 1, (1000, 1000), DUMMY, 1, &mobs, 0, || {
        next_vid += 1;
        next_vid
    });
    population.find_by_vnum(DUMMY, 1).expect("the dummy stands there")
}

/// One hero strikes the dummy, the other one looks on. Returns what the onlooker was told up to the damage number.
async fn what_the_onlooker_sees(bonuses: &[(u32, i32)]) -> (Vec<SpecialEffectKind>, i32, u8) {
    let (_unused, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let dummy = prepare(&context, bonuses);
    let (mut fighter, _) = enter_game_as_core(&context).await;
    let (mut onlooker, _) = enter_game_as_core(&context).await;
    fighter.send(&ItemUse { header: client_to_game::ITEM_USE, cell: ItemPos { window_type: 1, cell: WEAPON_CELL } }.to_wire_bytes()).await.unwrap();
    fighter.send(&Attack { header: client_to_game::ATTACK, vid: dummy, ..Attack::default() }.to_wire_bytes()).await.unwrap();
    let mut rays = Vec::new();
    let (damage, flag) = wait_for_event(&mut onlooker, |event| match event {
        ServerEvent::SpecialEffectShown { vid, kind } if vid == dummy => {
            rays.push(kind);
            None
        }
        ServerEvent::Damaged { vid, flag, damage } if vid == dummy => Some((damage, flag)),
        _ => None,
    })
    .await;
    (rays, damage, flag)
}

/// The attack by hand: grade 2 + (4 * 6 + 2 * 3) / 3 = 12, weapon 100, level part 2, rating 0.7067 - 0.0158, so
/// 110 * 0.6909 + 2 = 77. The defense leaves 57 and the resistance half of it, 28.
#[tokio::test]
async fn a_plain_hit_meets_the_defense_and_the_resistance_and_has_no_rays() {
    assert_eq!(what_the_onlooker_sees(&[]).await, (vec![], 28, DAMAGE_FLAG_NORMAL));
}

#[tokio::test]
async fn everybody_in_sight_sees_that_a_hit_was_critical_and_penetrating() {
    let (rays, damage, flag) = what_the_onlooker_sees(&[(APPLY_CRITICAL_PCT, 100), (APPLY_PENETRATE_PCT, 100)]).await;
    assert_eq!(rays, [SpecialEffectKind::CriticalHit, SpecialEffectKind::PenetratingHit]);
    assert_eq!((damage, flag), (28 * 2 + 20, DAMAGE_FLAG_NORMAL | DAMAGE_FLAG_CRITICAL | DAMAGE_FLAG_PENETRATE));
}

/// The world does not beat on its own in this test: one beat by hand brings the first pain.
#[tokio::test]
async fn everybody_in_sight_sees_a_poisoned_monster_and_what_the_poison_takes() {
    let (_unused, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let dummy = prepare(&context, &[(APPLY_POISON_PCT, 100)]);
    let (mut fighter, _) = enter_game_as_core(&context).await;
    let (mut onlooker, _) = enter_game_as_core(&context).await;
    fighter.send(&ItemUse { header: client_to_game::ITEM_USE, cell: ItemPos { window_type: 1, cell: WEAPON_CELL } }.to_wire_bytes()).await.unwrap();
    fighter.send(&Attack { header: client_to_game::ATTACK, vid: dummy, ..Attack::default() }.to_wire_bytes()).await.unwrap();
    let flags = wait_for_event(&mut onlooker, |event| match event {
        ServerEvent::CharacterUpdated(update) if update.vid == dummy => Some(update.affect_flag),
        _ => None,
    })
    .await;
    assert_eq!(flags, [1 << 3, 0], "the poison bit");
    let players = context.world.player_snapshots();
    context.population.lock().unwrap().tick(&context.world, hyunasf_game_service::connection::now_ms(), || 0, &players);
    let throb = wait_for_event(&mut onlooker, |event| match event {
        ServerEvent::Damaged { vid, flag: DAMAGE_FLAG_POISON, damage } if vid == dummy => Some(damage),
        _ => None,
    })
    .await;
    assert_eq!(throb, 80_000, "80 thousandths of a million");
}

/// One hit in ten steals; enough of them bring the light that flies from the victim to the fighter.
#[tokio::test]
async fn everybody_in_sight_sees_the_stolen_life_fly_to_the_fighter() {
    let (_unused, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let dummy = prepare(&context, &[(APPLY_STEAL_HP, 100)]);
    let (mut fighter, fighter_character) = enter_game_as_core(&context).await;
    let (mut onlooker, _) = enter_game_as_core(&context).await;
    fighter.send(&ItemUse { header: client_to_game::ITEM_USE, cell: ItemPos { window_type: 1, cell: WEAPON_CELL } }.to_wire_bytes()).await.unwrap();
    for _ in 0..200 {
        fighter.send(&Attack { header: client_to_game::ATTACK, vid: dummy, ..Attack::default() }.to_wire_bytes()).await.unwrap();
    }
    let flight = wait_for_event(&mut onlooker, |event| if let ServerEvent::FlightSent { kind, start_vid, end_vid } = event { Some((kind, start_vid, end_vid)) } else { None }).await;
    assert_eq!(flight, (FLY_HP_SMALL, dummy, fighter_character.vid));
}
