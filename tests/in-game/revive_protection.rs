//! The protection after a revival: who attacks or uses a skill gives it up, and everybody in sight sees it.
//!
//! The revival itself is given by hand here: the real one has to wait seconds after a death. What the restart commands do
//! is tested in `tests/unit/game/commands.rs`.

#[path = "../common/mod.rs"]
mod common;
use common::*;

use std::collections::HashMap;
use std::time::Duration;

use hyunasf_client::events::ServerEvent;
use hyunasf_client::transport::ServerConnection;
use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_game_service::skill_casting::{ATTRIBUTE_NORMAL, FLAG_SELF_ONLY, FLAG_TOGGLE};
use hyunasf_game_service::vitals::Vitals;
use hyunasf_protocol::generated::constants::{FUNC_COMBO, FUNC_MOVE, FUNC_SKILL, ITEM_WEAPON, WEAPON_ARROW, WEAPON_BOW};
use hyunasf_protocol::generated::tables::{AdminInfo, ItemTable, MobTable, SkillTable};

/// Skills of the ninja with tables of their own: a buff, one nobody can pay and one that is switched on and off.
/// None of them is the camouflage (34), whose end brings a new look of its own.
const BUFF: u32 = 33;
const UNPAYABLE: u32 = 35;
const TOGGLE: u32 = 32;
/// The bit the client knows the protection by (`AFFECT_REVIVE_INVISIBILITY`).
const PROTECTION_BIT: u32 = 1 << 27;
const DUMMY: u32 = 101;
/// Longer than any test: only what the character does ends it.
const LONG: Duration = Duration::from_secs(600);

/// An archer that just stood up next to a monster, and somebody who looks on.
struct Scene {
    archer: ServerConnection<DuplexStream>,
    watcher: ServerConnection<DuplexStream>,
    archer_vid: u32,
    vitals: Arc<Vitals>,
    dummy: u32,
}

impl Scene {
    async fn new() -> Self {
        let (_unused, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
        let skill = |vnum, flag, affect_flag, cost| SkillTable {
            vnum,
            kind: 2,
            max_level: 1,
            flag: FLAG_SELF_ONLY | flag,
            affect_flag,
            skill_attr_type: ATTRIBUTE_NORMAL,
            point_on: FixedCString::from_text("NONE"),
            duration_poly: FixedCString::from_text("60"),
            sp_cost_poly: FixedCString::from_text(cost),
            ..SkillTable::default()
        };
        let skills = [skill(BUFF, 0, 0, "10"), skill(UNPAYABLE, 0, 0, "30000"), skill(TOGGLE, FLAG_TOGGLE, 12, "10")];
        let item = |vnum, sub_type: u32| (vnum, ItemTable { vnum, size: 1, kind: ITEM_WEAPON as u8, sub_type: sub_type as u8, values: [0, 1, 0, 20, 20, 0], ..ItemTable::default() });
        let mut dummy = MobTable::decode(&mut &vec![0u8; MobTable::WIRE_SIZE][..]).unwrap();
        (dummy.vnum, dummy.max_hp) = (DUMMY, 1_000_000);
        let mobs: HashMap<u32, MobTable> = [(DUMMY, dummy)].into();
        let admin = AdminInfo { account: FixedCString::from_text("cutthroat"), name: FixedCString::from_text("hero"), authority: 5, ..AdminInfo::default() };
        context.tables.publish(BootTables {
            skills: skills.into_iter().map(|skill| (skill.vnum, skill)).collect(),
            items: [item(BOW_VNUM, WEAPON_BOW), item(ARROW_VNUM, WEAPON_ARROW)].into(),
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
        let (mut archer, played) = enter_game_as_core_with(&context, "cutthroat").await;
        for skill in [BUFF, UNPAYABLE, TOGGLE] {
            archer.send_chat(chat::CHAT_TYPE_TALKING, &format!("/setskill {skill} 1")).await.unwrap();
        }
        // The toggle skill runs from the start; its look tells that everything before has arrived.
        archer.send_use_skill(TOGGLE, 0).await.unwrap();
        let vitals = context.world.player_snapshots().into_iter().find(|player| player.vid == played.vid).expect("in the game").vitals;
        let mut scene = Self { archer, watcher, archer_vid: played.vid, vitals, dummy };
        while !scene.next_look().await.iter().all(|flags| flags & 1 << 11 != 0) {}
        scene.vitals.revive(100, LONG);
        scene
    }

    /// The affect flags of the next look of the archer, as it and the onlooker are told.
    async fn next_look(&mut self) -> [u32; 2] {
        let mut looks = [0; 2];
        for (look, connection) in looks.iter_mut().zip([&mut self.archer, &mut self.watcher]) {
            *look = wait_for_event(connection, |event| match event {
                ServerEvent::CharacterUpdated(update) if update.vid == self.archer_vid => Some(update.affect_flag[0]),
                _ => None,
            })
            .await;
        }
        looks
    }

    /// The next look everybody gets is (or is not) the half invisible one, and the character can (or cannot) be hurt.
    async fn everybody_sees_the_protection(&mut self, is_on: bool) {
        assert_eq!(self.next_look().await.map(|flags| flags & PROTECTION_BIT != 0), [is_on; 2]);
        assert_eq!(self.vitals.is_protected(), is_on);
        assert_eq!(self.vitals.take_damage(1).is_none(), is_on);
    }

    async fn archer_moves(&mut self, function: u32) {
        self.archer.send_move(function as u8, 0, 0, 1000, 1000, 1).await.unwrap();
    }
}

#[tokio::test]
async fn a_swing_ends_the_protection_even_when_it_hits_nobody() {
    let mut scene = Scene::new().await;
    scene.archer_moves(FUNC_COMBO).await;
    scene.everybody_sees_the_protection(false).await;
}

#[tokio::test]
async fn an_arrow_ends_the_protection() {
    let mut scene = Scene::new().await;
    scene.archer.send_fly_targeting(scene.dummy, 0, 0).await.unwrap();
    scene.archer.send_shoot(0).await.unwrap();
    scene.everybody_sees_the_protection(false).await;
}

#[tokio::test]
async fn a_skill_ends_the_protection_even_a_buff_and_one_that_cannot_be_paid() {
    for skill in [BUFF, UNPAYABLE] {
        let mut scene = Scene::new().await;
        scene.archer.send_use_skill(skill, 0).await.unwrap();
        scene.everybody_sees_the_protection(false).await;
    }
}

#[tokio::test]
async fn walking_a_skill_motion_and_switching_a_skill_off_keep_the_protection() {
    let mut scene = Scene::new().await;
    scene.archer_moves(FUNC_MOVE).await;
    scene.archer_moves(FUNC_SKILL | 1).await;
    // Switching the skill off brings the next look.
    scene.archer.send_use_skill(TOGGLE, 0).await.unwrap();
    scene.everybody_sees_the_protection(true).await;
}
