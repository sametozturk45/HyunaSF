//! Unit tests of `src/client/app/src/game/world_state.rs`; compiled into that module as its `tests` child.

use hyunasf_client::events::QuickSlotContent;
use hyunasf_protocol::generated::game_to_client::{CharacterAdd, CharacterAdditionalInfo, CharacterUpdate, Move};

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
    assert_eq!((monster.attack_cue, monster.position), (Some(AttackCue { motion: AttackMotion::Normal, sequence: 2, pass_count: 0 }), Vec2::new(120.0, 0.0)));
    // The played character's own swings come from the client.
    world.begin_player_attack(AttackMotion::Combo(14), 0);
    assert_eq!(world.player_actor().unwrap().attack_cue, Some(AttackCue { motion: AttackMotion::Combo(14), sequence: 1, pass_count: 0 }));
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
    assert_eq!(world.target(), Some(TargetStatus { vid: 7, health: None, elements: [0; 6] }));
    world.apply(ServerEvent::TargetUpdated { vid: 7, hit_points_percent: 40, hit_points: 48, maximum_hit_points: 120, elements: [0, 0, 1, 0, 0, 0] }, 0.0);
    world.apply(ServerEvent::TargetUpdated { vid: 8, hit_points_percent: 90, hit_points: 9, maximum_hit_points: 10, elements: [9; 6] }, 0.0);
    world.select_target(Some(7));
    assert_eq!(world.target().unwrap().health, Some(TargetHealth { percent: 40, hit_points: 48, maximum_hit_points: 120 }));
    assert_eq!(world.target().unwrap().elements, [0, 0, 1, 0, 0, 0]);
    world.apply(ServerEvent::Died { vid: 7 }, 0.0);
    assert_eq!(world.target().unwrap().health, Some(TargetHealth { percent: 0, hit_points: 0, maximum_hit_points: 120 }));
    assert_eq!(world.target().unwrap().hit_points_percent(), Some(0));
    // Another target starts without the elements of the one before.
    world.select_target(Some(8));
    assert_eq!(world.target().unwrap().elements, [0; 6]);
    world.select_target(Some(7));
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
    // The argument says how often to go through the repeated part of the motion; its higher bits say something else.
    let repeated_shot = Move { header: 3, func: FUNC_SKILL as u8 | 16, arg: SKILL_MOVING_FLAG | 5, rot: 0, vid: 7, x: 120, y: 0, time: 0, duration: 0 };
    world.apply(ServerEvent::CharacterMoved(repeated_shot), 2.0);
    assert_eq!(world.actor(7).unwrap().attack_cue, Some(AttackCue { motion: AttackMotion::Skill(50 + 16), sequence: 2, pass_count: 5 }));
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
    // Somebody out of sight, and an emotion for two with somebody out of sight, change nothing; none of it is talk.
    world.apply(command("clap 99 0"), 0.0);
    world.apply(command("kiss 7 8"), 0.0);
    assert_eq!(world.actor(7).unwrap().emotion_cue.map(|cue| cue.sequence), Some(3));
    assert_eq!(world.chat_lines().count(), 0);
}

/// A player of `race` standing at a place.
fn added_player(vid: u32, race: u32, x: i32, y: i32) -> ServerEvent {
    ServerEvent::CharacterAdded(CharacterAdd { header: 1, vid, angle: 90.0, x, y, z: 0, kind: CHAR_TYPE_PC as u8, race_num: race, moving_speed: 100, attack_speed: 100, state_flag: 0, affect_flag: [0; 2] })
}

fn command(text: &str) -> ServerEvent {
    ServerEvent::Chat(hyunasf_client::events::ChatMessage { kind: CHAT_TYPE_COMMAND as u8, speaker_vid: 0, text: text.into() })
}

#[test]
fn an_emotion_for_two_leads_the_asker_to_its_partner_and_both_play_their_part() {
    let mut world = WorldState::default();
    // A sura (race 2) asks a shaman (race 3) standing 550 cm north of it.
    world.apply(added_player(7, 2, 1000, 1000), 0.0);
    world.apply(added_player(8, 3, 1000, 1550), 0.0);
    world.apply(command("slap 7 8"), 10.0);
    assert!(world.is_meeting_for_emotion(7) && world.is_meeting_for_emotion(8));
    assert!(!world.is_meeting_for_emotion(9));

    // Half a second passes before the first step; meanwhile neither follows a move packet.
    world.advance(10.4);
    world.apply(moved(8, FUNC_MOVE, 5000, 5000, 1000), 10.4);
    assert_eq!(world.actor(7).unwrap().movement, None);
    assert_eq!(world.actor(8).unwrap().movement, None);

    // The asker runs to the place 100 cm in front of its partner (450 cm at 450 cm a second).
    world.advance(10.5);
    let walk = world.actor(7).unwrap().movement.expect("the asker walks");
    assert_eq!((walk.to, walk.duration_seconds), (Vec2::new(1000.0, 1450.0), 1.0));
    world.advance(11.0);
    assert_eq!(world.actor(7).unwrap().position, Vec2::new(1000.0, 1225.0));
    assert_eq!(world.actor(7).unwrap().emotion_cue, None);

    // There the two turn to each other and play the motion made for the other one's job.
    world.advance(11.5);
    let (asker, partner) = (world.actor(7).unwrap(), world.actor(8).unwrap());
    assert_eq!((asker.position, asker.movement, asker.facing_degrees), (Vec2::new(1000.0, 1450.0), None, facing_of_direction(Vec2::Y)));
    assert_eq!((partner.position, partner.facing_degrees), (Vec2::new(1000.0, 1550.0), facing_of_direction(Vec2::NEG_Y)));
    assert_eq!(asker.emotion_cue.map(|cue| cue.motion_name), Some(motion_name::SLAP_HIT_WITH_WARRIOR + 3));
    assert_eq!(partner.emotion_cue.map(|cue| cue.motion_name), Some(motion_name::SLAP_HURT_WITH_WARRIOR + 2));
    assert!(!world.is_meeting_for_emotion(7) && !world.is_meeting_for_emotion(8));

    // Afterwards both walk again as they are told.
    world.apply(moved(8, FUNC_MOVE, 5000, 5000, 1000), 12.0);
    assert!(world.actor(8).unwrap().is_moving());
}

#[test]
fn an_asker_near_its_place_is_put_there_and_a_meeting_ends_with_either_one() {
    let mut world = WorldState::default();
    world.begin(player(7));
    world.apply(added_player(7, 0, 0, 0), 0.0);
    world.apply(added_player(8, 1, 150, 0), 0.0);
    // The played character is led like anybody else: 50 cm from its place it is put there at once.
    world.apply(command("kiss 7 8"), 0.0);
    world.advance(0.5);
    let asker = world.actor(7).unwrap();
    assert_eq!((asker.position, asker.movement), (Vec2::new(50.0, 0.0), None));
    assert_eq!(asker.emotion_cue.map(|cue| cue.motion_name), Some(motion_name::KISS_WITH_WARRIOR + 1));
    assert_eq!(world.actor(8).unwrap().emotion_cue.map(|cue| cue.motion_name), Some(motion_name::KISS_WITH_WARRIOR));

    // While a meeting lasts a second one with either of the two is not begun.
    world.apply(added_player(9, 2, 0, 900), 1.0);
    world.apply(command("french_kiss 8 7"), 1.0);
    world.apply(command("slap 9 7"), 1.0);
    assert!(world.is_meeting_for_emotion(8) && !world.is_meeting_for_emotion(9));
    // The partner leaves: the meeting is over and nothing more is played.
    world.apply(ServerEvent::CharacterRemoved { vid: 7 }, 1.2);
    world.advance(2.0);
    assert!(!world.is_meeting_for_emotion(8));
    assert_eq!(world.actor(8).unwrap().emotion_cue.map(|cue| cue.sequence), Some(1));

    // Monsters and oneself are nobody to show an emotion with.
    world.apply(added(20, CHAR_TYPE_MONSTER, 0, 0), 2.0);
    world.apply(command("kiss 8 20"), 2.0);
    world.apply(command("kiss 8 8"), 2.0);
    assert!(!world.is_meeting_for_emotion(8));
}

/// What the server sends of a player who mounted (or, with 0, dismounted): it appears anew.
fn apply_reappearance(world: &mut WorldState, vid: u32, x: i32, y: i32, mount_vnum: u32, now: f64) {
    world.apply(added_player(vid, 3, x, y), now);
    world.apply(ServerEvent::CharacterDescribed(Box::new(CharacterAdditionalInfo { vid, part: [11, 12, 0, 0, 0], mount_vnum, ..CharacterAdditionalInfo::default() })), now);
    world.apply(ServerEvent::CharacterUpdated(Box::new(CharacterUpdate { vid, part: [11, 12, 0, 0, 0], moving_speed: 130, attack_speed: 100, mount_vnum, ..CharacterUpdate::default() })), now);
}

#[test]
fn mounting_does_not_disturb_what_a_player_is_doing() {
    let mut world = WorldState::default();
    apply_reappearance(&mut world, 7, 0, 0, 0, 0.0);
    assert!(!world.actor(7).unwrap().is_riding());
    world.select_target(Some(7));
    world.apply(command("clap 7 0"), 0.0);
    world.apply(moved(7, FUNC_MOVE, 1000, 0, 1000), 0.0);
    world.advance(0.5);
    let before = world.actor(7).unwrap().clone();
    assert!(before.is_moving() && before.emotion_cue.is_some());

    // Between its old and its new look the player keeps the old one.
    world.apply(added_player(7, 3, 1000, 0), 0.5);
    assert_eq!(world.actor(7).unwrap().parts, before.parts);
    apply_reappearance(&mut world, 7, 1000, 0, 20_114, 0.5);
    let after = world.actor(7).unwrap();
    assert_eq!((after.mount_vnum, after.moving_speed), (20_114, 130));
    assert_eq!((after.position, after.facing_degrees, after.movement, after.emotion_cue), (before.position, before.facing_degrees, before.movement, before.emotion_cue));
    assert_eq!(world.target().map(|target| target.vid), Some(7));
    world.advance(2.0);
    assert_eq!(world.actor(7).unwrap().position, Vec2::new(1000.0, 0.0));

    // One who stands is where the server says.
    apply_reappearance(&mut world, 7, 400, 300, 0, 3.0);
    assert_eq!((world.actor(7).unwrap().position, world.actor(7).unwrap().mount_vnum), (Vec2::new(400.0, 300.0), 0));
}

#[test]
fn a_player_who_left_and_comes_back_starts_afresh() {
    let mut world = WorldState::default();
    apply_reappearance(&mut world, 7, 0, 0, 20_114, 0.0);
    world.apply(ServerEvent::Died { vid: 7 }, 1.0);
    world.apply(ServerEvent::CharacterRemoved { vid: 7 }, 2.0);
    world.apply(added_player(7, 3, 0, 0), 2.0);
    let actor = world.actor(7).unwrap();
    assert!(!actor.is_dead && !actor.is_riding());
}

#[test]
fn shots_go_to_the_targets_in_the_order_they_were_named_and_then_to_the_last() {
    let mut state = WorldState::default();
    state.apply(added(9, 6, 0, 0), 0.0);
    let aim = |target_vid: u32, is_further: bool| ServerEvent::FlightAimed { shooter_vid: 9, target_vid, x: 100, y: 200, is_further };
    assert_eq!(state.take_flight_target(9), None);
    state.apply(aim(1, false), 0.0);
    state.apply(aim(2, true), 0.0);
    let mut shot_at = || state.take_flight_target(9).map(|target| target.vid);
    assert_eq!([shot_at(), shot_at(), shot_at()], [Some(1), Some(2), Some(2)]);
    // A new main target replaces all of them; one who is not in sight aims at nobody.
    state.apply(aim(3, false), 0.0);
    assert_eq!(state.take_flight_target(9), Some(FlightTarget { vid: 3, position: Vec2::new(100.0, 200.0) }));
    state.apply(ServerEvent::FlightAimed { shooter_vid: 10, target_vid: 3, x: 0, y: 0, is_further: false }, 0.0);
    assert_eq!(state.take_flight_target(10), None);
}

#[test]
fn the_bow_range_bonus_of_the_played_character_is_kept() {
    let mut state = WorldState::default();
    state.begin(player(1));
    state.apply(ServerEvent::PointChanged { vid: 1, kind: point_type::BOW_DISTANCE, value: 5 }, 0.0);
    assert_eq!(state.status.bow_distance, 5);
}

#[test]
fn the_deck_of_dragon_stones_at_work_is_the_one_the_server_names() {
    let mut world = WorldState::default();
    let added = |kind: u32| ServerEvent::AffectAdded { kind, apply_on: 0, apply_value: 0, duration_seconds: 60 };
    let removed = |kind: u32| ServerEvent::AffectRemoved { kind, apply_on: 0 };
    world.apply(added(541), 0.0);
    world.apply(added(200), 0.0);
    assert_eq!(world.active_stone_deck(), Some(0), "other effects say nothing about it");
    world.apply(added(542), 0.0);
    world.apply(removed(541), 0.0);
    assert_eq!(world.active_stone_deck(), Some(1), "the end of the old deck does not end the new one");
    world.apply(removed(542), 0.0);
    assert_eq!(world.active_stone_deck(), None);
}

#[test]
fn an_actor_runs_until_it_is_told_to_walk() {
    let mut world = WorldState::default();
    world.apply(added(9, CHAR_TYPE_NPC, 0, 0), 0.0);
    assert!(!world.actor(9).unwrap().walks);
    world.apply(ServerEvent::WalkModeChanged { vid: 9, walks: true }, 0.0);
    world.apply(moved(9, FUNC_MOVE, 500, 0, 1000), 0.0);
    assert!(world.actor(9).unwrap().walks, "it stays that way from one step to the next");
    world.apply(ServerEvent::WalkModeChanged { vid: 9, walks: false }, 0.5);
    assert!(!world.actor(9).unwrap().walks);
    world.apply(ServerEvent::WalkModeChanged { vid: 10, walks: true }, 0.5);
    assert!(world.actor(10).is_none());
}

#[test]
fn everybody_can_see_who_is_in_a_party() {
    let mut world = WorldState::default();
    let ServerEvent::CharacterAdded(player) = added_player(5, 3, 0, 0) else { unreachable!() };
    // The bit is one of several.
    world.apply(ServerEvent::CharacterAdded(CharacterAdd { state_flag: 16 | 4, ..player.clone() }), 0.0);
    assert!(world.actor(5).unwrap().is_in_party);
    world.apply(ServerEvent::CharacterAdded(CharacterAdd { state_flag: 4, ..player }), 0.0);
    assert!(!world.actor(5).unwrap().is_in_party, "it appears anew without one");
    world.apply(ServerEvent::CharacterUpdated(Box::new(CharacterUpdate { vid: 5, state_flag: 16, ..CharacterUpdate::default() })), 0.0);
    assert!(world.actor(5).unwrap().is_in_party);
}
