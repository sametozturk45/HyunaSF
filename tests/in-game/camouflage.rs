//! The camouflage of a ninja: the condition the Rust client hides the character by, as the server sends it, whom the
//! monsters notice, and what ends it.

#[path = "../common/mod.rs"]
mod common;
use common::*;

use std::collections::HashMap;

use hyunasf_client::events::ServerEvent;
use hyunasf_client::transport::ServerConnection;
use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_game_service::skill_casting::{ATTRIBUTE_MAGIC, ATTRIBUTE_MELEE, ATTRIBUTE_NORMAL, FLAG_ATTACK, FLAG_SELF_ONLY};
use hyunasf_protocol::generated::constants::{FUNC_COMBO, FUNC_MOVE, FUNC_SKILL, ITEM_WEAPON, WEAPON_ARROW, WEAPON_BOW, WEAPON_DAGGER};
use hyunasf_protocol::generated::tables::{AdminInfo, ItemTable, MobTable, SkillTable};

/// Original `SKILL_EUNHYUNG`.
const STEALTH: u32 = 34;
/// Original `SKILL_AMSEOP`.
const AMBUSH: u32 = 31;
/// Two more skills of the ninja, here with tables of their own: a buff and a curse.
const BUFF: u32 = 33;
const CURSE: u32 = 35;
/// `EUNHYUNG` is the 19th name of the skill table's `setAffectFlag`.
const CAMOUFLAGE_FLAG: u32 = 19;
/// The bit the client knows the camouflage by (`AFFECT_EUNHYEONG`).
const CAMOUFLAGE_BIT: u32 = 1 << 18;
const DUMMY: u32 = 101;

/// A ninja under its camouflage next to a monster, and somebody who looks on.
struct Scene {
    context: Arc<ServiceContext>,
    ninja: ServerConnection<DuplexStream>,
    watcher: ServerConnection<DuplexStream>,
    ninja_vid: u32,
    dummy: u32,
}

impl Scene {
    /// The ninja holds a weapon of this kind.
    async fn with_weapon(weapon: u32) -> Self {
        let (_unused, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
        let timed = |vnum, affect_flag, skill_attr_type| SkillTable {
            vnum,
            kind: 2,
            max_level: 1,
            flag: FLAG_SELF_ONLY,
            affect_flag,
            skill_attr_type,
            point_on: FixedCString::from_text("NONE"),
            duration_poly: FixedCString::from_text("15+30*k"),
            sp_cost_poly: FixedCString::from_text("10"),
            cooldown_poly: FixedCString::from_text("60"),
            ..SkillTable::default()
        };
        let ambush = SkillTable { flag: FLAG_ATTACK, point_on: FixedCString::from_text("HP"), point_poly: FixedCString::from_text("-1000"), duration_poly: FixedCString::default(), ..timed(AMBUSH, 0, ATTRIBUTE_MELEE) };
        let skills = [timed(STEALTH, CAMOUFLAGE_FLAG, ATTRIBUTE_NORMAL), timed(BUFF, 0, ATTRIBUTE_NORMAL), timed(CURSE, 0, ATTRIBUTE_MAGIC), ambush];
        let item = |vnum, sub_type: u32| (vnum, ItemTable { vnum, size: 1, kind: ITEM_WEAPON as u8, sub_type: sub_type as u8, values: [0, 1, 0, 20, 20, 0], ..ItemTable::default() });
        let mut dummy = MobTable::decode(&mut &vec![0u8; MobTable::WIRE_SIZE][..]).unwrap();
        (dummy.vnum, dummy.max_hp) = (DUMMY, 1_000_000);
        let mobs: HashMap<u32, MobTable> = [(DUMMY, dummy)].into();
        // The ninja may give itself the skills.
        let admin = AdminInfo { account: FixedCString::from_text("cutthroat"), name: FixedCString::from_text("hero"), authority: 5, ..AdminInfo::default() };
        context.tables.publish(BootTables {
            skills: skills.into_iter().map(|skill| (skill.vnum, skill)).collect(),
            items: [item(BOW_VNUM, weapon), item(ARROW_VNUM, WEAPON_ARROW)].into(),
            mobs: mobs.clone(),
            admins: vec![admin],
            ..BootTables::default()
        });
        let dummy = {
            let mut population = context.population.lock().unwrap();
            let mut next_vid = 70_000;
            population.summon_around(&context.world, 1, (1000, 1000), DUMMY, 1, &mobs, 0, || {
                next_vid += 1;
                next_vid
            });
            population.find_by_vnum(DUMMY, 1).expect("the dummy stands there")
        };
        let (watcher, _) = enter_game_as_core(&context).await;
        let (mut ninja, played) = enter_game_as_core_with(&context, "cutthroat").await;
        for skill in [STEALTH, AMBUSH, BUFF, CURSE] {
            ninja.send_chat(chat::CHAT_TYPE_TALKING, &format!("/setskill {skill} 1")).await.unwrap();
        }
        ninja.send_use_skill(STEALTH, 0).await.unwrap();
        let mut scene = Self { context, ninja, watcher, ninja_vid: played.vid, dummy };
        // The looks before belong to the ninja's appearance in the world.
        for connection in [&mut scene.ninja, &mut scene.watcher] {
            wait_for_event(connection, |event| match event {
                ServerEvent::CharacterUpdated(update) if update.vid == played.vid && update.affect_flag[0] & CAMOUFLAGE_BIT != 0 => Some(()),
                _ => None,
            })
            .await;
        }
        assert!(scene.is_hidden_from_monsters());
        scene
    }

    /// The next look of the ninja that it and the onlooker are told of has (or has not) the camouflage.
    async fn everybody_sees_the_camouflage(&mut self, is_on: bool) {
        for connection in [&mut self.ninja, &mut self.watcher] {
            let flags = wait_for_event(connection, |event| match event {
                ServerEvent::CharacterUpdated(update) if update.vid == self.ninja_vid => Some(update.affect_flag[0]),
                _ => None,
            })
            .await;
            assert_eq!(flags & CAMOUFLAGE_BIT != 0, is_on);
        }
        assert_eq!(self.is_hidden_from_monsters(), is_on);
    }

    fn is_hidden_from_monsters(&self) -> bool {
        self.context.world.player_snapshots().into_iter().find(|player| player.vid == self.ninja_vid).expect("in the game").is_hidden
    }

    async fn ninja_moves(&mut self, function: u32) {
        self.ninja.send_move(function as u8, 0, 0, 1000, 1000, 1).await.unwrap();
    }
}

#[tokio::test]
async fn everybody_in_sight_and_the_monsters_are_told_that_a_ninja_camouflages_itself() {
    Scene::with_weapon(WEAPON_DAGGER).await;
}

#[tokio::test]
async fn walking_a_skill_motion_and_a_buff_keep_the_camouflage() {
    let mut scene = Scene::with_weapon(WEAPON_DAGGER).await;
    scene.ninja_moves(FUNC_MOVE).await;
    scene.ninja_moves(FUNC_SKILL | 1).await;
    // The buff brings the next look; the camouflage is still part of it.
    scene.ninja.send_use_skill(BUFF, 0).await.unwrap();
    scene.everybody_sees_the_camouflage(true).await;
}

#[tokio::test]
async fn a_swing_ends_the_camouflage_even_when_it_hits_nobody() {
    let mut scene = Scene::with_weapon(WEAPON_DAGGER).await;
    scene.ninja_moves(FUNC_COMBO).await;
    scene.everybody_sees_the_camouflage(false).await;
}

#[tokio::test]
async fn a_plain_hit_ends_the_camouflage() {
    let mut scene = Scene::with_weapon(WEAPON_DAGGER).await;
    scene.ninja.send_attack(0, scene.dummy).await.unwrap();
    scene.everybody_sees_the_camouflage(false).await;
}

#[tokio::test]
async fn an_arrow_ends_the_camouflage() {
    let mut scene = Scene::with_weapon(WEAPON_BOW).await;
    scene.ninja.send_fly_targeting(scene.dummy, 0, 0).await.unwrap();
    scene.ninja.send_shoot(0).await.unwrap();
    scene.everybody_sees_the_camouflage(false).await;
}

#[tokio::test]
async fn a_curse_ends_the_camouflage_when_it_is_cast() {
    let mut scene = Scene::with_weapon(WEAPON_DAGGER).await;
    scene.ninja.send_use_skill(CURSE, 0).await.unwrap();
    scene.everybody_sees_the_camouflage(false).await;
}

#[tokio::test]
async fn an_ambush_ends_the_camouflage_with_its_hit_which_is_harder_for_it() {
    let mut scene = Scene::with_weapon(WEAPON_DAGGER).await;
    scene.ninja.send_use_skill(AMBUSH, scene.dummy).await.unwrap();
    scene.ninja.send_attack(AMBUSH as u8, scene.dummy).await.unwrap();
    // 1000, half of it more for the dagger and half of it more for the camouflage.
    let dummy = scene.dummy;
    let damage = wait_for_event(&mut scene.watcher, |event| match event {
        ServerEvent::Damaged { vid, damage, .. } if vid == dummy => Some(damage),
        _ => None,
    })
    .await;
    assert_eq!(damage, 2_000);
    scene.everybody_sees_the_camouflage(false).await;
}
