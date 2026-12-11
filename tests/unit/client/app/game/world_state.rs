//! Unit tests of `src/client/app/src/game/world_state.rs`; compiled into that module as its `tests` child.

use hyunasf_client::events::QuickSlotContent;
use hyunasf_protocol::generated::game_to_client::{CharacterAdd, Move};

use super::*;

fn added(vid: u32, kind: u32, x: i32, y: i32) -> ServerEvent {
    ServerEvent::CharacterAdded(CharacterAdd { header: 1, vid, angle: 90.0, x, y, z: 0, kind: kind as u8, race_num: 101, moving_speed: 100, attack_speed: 100, state_flag: 0, affect_flag: [0; 2] })
}

fn moved(vid: u32, func: u32, x: i32, y: i32, duration: u32) -> ServerEvent {
    ServerEvent::CharacterMoved(Move { header: 3, func: func as u8, arg: 0, rot: 18, vid, x, y, time: 0, duration })
}

fn player(vid: u32) -> PlayedCharacter {
    PlayedCharacter { vid, race: 3, name: "hero".into(), skill_group: 0, x: 0, y: 0 }
}

#[test]
fn facing_and_direction_are_inverse() {
    assert!((direction_of_facing(0.0) - Vec2::Y).length() < 1e-6);
    assert!((direction_of_facing(90.0) - Vec2::X).length() < 1e-6);
    for degrees in [0.0, 45.0, 90.0, 200.0, 355.0] {
        assert!((facing_of_direction(direction_of_facing(degrees)) - degrees).abs() < 1e-3);
    }
}

#[test]
fn actors_appear_walk_and_leave() {
    let mut world = WorldState::default();
    world.apply(added(7, CHAR_TYPE_MONSTER, 1000, 2000), 0.0);
    assert_eq!(world.actor(7).unwrap().kind, ActorKind::Monster);
    // A walk of 400 cm in two seconds, facing 18 * 5 = 90 degrees.
    world.apply(moved(7, FUNC_MOVE, 1400, 2000, 2000), 10.0);
    world.advance(11.0);
    let actor = world.actor(7).unwrap();
    assert_eq!(actor.position, Vec2::new(1200.0, 2000.0));
    assert!(actor.is_moving() && actor.facing_degrees == 90.0);
    world.advance(13.0);
    let actor = world.actor(7).unwrap();
    assert_eq!(actor.position, Vec2::new(1400.0, 2000.0));
    assert!(!actor.is_moving());
    world.apply(ServerEvent::CharacterRemoved { vid: 7 }, 14.0);
    assert_eq!(world.actor_count(), 0);
}

#[test]
fn a_stop_packet_places_the_actor_at_once() {
    let mut world = WorldState::default();
    world.apply(added(7, CHAR_TYPE_MONSTER, 0, 0), 0.0);
    world.apply(moved(7, FUNC_MOVE, 1000, 0, 5000), 0.0);
    world.apply(moved(7, 0, 300, 0, 0), 1.0);
    let actor = world.actor(7).unwrap();
    assert_eq!(actor.position, Vec2::new(300.0, 0.0));
    assert!(!actor.is_moving());
}

#[test]
fn the_played_character_is_moved_by_the_client_not_the_server() {
    let mut world = WorldState::default();
    world.begin(player(5));
    world.apply(added(5, CHAR_TYPE_PC, 100, 100), 0.0);
    world.apply(moved(5, FUNC_MOVE, 900, 900, 1000), 0.0);
    world.advance(1.0);
    assert_eq!(world.actor(5).unwrap().position, Vec2::new(100.0, 100.0));
    world.place_player_actor(Vec2::new(150.0, 100.0), 90.0, true);
    world.advance(2.0);
    let actor = world.actor(5).unwrap();
    assert_eq!(actor.position, Vec2::new(150.0, 100.0));
    assert!(actor.is_moving());
}

#[test]
fn attacks_hits_and_deaths_are_noted() {
    let mut world = WorldState::default();
    world.begin(player(5));
    world.apply(added(5, CHAR_TYPE_PC, 0, 0), 0.0);
    world.apply(added(7, CHAR_TYPE_MONSTER, 100, 0), 0.0);
    assert!(world.actor(7).unwrap().kind.is_attackable() && !world.actor(5).unwrap().kind.is_attackable());
    // The monster swings twice: every swing is a new cue.
    world.apply(moved(7, FUNC_ATTACK, 120, 0, 0), 1.0);
    world.apply(moved(7, FUNC_ATTACK, 120, 0, 0), 2.0);
    let monster = world.actor(7).unwrap();
    assert_eq!((monster.attack_cue, monster.position), (Some(AttackCue { motion: AttackMotion::Normal, sequence: 2 }), Vec2::new(120.0, 0.0)));
    // The played character's own swings come from the client.
    world.begin_player_attack(AttackMotion::Combo(14));
    assert_eq!(world.player_actor().unwrap().attack_cue, Some(AttackCue { motion: AttackMotion::Combo(14), sequence: 1 }));
    // A hit floats a number and makes the victim flinch; a miss only floats.
    world.apply(ServerEvent::Damaged { vid: 7, flag: 1, damage: 30 }, 3.0);
    world.apply(ServerEvent::Damaged { vid: 7, flag: 1, damage: 0 }, 3.5);
    assert_eq!(world.actor(7).unwrap().hit_sequence, 1);
    assert_eq!(world.damage_numbers().map(|number| number.amount).collect::<Vec<_>>(), [30, 0]);
    world.advance(3.0 + DAMAGE_NUMBER_SECONDS + 0.1);
    assert_eq!(world.damage_numbers().count(), 1);
    world.apply(ServerEvent::Died { vid: 7 }, 5.0);
    assert!(world.actor(7).unwrap().is_dead);
}

#[test]
fn the_target_keeps_its_health_until_it_is_gone() {
    let mut world = WorldState::default();
    world.apply(added(7, CHAR_TYPE_MONSTER, 0, 0), 0.0);
    world.select_target(Some(7));
    assert_eq!(world.target(), Some(TargetStatus { vid: 7, health: None }));
    world.apply(ServerEvent::TargetUpdated { vid: 7, hit_points_percent: 40, hit_points: 48, maximum_hit_points: 120 }, 0.0);
    world.apply(ServerEvent::TargetUpdated { vid: 8, hit_points_percent: 90, hit_points: 9, maximum_hit_points: 10 }, 0.0);
    world.select_target(Some(7));
    assert_eq!(world.target().unwrap().health, Some(TargetHealth { percent: 40, hit_points: 48, maximum_hit_points: 120 }));
    world.apply(ServerEvent::Died { vid: 7 }, 0.0);
    assert_eq!(world.target().unwrap().health, Some(TargetHealth { percent: 0, hit_points: 0, maximum_hit_points: 120 }));
    assert_eq!(world.target().unwrap().hit_points_percent(), Some(0));
    world.apply(ServerEvent::CharacterRemoved { vid: 7 }, 0.0);
    assert_eq!(world.target(), None);
}

#[test]
fn interface_commands_are_not_chat() {
    use hyunasf_client::events::ChatMessage;
    let mut world = WorldState::default();
    world.apply(ServerEvent::Chat(ChatMessage { kind: CHAT_TYPE_COMMAND as u8, speaker_vid: 0, text: "CloseRestartWindow".into() }), 0.0);
    world.apply(ServerEvent::Chat(ChatMessage { kind: 0, speaker_vid: 0, text: "hero : hi".into() }), 0.0);
    assert_eq!(world.chat_lines().map(|line| line.text.as_str()).collect::<Vec<_>>(), ["hero : hi"]);
}

#[test]
fn owned_items_are_placed_changed_and_removed_and_every_change_shows_in_the_revision() {
    let mut world = WorldState::default();
    let (bag, worn) = (ItemPlace { window: 1, cell: 3 }, ItemPlace { window: 1, cell: 1084 });
    let stack_of = |count: u16| ItemProperties { count, ..ItemProperties::default() };
    world.apply(ServerEvent::ItemPlaced { place: bag, vnum: 27001, properties: stack_of(5), is_new: true }, 0.0);
    world.apply(ServerEvent::ItemPlaced { place: worn, vnum: 19, properties: stack_of(1), is_new: false }, 0.0);
    assert_eq!(world.take_new_item_places(), [bag], "only the item that arrived as new");
    assert!(world.take_new_item_places().is_empty(), "told once");
    let revision = world.owned_items_revision();
    world.apply(ServerEvent::ItemChanged { place: bag, properties: stack_of(5) }, 0.0);
    world.apply(ServerEvent::ItemChanged { place: ItemPlace { window: 1, cell: 9 }, properties: stack_of(2) }, 0.0);
    world.apply(ServerEvent::ItemRemoved { place: ItemPlace { window: 1, cell: 9 } }, 0.0);
    assert_eq!(world.owned_items_revision(), revision, "nothing changed");
    world.apply(ServerEvent::ItemChanged { place: bag, properties: stack_of(4) }, 0.0);
    assert_eq!(world.owned_item(bag).map(|item| (item.vnum, item.properties.count)), Some((27001, 4)));
    world.apply(ServerEvent::ItemRemoved { place: worn }, 0.0);
    assert_eq!(world.owned_items().map(|item| item.place).collect::<Vec<_>>(), [bag]);
    assert_eq!(world.owned_items_revision(), revision + 2);
}

#[test]
fn ground_items_appear_change_owner_and_vanish() {
    let mut world = WorldState::default();
    world.begin(player(5));
    world.apply(ServerEvent::GroundItemAdded { vid: 20, vnum: 27001, x: 300, y: 0 }, 1.0);
    world.apply(ServerEvent::GroundItemAdded { vid: 21, vnum: MONEY_VNUM, x: 100, y: 0 }, 2.0);
    world.apply(ServerEvent::GroundItemOwned { vid: 21, owner_name: "somebody".into() }, 2.0);
    world.apply(ServerEvent::GroundItemOwned { vid: 20, owner_name: "hero".into() }, 2.0);
    world.apply(ServerEvent::GroundItemOwned { vid: 99, owner_name: "hero".into() }, 2.0);
    // The nearest one counts whoever owns it; only free items and the character's own can be picked up.
    let nearest = world.nearest_ground_item(Vec2::ZERO, 900.0).unwrap();
    assert_eq!((nearest.vid, nearest.appeared_at, world.can_pick_up(nearest)), (21, 2.0, false));
    assert!(world.can_pick_up(world.ground_item(20).unwrap()));
    assert!(world.nearest_ground_item(Vec2::ZERO, 50.0).is_none());
    // Ownership ends: the server sends an empty name.
    world.apply(ServerEvent::GroundItemOwned { vid: 21, owner_name: String::new() }, 3.0);
    assert!(world.can_pick_up(world.ground_item(21).unwrap()));
    world.apply(ServerEvent::GroundItemRemoved { vid: 21 }, 4.0);
    assert_eq!(world.ground_items().map(|item| item.vid).collect::<Vec<_>>(), [20]);
}

#[test]
fn the_client_names_what_the_server_does_not_describe() {
    let mut world = WorldState::default();
    world.apply(added(7, CHAR_TYPE_MONSTER, 0, 0), 0.0);
    assert!(ActorKind::Monster.is_named_by_client() && ActorKind::Stone.is_named_by_client());
    assert!(!ActorKind::Player.is_named_by_client() && !ActorKind::NonPlayer.is_named_by_client());
    world.name_actor(7, "Aç Kurt");
    world.name_actor(8, "nobody");
    assert_eq!(world.actor(7).unwrap().name, "Aç Kurt");
    world.add_notice("note".into(), 1.0);
    assert_eq!(world.chat_lines().map(|line| (line.kind, line.text.as_str())).collect::<Vec<_>>(), [(CHAT_TYPE_INFO as u8, "note")]);
}

#[test]
fn points_of_the_played_character_are_kept() {
    let mut world = WorldState::default();
    world.begin(player(5));
    world.apply(ServerEvent::PointChanged { vid: 5, kind: point_type::HIT_POINTS, value: 640 }, 0.0);
    world.apply(ServerEvent::PointChanged { vid: 9, kind: point_type::HIT_POINTS, value: 1 }, 0.0);
    world.apply(ServerEvent::PointChanged { vid: 5, kind: 200, value: 3 }, 0.0);
    assert_eq!(world.status.hit_points, 640);
}

#[test]
fn skill_ranks_and_the_skill_group_follow_what_the_server_says() {
    let mut state = WorldState::default();
    state.begin(PlayedCharacter { skill_group: 1, ..player(7) });
    assert_eq!((state.skill_group(), state.skill_rank(61)), (1, SkillRank::default()), "nothing said yet: untrained");
    let mut ranks = vec![SkillRank::default(); 255];
    ranks[61] = SkillRank { master_type: 1, level: 22 };
    state.apply(ServerEvent::SkillRanks(ranks), 0.0);
    state.apply(ServerEvent::SkillGroupChanged(2), 0.0);
    assert_eq!((state.skill_group(), state.skill_rank(61), state.skill_rank(62), state.skill_rank(9000)), (2, SkillRank { master_type: 1, level: 22 }, SkillRank::default(), SkillRank::default()));
    // Another character starts without the one before's skills.
    state.begin(player(8));
    assert_eq!((state.skill_group(), state.skill_rank(61)), (0, SkillRank::default()));
}

#[test]
fn a_skill_of_another_player_names_its_motion() {
    let mut world = WorldState::default();
    world.begin(player(5));
    world.apply(added(7, CHAR_TYPE_PC, 100, 0), 0.0);
    // The function is the skill flag with the motion index in its low bits: index 27 is the second skill of a master.
    world.apply(moved(7, FUNC_SKILL | 27, 120, 0, 0), 1.0);
    let actor = world.actor(7).unwrap();
    assert_eq!((actor.attack_cue.map(|cue| cue.motion), actor.position, actor.is_moving()), (Some(AttackMotion::Skill(50 + 27)), Vec2::new(120.0, 0.0), false));
}

#[test]
fn the_visible_conditions_of_an_actor_come_with_it_and_follow_its_updates() {
    let mut world = WorldState::default();
    world.apply(ServerEvent::CharacterAdded(CharacterAdd { header: 1, vid: 5, angle: 0.0, x: 0, y: 0, z: 0, kind: CHAR_TYPE_PC as u8, race_num: 3, moving_speed: 100, attack_speed: 100, state_flag: 0, affect_flag: [1 << affect_bit::GAME_MASTER, 1] }), 0.0);
    world.apply(added(6, CHAR_TYPE_PC, 0, 0), 0.0);
    let (marked, plain) = (world.actor(5).unwrap(), world.actor(6).unwrap());
    assert!(marked.has_affect(affect_bit::GAME_MASTER) && marked.has_affect(32), "bit 32 is the first bit of the second word");
    assert!(!marked.has_affect(1) && !marked.has_affect(64) && !plain.has_affect(affect_bit::GAME_MASTER));
}

#[test]
fn the_quick_slots_follow_what_the_server_says_and_belong_to_one_character() {
    let mut state = WorldState::default();
    state.begin(player(7));
    let (potion, skill) = (QuickSlotContent::Item { cell: 12 }, QuickSlotContent::Skill { skill_slot: 1 });
    state.apply(ServerEvent::QuickSlotSet { position: 0, content: potion }, 0.0);
    state.apply(ServerEvent::QuickSlotSet { position: 4, content: skill }, 0.0);
    assert_eq!((state.quick_slots().content(0), state.quick_slots().content(4)), (Some(potion), Some(skill)));
    state.apply(ServerEvent::QuickSlotsSwapped { first: 0, second: 4 }, 0.0);
    state.apply(ServerEvent::QuickSlotCleared { position: 4 }, 0.0);
    assert_eq!((state.quick_slots().content(0), state.quick_slots().content(4)), (Some(skill), None));
    state.begin(player(8));
    assert_eq!(state.quick_slots().content(0), None);
}

#[test]
fn an_npc_is_shown_with_the_name_of_the_clients_table() {
    assert_eq!(translated_npc_name("Weapon Shop Dealer", 9001, Some("Silah Satıcısı")), "Silah Satıcısı");
    // Only the placeholder is replaced where the server left one.
    assert_eq!(translated_npc_name("Cabbar's @NPCNAME@", 20101, Some("At")), "Cabbar's At");
    // The server's name stays for an NPC the table does not know and for the race the server names itself.
    assert_eq!(translated_npc_name("Stranger", 12345, None), "Stranger");
    assert_eq!(translated_npc_name("Cabbar's shop", SERVER_NAMED_NPC_RACE, Some("Tezgah")), "Cabbar's shop");
}


#[test]
fn a_command_line_about_an_emotion_makes_its_actor_show_it() {
    use hyunasf_client::events::ChatMessage;
    let mut world = WorldState::default();
    world.apply(added(7, CHAR_TYPE_PC, 0, 0), 0.0);
    let command = |text: &str| ServerEvent::Chat(ChatMessage { kind: CHAT_TYPE_COMMAND as u8, speaker_vid: 0, text: text.into() });
    world.apply(command("clap 7 0"), 0.0);
    assert_eq!(world.actor(7).unwrap().emotion_cue, Some(EmotionCue { motion_name: motion_name::CLAP, sequence: 1 }));
    // The same emotion again is a new one to play.
    world.apply(command("clap 7 0"), 0.0);
    world.apply(command("dance2 7 0"), 0.0);
    assert_eq!(world.actor(7).unwrap().emotion_cue, Some(EmotionCue { motion_name: motion_name::DANCE_1 + 1, sequence: 3 }));
    // Somebody out of sight, and an emotion for two (not played yet), change nothing; none of it is talk.
    world.apply(command("clap 99 0"), 0.0);
    world.apply(command("kiss 7 8"), 0.0);
    assert_eq!(world.actor(7).unwrap().emotion_cue.map(|cue| cue.sequence), Some(3));
    assert_eq!(world.chat_lines().count(), 0);
}
