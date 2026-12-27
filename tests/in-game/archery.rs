//! Bow and arrows: plain shots and the arrow skills, from naming the target to the damage everybody sees.

#[path = "../common/mod.rs"]
mod common;
use common::*;

use std::collections::HashMap;

use hyunasf_client::events::ServerEvent;
use hyunasf_client::transport::ServerConnection;
use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_game_service::point_types::POINT_SP;
use hyunasf_game_service::skill_casting::{ATTRIBUTE_RANGE, FLAG_ATTACK, FLAG_USE_ARROW_DAMAGE};
use hyunasf_protocol::generated::constants::{APPLY_BOW_DISTANCE, ITEM_WEAPON, MOB_RESIST_BOW, WEAPON_ARROW, WEAPON_BOW};
use hyunasf_protocol::generated::tables::{ItemApply, ItemTable, MobTable, SkillTable};

const DUMMY: u32 = 101;
const ENTRANCE: (i32, i32) = (1000, 1000);
/// Original `SKILL_KWANKYEOK`, here with a formula of twice the shot.
const ARROW_SHOWER: u32 = 47;
/// The shot by hand: grade 2 + (5 * 3 + 6) / 3 = 9, bow 50 * 2 + arrow 20, level part 2, rating 0.7067 - 0.0158, so
/// 127 * 0.6909 + 2 = 89.
const SHOT_WITHOUT_DEFENSE: i32 = 89;
/// The defense of the dummy leaves 69, its resistance against arrows half of that.
const PLAIN_SHOT: i32 = 34;

/// Puts a monster with a defense of 20 and a resistance against arrows of 50 percent near this place; everybody
/// enters at [`ENTRANCE`]. The bow reaches so far that the few steps to the monster cost no damage.
fn prepare(context: &ServiceContext, place: (i32, i32)) -> u32 {
    let mut bow = ItemTable { vnum: BOW_VNUM, size: 1, kind: ITEM_WEAPON as u8, sub_type: WEAPON_BOW as u8, values: [0, 0, 0, 50, 50, 0], ..ItemTable::default() };
    bow.applies[0] = ItemApply { kind: APPLY_BOW_DISTANCE as u8, value: 10 };
    let arrow = ItemTable { vnum: ARROW_VNUM, size: 1, kind: ITEM_WEAPON as u8, sub_type: WEAPON_ARROW as u8, values: [0, 1, 0, 20, 0, 0], ..ItemTable::default() };
    let skill = SkillTable {
        vnum: ARROW_SHOWER,
        kind: 2,
        max_level: 1,
        max_hit: 1,
        target_range: 2500,
        flag: FLAG_ATTACK | FLAG_USE_ARROW_DAMAGE,
        skill_attr_type: ATTRIBUTE_RANGE,
        point_on: FixedCString::from_text("HP"),
        point_poly: FixedCString::from_text("-(2 * atk)"),
        sp_cost_poly: FixedCString::from_text("40"),
        cooldown_poly: FixedCString::from_text("15"),
        ..SkillTable::default()
    };
    let mut dummy = MobTable::decode(&mut &vec![0u8; MobTable::WIRE_SIZE][..]).unwrap();
    (dummy.vnum, dummy.max_hp, dummy.def, dummy.resists[MOB_RESIST_BOW as usize]) = (DUMMY, 1_000_000, 20, 50);
    let mobs: HashMap<u32, MobTable> = [(DUMMY, dummy)].into();
    context.tables.publish(BootTables { items: [(BOW_VNUM, bow), (ARROW_VNUM, arrow)].into(), skills: [(ARROW_SHOWER, skill)].into(), mobs: mobs.clone(), ..BootTables::default() });
    let mut population = context.population.lock().unwrap();
    let mut next_vid = 70_000;
    population.summon_around(&context.world, 1, place, DUMMY, 1, &mobs, 0, || {
        next_vid += 1;
        next_vid
    });
    population.find_by_vnum(DUMMY, 1).expect("the dummy stands there")
}

/// The next thing that happens to the dummy or to the spell points of `own_vid`.
#[derive(Debug, PartialEq)]
enum Seen {
    Damage(i32),
    SpellPoints(i64),
}

async fn next_seen(connection: &mut ServerConnection<DuplexStream>, dummy: u32, own_vid: u32) -> Seen {
    wait_for_event(connection, |event| match event {
        ServerEvent::Damaged { vid, damage, .. } if vid == dummy => Some(Seen::Damage(damage)),
        ServerEvent::PointChanged { vid, kind, value } if vid == own_vid && usize::from(kind) == POINT_SP => Some(Seen::SpellPoints(value)),
        _ => None,
    })
    .await
}

#[tokio::test]
async fn a_plain_arrow_hits_for_everybody_to_see_and_is_not_used_up() {
    let (_unused, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let dummy = prepare(&context, ENTRANCE);
    let (mut archer, played) = enter_game_as_core_with(&context, "archer").await;
    let (mut onlooker, _) = enter_game_as_core(&context).await;
    for _ in 0..2 {
        archer.send_fly_targeting(dummy, 0, 0).await.unwrap();
        archer.send_shoot(0).await.unwrap();
        assert_eq!(next_seen(&mut onlooker, dummy, played.vid).await, Seen::Damage(PLAIN_SHOT));
        assert_eq!(next_seen(&mut archer, dummy, played.vid).await, Seen::Damage(PLAIN_SHOT), "free for the group of the bow");
    }
    // The target was used up by the shot: one without a target hits nobody, and the next named one counts once.
    archer.send_shoot(0).await.unwrap();
    archer.send_fly_targeting(dummy, 0, 0).await.unwrap();
    archer.send_shoot(0).await.unwrap();
    assert_eq!(next_seen(&mut archer, dummy, played.vid).await, Seen::Damage(PLAIN_SHOT));
    assert_eq!(context.population.lock().unwrap().hit_points_of(dummy), 1_000_000 - 3 * i64::from(PLAIN_SHOT));
}

#[tokio::test]
async fn an_assassin_of_the_dagger_group_pays_for_every_arrow() {
    let (_unused, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let dummy = prepare(&context, ENTRANCE);
    let (mut cutthroat, played) = enter_game_as_core_with(&context, "cutthroat").await;
    cutthroat.send_fly_targeting(dummy, 0, 0).await.unwrap();
    cutthroat.send_shoot(0).await.unwrap();
    let mut seen = vec![next_seen(&mut cutthroat, dummy, played.vid).await, next_seen(&mut cutthroat, dummy, played.vid).await];
    seen.sort_by_key(|seen| matches!(seen, Seen::Damage(_)));
    let Seen::SpellPoints(left) = seen[0] else { panic!("no payment: {seen:?}") };
    assert_eq!(seen[1], Seen::Damage(PLAIN_SHOT));
    cutthroat.send_fly_targeting(dummy, 0, 0).await.unwrap();
    cutthroat.send_shoot(0).await.unwrap();
    let paid = wait_for_event(&mut cutthroat, |event| match event {
        ServerEvent::PointChanged { vid, kind, value } if vid == played.vid && usize::from(kind) == POINT_SP => Some(value),
        _ => None,
    })
    .await;
    assert_eq!(paid, left - 5);
}

#[tokio::test]
async fn an_arrow_skill_hits_with_its_shot_and_not_with_a_reported_attack() {
    let (_unused, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let dummy = prepare(&context, ENTRANCE);
    let (mut archer, played) = enter_game_as_core_with(&context, "archer").await;
    archer.send_use_skill(ARROW_SHOWER, dummy).await.unwrap();
    // Refused: this skill hits by a shot only.
    archer.send_attack(ARROW_SHOWER as u8, dummy).await.unwrap();
    assert_eq!(damage_numbers(&mut archer, dummy).await, []);
    archer.send_fly_targeting(dummy, 0, 0).await.unwrap();
    archer.send_shoot(ARROW_SHOWER as u8).await.unwrap();
    // Twice the shot without the defense, half of it resisted.
    assert_eq!(next_seen(&mut archer, dummy, played.vid).await, Seen::Damage(SHOT_WITHOUT_DEFENSE));
    assert_eq!(context.population.lock().unwrap().hit_points_of(dummy), 1_000_000 - i64::from(SHOT_WITHOUT_DEFENSE), "one hit");
}

/// The damage numbers of the dummy a client is shown until the server has dealt with everything it sent.
async fn damage_numbers(shooter: &mut ServerConnection<DuplexStream>, dummy: u32) -> Vec<i32> {
    shooter.send_chat(chat::CHAT_TYPE_TALKING, "done").await.unwrap();
    let mut numbers = Vec::new();
    wait_for_event(shooter, |event| match event {
        ServerEvent::Damaged { vid, damage, .. } if vid == dummy => {
            numbers.push(damage);
            None
        }
        ServerEvent::Chat(_) => Some(()),
        _ => None,
    })
    .await;
    numbers
}

async fn plain_shot_of(context: &Arc<ServiceContext>, login: &str, dummy: u32) -> Vec<i32> {
    let (mut shooter, _) = enter_game_as_core_with(context, login).await;
    shooter.send_fly_targeting(dummy, 0, 0).await.unwrap();
    shooter.send_shoot(0).await.unwrap();
    damage_numbers(&mut shooter, dummy).await
}

#[tokio::test]
async fn nobody_shoots_without_a_bow_or_farther_than_it_reaches() {
    let (_unused, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let dummy = prepare(&context, ENTRANCE);
    assert_eq!(plain_shot_of(&context, "hero", dummy).await, [], "the warrior has no bow");
    assert_eq!(plain_shot_of(&context, "archer", dummy).await, [PLAIN_SHOT]);

    let (_unused, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    // The bow reaches 35 meters; beyond that there is not even a hit of 0.
    let far_away = prepare(&context, (ENTRANCE.0 + 4_500, ENTRANCE.1));
    assert_eq!(plain_shot_of(&context, "archer", far_away).await, []);
}

#[tokio::test]
async fn an_arrow_skill_without_arrows_hits_nobody() {
    let (_unused, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let dummy = prepare(&context, ENTRANCE);
    let (mut archer, _) = enter_game_as_core_with(&context, "archer").await;
    // What lies in the arrow cell turns out to be a second bow.
    let known = context.tables.current().unwrap();
    let mut items = known.items.clone();
    items.get_mut(&ARROW_VNUM).unwrap().sub_type = WEAPON_BOW as u8;
    context.tables.publish(BootTables { items, skills: known.skills.clone(), mobs: known.mobs.clone(), ..BootTables::default() });
    archer.send_use_skill(ARROW_SHOWER, dummy).await.unwrap();
    archer.send_fly_targeting(dummy, 0, 0).await.unwrap();
    archer.send_shoot(ARROW_SHOWER as u8).await.unwrap();
    assert_eq!(damage_numbers(&mut archer, dummy).await, []);
}
