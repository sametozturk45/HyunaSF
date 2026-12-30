//! Unit tests of `src/game/src/world.rs`; compiled into that module as its `tests` child.

use super::*;

fn world() -> Arc<World> {
    Arc::new(World::default())
}

fn drain(inbox: &mut UnboundedReceiver<Vec<u8>>) -> Vec<Vec<u8>> {
    std::iter::from_fn(|| inbox.try_recv().ok()).collect()
}

#[test]
fn players_in_sight_see_each_other_when_one_joins() {
    let world = world();
    let (_first, mut first_inbox) = world.join(1, "p1", 1, 0, 0, b"first".to_vec());
    let (_second, mut second_inbox) = world.join(2, "p2", 1, 100, 100, b"second".to_vec());
    assert_eq!(drain(&mut first_inbox), [b"second".to_vec()]);
    assert_eq!(drain(&mut second_inbox), [b"first".to_vec()]);
}

#[test]
fn players_far_away_or_on_another_map_do_not_see_each_other() {
    let world = world();
    let (_first, mut first_inbox) = world.join(1, "p1", 1, 0, 0, b"first".to_vec());
    let (_far, _far_inbox) = world.join(2, "p2", 1, VISIBLE_DISTANCE + 1, 0, b"far".to_vec());
    let (_other_map, _other_inbox) = world.join(3, "p3", 2, 0, 0, b"other map".to_vec());
    assert!(drain(&mut first_inbox).is_empty());
}

#[test]
fn walking_shows_the_step_to_players_in_sight_only() {
    let world = world();
    let (walker, mut walker_inbox) = world.join(1, "p1", 1, 0, 0, b"walker".to_vec());
    let (_near, mut near_inbox) = world.join(2, "p2", 1, 500, 0, b"near".to_vec());
    let (_far, mut far_inbox) = world.join(3, "p3", 1, 90_000, 0, b"far".to_vec());
    drain(&mut walker_inbox);
    drain(&mut near_inbox);
    walker.moved(1, 600, 0, b"step", b"walker".to_vec());
    assert_eq!(drain(&mut near_inbox), [b"step".to_vec()]);
    assert!(drain(&mut far_inbox).is_empty());
    assert!(drain(&mut walker_inbox).is_empty(), "the walker does not get its own step back");
}

#[test]
fn a_player_that_joins_later_sees_a_walker_where_it_stands_now() {
    let world = world();
    let (walker, _walker_inbox) = world.join(1, "p1", 1, 0, 0, b"walker at the start".to_vec());
    walker.moved(1, 600, 0, b"step", b"walker after the step".to_vec());
    let (_late, mut late_inbox) = world.join(2, "p2", 1, 500, 0, b"late".to_vec());
    assert_eq!(drain(&mut late_inbox), [b"walker after the step".to_vec()]);
}

#[test]
fn walking_into_and_out_of_sight_adds_and_removes_the_characters() {
    let world = world();
    let (walker, mut walker_inbox) = world.join(1, "p1", 1, 0, 0, b"walker".to_vec());
    let (_other, mut other_inbox) = world.join(2, "p2", 1, 2 * VISIBLE_DISTANCE, 0, b"other".to_vec());
    assert!(drain(&mut walker_inbox).is_empty());
    // The walker comes into sight.
    walker.moved(1, VISIBLE_DISTANCE, 0, b"step", b"walker".to_vec());
    assert_eq!(drain(&mut walker_inbox), [b"other".to_vec()]);
    assert_eq!(drain(&mut other_inbox), [b"walker".to_vec()]);
    // And leaves again.
    walker.moved(1, -VISIBLE_DISTANCE - 1, 0, b"step", b"walker".to_vec());
    assert_eq!(drain(&mut walker_inbox), [removal_packet(2)]);
    assert_eq!(drain(&mut other_inbox), [removal_packet(1)]);
}

#[test]
fn leaving_removes_the_character_for_those_who_saw_it() {
    let world = world();
    let (leaver, _leaver_inbox) = world.join(1, "p1", 1, 0, 0, b"leaver".to_vec());
    let (_watcher, mut watcher_inbox) = world.join(2, "p2", 1, 10, 10, b"watcher".to_vec());
    let (_stranger, mut stranger_inbox) = world.join(3, "p3", 2, 10, 10, b"stranger".to_vec());
    drain(&mut watcher_inbox);
    drop(leaver);
    assert_eq!(drain(&mut watcher_inbox), [removal_packet(1)]);
    assert!(drain(&mut stranger_inbox).is_empty());
    assert_eq!(world.player_count(), 2);
}

#[test]
fn refreshing_the_view_resends_the_neighbourhood_to_the_player_and_the_look_to_the_others() {
    let world = world();
    let (_hero, mut hero_inbox) = world.join(1, "hero", 1, 0, 0, b"hero".to_vec());
    let (_friend, mut friend_inbox) = world.join(2, "friend", 1, 50, 0, b"friend".to_vec());
    world.spawn_non_player(3, 1, 80, 0, b"wolf".to_vec());
    world.spawn_non_player(4, 1, 90_000, 0, b"far wolf".to_vec());
    drain(&mut hero_inbox);
    drain(&mut friend_inbox);
    world.refresh_view(1, b"reborn".to_vec());
    let hero_got = drain(&mut hero_inbox);
    assert_eq!(hero_got[0], b"reborn".to_vec(), "its own removal and look come first");
    assert!(hero_got.contains(&b"friend".to_vec()) && hero_got.contains(&b"wolf".to_vec()), "the neighbourhood again");
    assert!(!hero_got.contains(&b"far wolf".to_vec()));
    assert_eq!(drain(&mut friend_inbox), [b"reborn".to_vec()]);
}

#[test]
fn speech_reaches_the_whole_map_including_the_speaker() {
    let world = world();
    let (speaker, mut speaker_inbox) = world.join(1, "p1", 1, 0, 0, b"speaker".to_vec());
    let (_listener, mut listener_inbox) = world.join(2, "p2", 1, 50_000, 0, b"listener".to_vec());
    let (_elsewhere, mut elsewhere_inbox) = world.join(3, "p3", 2, 0, 0, b"elsewhere".to_vec());
    drain(&mut speaker_inbox);
    drain(&mut listener_inbox);
    speaker.say_on_map(b"hello");
    assert_eq!(drain(&mut speaker_inbox), [b"hello".to_vec()]);
    assert_eq!(drain(&mut listener_inbox), [b"hello".to_vec()], "a far listener on the same map still hears it");
    assert!(drain(&mut elsewhere_inbox).is_empty());
}

#[test]
fn a_new_look_goes_to_the_watchers_and_to_newcomers() {
    let world = world();
    let (changer, _inbox) = world.join(1, "p1", 1, 0, 0, b"old look".to_vec());
    let (_watcher, mut watcher_inbox) = world.join(2, "p2", 1, 10, 0, b"watcher".to_vec());
    drain(&mut watcher_inbox);
    changer.appearance_changed(b"update", b"new look".to_vec());
    assert_eq!(drain(&mut watcher_inbox), [b"update".to_vec()]);
    let (_newcomer, mut newcomer_inbox) = world.join(3, "p3", 1, 20, 0, b"newcomer".to_vec());
    assert!(drain(&mut newcomer_inbox).contains(&b"new look".to_vec()));
}

#[test]
fn a_player_is_found_by_name_but_not_the_asker() {
    let world = world();
    let (_hyuna, _inbox) = world.join(1, "Hyuna", 1, 100, 200, Vec::new());
    let (_nova, _other) = world.join(2, "Nova", 1, 300, 400, Vec::new());
    assert_eq!(world.place_of_named("nova", 1), Some(MapPlace { map_index: 1, x: 300, y: 400 }), "names ignore the case");
    assert_eq!(world.place_of_named("Hyuna", 1), None, "the asker is left out");
    assert_eq!(world.place_of_named("Nobody", 1), None);
    assert_eq!(world.character_named("nova", 1), None, "nobody told the world which character it is yet");
    world.attach_player_id(1, 900);
    world.attach_player_id(2, 901);
    assert_eq!(world.character_named("nova", 1), Some((901, "Nova".to_string())), "the name as it is written");
    assert_eq!(world.character_named("Hyuna", 1), None, "the asker is left out");
}

#[test]
fn steps_take_the_pace_of_the_walk_or_the_default_pace() {
    // A step 150 ms after the previous one is part of the same walk: that is how long it takes.
    assert_eq!(move_duration(100.0, 1_150, Some(1_000)), 150);
    // The first step, or one after a pause: the distance at 300 units a second.
    assert_eq!(move_duration(300.0, 5_000, Some(1_000)), 1_000);
    assert_eq!(move_duration(150.0, 5_000, None), 500);
    // The client clock wrapping around does not produce nonsense.
    assert_eq!(move_duration(300.0, 100, Some(u32::MAX - 49)), 150);
}

#[test]
fn sight_works_across_the_borders_of_the_index_cells_and_through_the_zero_point() {
    let world = world();
    let (_hero, mut inbox) = world.join(1, "hero", 1, -5, -5, b"hero".to_vec());
    // A monster on the other side of the zero point and one in the next cell, both within sight.
    world.spawn_non_player(2, 1, 5, 5, b"near".to_vec());
    world.spawn_non_player(3, 1, VISIBLE_DISTANCE - 10, 0, b"next cell".to_vec());
    // One that is too far, just beyond the border.
    world.spawn_non_player(4, 1, VISIBLE_DISTANCE + 100, 0, b"far".to_vec());
    assert_eq!(drain(&mut inbox), [b"near".to_vec(), b"next cell".to_vec()]);
    // The far one walks into sight across the border: the hero is told.
    world.move_non_player(4, VISIBLE_DISTANCE - 20, 0, b"step", b"far, now near".to_vec());
    assert_eq!(drain(&mut inbox), [b"far, now near".to_vec()]);
    // And out of it again.
    world.move_non_player(4, 3 * VISIBLE_DISTANCE, 0, b"step", b"gone".to_vec());
    assert_eq!(drain(&mut inbox), [removal_packet(4)]);
    assert_eq!(world.non_player_count(), 3);
    assert_eq!(world.player_count(), 1);
}

#[test]
fn a_player_in_sight_is_found_by_name_with_its_place_and_race() {
    let world = Arc::new(World::default());
    let (_hyuna, _hyuna_inbox) = world.join(1, "Hyuna", 1, 0, 0, Vec::new());
    let (_nova, _nova_inbox) = world.join(2, "Nova", 1, 300, 400, Vec::new());
    let (_far, _far_inbox) = world.join(3, "Far", 1, VISIBLE_DISTANCE * 3, 0, Vec::new());
    world.spawn_non_player(4, 1, 10, 10, Vec::new());
    world.attach_race(2, 5);
    assert_eq!(world.player_in_sight(1, "nova"), Some(SeenPlayer { vid: 2, x: 300, y: 400, race: Some(5), is_riding: false }));
    // The asker itself is in its own sight; its race is unknown until its connection tells it.
    assert_eq!(world.player_in_sight(1, "Hyuna"), Some(SeenPlayer { vid: 1, x: 0, y: 0, race: None, is_riding: false }));
    world.update_riding(2, true);
    assert!(world.player_in_sight(1, "Nova").unwrap().is_riding);
    assert_eq!(world.player_in_sight(1, "Far"), None, "out of sight");
    assert_eq!(world.player_in_sight(1, ""), None, "monsters have no name to be found by");
}

#[test]
fn a_quest_finds_a_player_of_the_wanted_level_class_and_group_on_the_same_map() {
    let world = world();
    let mut random = fastrand::Rng::with_seed(1);
    let warrior_of_group_one = CharacterJob::Warrior.quest_condition_bit(1);
    assert_eq!(warrior_of_group_one, 16, "COND_WARRIOR_1 of the quest library");
    let search = PlayerSearch { except_vid: 1, map_index: 1, minimum_level: 5, maximum_level: 100, job_conditions: warrior_of_group_one };
    let mut members = Vec::new();
    // The asker fits too but is never found; the others miss one condition each.
    for (vid, map_index, race, level, skill_group) in [(1, 1, 0, 30, 1), (2, 2, 0, 30, 1), (3, 1, 1, 30, 1), (4, 1, 0, 4, 1), (5, 1, 0, 30, 2)] {
        members.push(world.join(vid, "p", map_index, 0, 0, Vec::new()));
        world.attach_race(vid, race);
        world.update_progress(vid, PlayerProgress { level, skill_group });
    }
    assert_eq!(world.find_player(&search, &mut random), None);
    // A warrior woman, far away on the same map.
    members.push(world.join(6, "p", 1, 90_000, 0, Vec::new()));
    world.attach_race(6, 4);
    world.update_progress(6, PlayerProgress { level: 5, skill_group: 1 });
    assert_eq!(world.find_player(&search, &mut random), Some(6));
    assert!(world.find_player(&PlayerSearch { job_conditions: 0, ..search }, &mut random).is_some(), "0 accepts every class");
    assert_eq!(world.place_of_player(6), Some(PlayerPlace { map_index: 1, x: 90_000, y: 0, race: Some(4) }));
}

#[test]
fn only_players_have_a_player_place() {
    let world = world();
    world.spawn_non_player(3, 1, 80, 0, b"wolf".to_vec());
    assert_eq!(world.place_of_player(3), None);
    assert_eq!(world.place_of_player(99), None);
}

#[test]
fn a_walking_player_is_on_its_way_and_a_standing_one_is_not() {
    let world = Arc::new(World::default());
    let (walker, _inbox) = world.join(1, "walker", 1, 0, 0, b"walker".to_vec());
    world.attach_vitals(1, Arc::new(Vitals::new(1, 1)), DefenderProfile::new(0, 0));
    walker.walked(1, 0, 90, b"step", b"walker".to_vec(), WalkPath { from: (0, 0), started_ms: 1_000, duration_ms: 200 });
    let snapshot = world.player_snapshots().remove(0);
    assert_eq!((snapshot.current_position(1_100), snapshot.current_position(1_200)), ((0, 45), (0, 90)));
    assert_eq!(snapshot.heading(1_100), Some(Heading { direction: (0.0, 1.0), speed: 450.0 }));
    assert!(snapshot.heading(1_359).is_some(), "the next step may be reported a moment late");
    assert_eq!(snapshot.heading(1_360), None);

    walker.moved(1, 0, 90, b"stop", b"walker".to_vec());
    let snapshot = world.player_snapshots().remove(0);
    assert_eq!((snapshot.current_position(1_100), snapshot.heading(1_100)), ((0, 90), None));
}

#[test]
fn a_character_is_found_by_its_database_number_while_it_is_in_the_game() {
    let world = world();
    let (member, _inbox) = world.join(1, "p1", 1, 0, 0, b"first".to_vec());
    assert!(!world.notify_player_id(900, PlayerEvent::ResetAllData), "nobody told the world yet");
    world.attach_player_id(1, 900);
    let (sender, mut events) = unbounded_channel();
    world.attach_events(1, sender);
    assert!(world.notify_player_id(900, PlayerEvent::ResetAllData));
    assert!(matches!(events.try_recv(), Ok(PlayerEvent::ResetAllData)));
    assert!(!world.notify_player_id(901, PlayerEvent::ResetAllData));
    drop(member);
    assert!(!world.notify_player_id(900, PlayerEvent::ResetAllData));
}

#[test]
fn a_line_for_all_reaches_every_map_and_counts_only_players() {
    let world = world();
    let (_first, mut first_inbox) = world.join(1, "p1", 1, 0, 0, b"first".to_vec());
    let (_second, mut second_inbox) = world.join(2, "p2", 2, 90_000, 0, b"second".to_vec());
    world.spawn_non_player(3, 1, 0, 0, b"a dog".to_vec());
    drain(&mut first_inbox);
    assert_eq!(world.send_to_all(b"hello"), 2);
    assert_eq!((drain(&mut first_inbox), drain(&mut second_inbox)), (vec![b"hello".to_vec()], vec![b"hello".to_vec()]));
}
