//! Unit tests of `src/game/src/party.rs`; compiled into that module as its `tests` child.

use hyunasf_protocol::generated::game_to_client::Chat;

use super::*;

const NOW: u32 = 1_000_000;

/// The player with character id `player_id`; its VID is ten times that, its name `p<id>`.
fn player(player_id: u32) -> Candidate {
    Candidate { vid: player_id * 10, player_id, name: name_of(player_id), empire: 1, level: 50, has_skill_group: true, hit_points_percent: 100, map_index: 1, x: 1000, y: 1000, ..Candidate::default() }
}

fn name_of(player_id: u32) -> PlayerName {
    PlayerName::from_text(&format!("p{player_id}"))
}

fn leadership(level: u8) -> Leadership {
    Leadership { level, has_experience_item: false }
}

/// What the player reads, in short.
fn seen_by(outcome: &PartyOutcome, vid: u32) -> Vec<String> {
    outcome.deliveries.iter().filter(|delivery| delivery.vid == vid).map(|delivery| describe(&delivery.packet)).collect()
}

fn describe(packet: &[u8]) -> String {
    let mut bytes = packet;
    match packet[0] {
        game_to_client::PARTY_INVITE => format!("invite {}", PartyInvite::decode(&mut bytes).unwrap().leader_vid),
        game_to_client::PARTY_ADD => PartyAdd::decode(&mut bytes).map(|add| format!("add {} '{}'", add.pid, add.name.to_text_lossy())).unwrap(),
        game_to_client::PARTY_LINK => PartyLink::decode(&mut bytes).map(|link| format!("link {} {}", link.pid, link.vid)).unwrap(),
        game_to_client::PARTY_UNLINK => PartyUnlink::decode(&mut bytes).map(|link| format!("unlink {} {}", link.pid, link.vid)).unwrap(),
        game_to_client::PARTY_REMOVE => format!("remove {}", PartyRemove::decode(&mut bytes).unwrap().pid),
        game_to_client::PARTY_PARAMETER => format!("mode {}", PartyParameter::decode(&mut bytes).unwrap().distribute_mode),
        game_to_client::PARTY_UPDATE => PartyUpdate::decode(&mut bytes).map(|state| format!("state {} role {} hp {}", state.pid, state.role, state.percent_hp)).unwrap(),
        game_to_client::CHAT => String::from_utf8_lossy(&packet[<Chat as WireCodec>::WIRE_SIZE..]).into_owned(),
        other => panic!("unexpected packet {other}"),
    }
}

fn state_of(registry: &PartyRegistry, player_id: u32) -> PartyUpdate {
    let leader_id = registry.leader_of(player_id).unwrap();
    registry.parties[&leader_id].state_of(leader_id, player_id).unwrap()
}

fn db_headers(outcome: &PartyOutcome) -> Vec<u8> {
    outcome.frames.iter().map(|(header, _)| *header).collect()
}

fn invite_and_accept(registry: &mut PartyRegistry, leader: &Candidate, guest: &Candidate) -> PartyOutcome {
    registry.invite(leader, guest, NOW);
    registry.answer_invitation(guest, Some(leader), true, NOW + 1)
}

/// A party of player 1 with the players up to `size`.
fn party_of(size: u32) -> PartyRegistry {
    let mut registry = PartyRegistry::default();
    for guest in 2..=size {
        invite_and_accept(&mut registry, &player(1), &player(guest));
    }
    registry
}

/// A beat of the leader that is due for the update of the party.
fn update(registry: &mut PartyRegistry, level: u8, now_ms: u32) -> PartyOutcome {
    registry.beat(&player(1), leadership(level), false, now_ms)
}

#[test]
fn an_accepted_invitation_founds_a_party_and_both_see_each_other() {
    let mut registry = PartyRegistry::default();
    let invited = registry.invite(&player(1), &player(2), NOW);
    assert_eq!((seen_by(&invited, 20), seen_by(&invited, 10)), (vec!["invite 10".to_string()], vec![]));
    let joined = registry.answer_invitation(&player(2), Some(&player(1)), true, NOW + 1);
    let guest_sees = seen_by(&joined, 20);
    assert_eq!(guest_sees, ["add 1 'p1'", "add 2 'p2'", "link 1 10", "link 2 20", "state 1 role 1 hp 100", "state 2 role 0 hp 100", "mode 0"]);
    assert!(seen_by(&joined, 10).ends_with(&["add 2 'p2'".into(), "link 2 20".into(), "state 2 role 0 hp 100".into()]));
    assert_eq!(db_headers(&joined), [game_to_db::PARTY_CREATE, game_to_db::PARTY_ADD, game_to_db::PARTY_SET_MEMBER_LEVEL, game_to_db::PARTY_ADD, game_to_db::PARTY_SET_MEMBER_LEVEL]);
    assert_eq!(joined.affected, [10, 20]);
    assert_eq!((registry.leader_of(1), registry.leader_of(2)), (Some(1), Some(1)));
}

#[test]
fn who_joins_a_party_that_exists_is_announced_in_words() {
    let mut registry = party_of(2);
    let joined = invite_and_accept(&mut registry, &player(1), &player(3));
    assert_eq!(seen_by(&joined, 10)[0], "[LS;839;p3]");
    assert_eq!(seen_by(&joined, 30)[0], "[LS;840;p1]");
    assert_eq!(seen_by(&joined, 20), ["add 3 'p3'", "link 3 30", "state 3 role 0 hp 100"]);
}

#[test]
fn an_invitation_is_refused_for_the_reasons_of_the_original() {
    let mut registry = party_of(2);
    let mut refusal = |inviter: Candidate, guest: Candidate| seen_by(&registry.invite(&inviter, &guest, NOW), inviter.vid);
    assert_eq!(refusal(player(2), player(3)), ["[LS;832]"], "only the leader invites");
    assert_eq!(refusal(player(1), Candidate { block_mode: BlockMode::PARTY_INVITE, ..player(3) }), ["[LS;833;p3]"]);
    assert_eq!(refusal(player(1), Candidate { empire: 2, ..player(3) }), ["[LS;821]"]);
    assert_eq!(refusal(player(1), Candidate { level: 19, ..player(3) }), ["[LS;824]"]);
    assert_eq!(refusal(player(1), Candidate { level: 80, ..player(3) }), Vec::<String>::new(), "thirty levels are allowed");
    assert_eq!(refusal(player(3), player(2)), ["[LS;834;p2]"]);
    assert_eq!(refusal(player(4), player(4)), Vec::<String>::new());
    let mut full = party_of(8);
    assert_eq!(seen_by(&full.invite(&player(1), &player(9), NOW), 10), ["[LS;828]"]);
}

#[test]
fn nobody_invites_itself_into_a_party_of_one() {
    let mut registry = PartyRegistry::default();
    invite_and_accept(&mut registry, &player(1), &player(1));
    assert!(!registry.is_member(1));
}

#[test]
fn a_second_invitation_waits_for_the_answer_to_the_first() {
    let mut registry = PartyRegistry::default();
    registry.invite(&player(1), &player(2), NOW);
    assert_eq!(registry.invite(&player(1), &player(2), NOW + 5), PartyOutcome::default());
}

#[test]
fn a_refused_or_forgotten_invitation_is_reported_to_the_inviter() {
    let mut registry = PartyRegistry::default();
    registry.invite(&player(1), &player(2), NOW);
    assert_eq!(seen_by(&registry.answer_invitation(&player(2), Some(&player(1)), false, NOW), 10), ["[LS;838;p2]"]);
    registry.invite(&player(1), &player(2), NOW);
    assert_eq!(registry.beat(&player(1), leadership(0), false, NOW + ANSWER_TIME_MS - 1), PartyOutcome::default());
    assert!(registry.waits_for_answer(1));
    assert_eq!(seen_by(&registry.beat(&player(1), leadership(0), false, NOW + ANSWER_TIME_MS), 10), ["[LS;838;p2]"]);
    assert!(!registry.waits_for_answer(1));
    assert_eq!(registry.answer_invitation(&player(2), Some(&player(1)), true, NOW), PartyOutcome::default(), "too late");
    assert_eq!(seen_by(&registry.answer_invitation(&player(2), None, true, NOW), 20), ["[LS;668]"]);
}

#[test]
fn an_answer_that_comes_too_late_founds_no_party() {
    let mut registry = PartyRegistry::default();
    registry.invite(&player(1), &player(2), NOW);
    assert_eq!(seen_by(&registry.answer_invitation(&player(2), Some(&player(1)), true, NOW + ANSWER_TIME_MS), 10), ["[LS;838;p2]"]);
    assert!(!registry.is_member(1) && !registry.is_member(2));
}

#[test]
fn the_conditions_are_checked_again_when_the_invitation_is_accepted() {
    let mut registry = party_of(7);
    registry.invite(&player(1), &player(8), NOW);
    registry.invite(&player(1), &player(9), NOW);
    registry.answer_invitation(&player(8), Some(&player(1)), true, NOW);
    let too_many = registry.answer_invitation(&player(9), Some(&player(1)), true, NOW);
    assert_eq!((seen_by(&too_many, 10), seen_by(&too_many, 90)), (vec!["[LS;828]".to_string()], vec!["[LS;831]".to_string()]));
    let mut registry = party_of(2);
    registry.invite(&player(3), &player(4), NOW);
    registry.invite(&player(1), &player(4), NOW);
    registry.answer_invitation(&player(4), Some(&player(1)), true, NOW);
    assert_eq!(seen_by(&registry.answer_invitation(&player(4), Some(&player(3)), true, NOW), 40), ["[LS;837]"]);
}

#[test]
fn a_request_goes_to_the_leader_who_takes_the_asker_in() {
    let mut registry = party_of(2);
    assert_eq!(registry.leader_vid_for_request(&player(2)), Some(10));
    let asked = registry.request(&player(3), Some(&player(1)), NOW);
    assert_eq!((seen_by(&asked, 10), seen_by(&asked, 30)), (vec!["PartyRequest 30".to_string()], vec!["[LS;829;p1]".to_string()]));
    assert_eq!(registry.answer_request(&player(2), &player(3), true, NOW), PartyOutcome::default(), "only who was asked answers");
    registry.answer_request(&player(1), &player(3), true, NOW + 1);
    assert_eq!(registry.leader_of(3), Some(1));
}

#[test]
fn a_request_that_fails_is_denied() {
    let mut registry = party_of(2);
    assert_eq!(seen_by(&registry.request(&player(2), Some(&player(5)), NOW), 20), ["[LS;549]"]);
    assert_eq!(seen_by(&registry.request(&player(3), None, NOW), 30), ["[LS;820]", "PartyRequestDenied"]);
    let blocking = Candidate { block_mode: BlockMode::PARTY_REQUEST, ..player(1) };
    assert_eq!(seen_by(&registry.request(&player(3), Some(&blocking), NOW), 30), ["PartyRequestDenied"]);
    registry.request(&player(3), Some(&player(1)), NOW);
    assert_eq!(seen_by(&registry.answer_request(&player(1), &player(3), false, NOW), 30), ["PartyRequestDenied"]);
    registry.request(&player(3), Some(&player(1)), NOW);
    assert_eq!(seen_by(&registry.beat(&player(3), leadership(0), false, NOW + ANSWER_TIME_MS), 30), ["PartyRequestDenied"]);
    // Somebody without a party can be asked, but takes nobody in.
    registry.request(&player(3), Some(&player(5)), NOW);
    assert_eq!(seen_by(&registry.answer_request(&player(5), &player(3), true, NOW), 30), ["[LS;830]", "PartyRequestDenied"]);
}

#[test]
fn a_member_leaves_and_two_are_too_few_for_a_party() {
    let mut registry = party_of(3);
    let left = registry.remove(&player(3), 3, NOW);
    assert_eq!(seen_by(&left, 30), ["[LS;532]", "remove 3"]);
    assert_eq!(seen_by(&left, 10)[0], "remove 3");
    assert_eq!((left.affected.contains(&30), db_headers(&left)), (true, vec![game_to_db::PARTY_REMOVE]));
    let ended = registry.remove(&player(2), 2, NOW);
    assert_eq!(seen_by(&ended, 10), ["remove 1", "[LS;922]"], "everybody is told its own number");
    assert_eq!(seen_by(&ended, 20), ["remove 2", "[LS;922]"]);
    assert_eq!(db_headers(&ended), [game_to_db::PARTY_DELETE]);
    assert!([1, 2, 3].into_iter().all(|player_id| !registry.is_member(player_id)));
}

#[test]
fn the_leader_takes_members_out_and_ends_the_party_by_leaving() {
    let mut registry = party_of(4);
    assert_eq!(seen_by(&registry.remove(&player(2), 3, NOW), 20), ["[LS;677]"]);
    assert_eq!(seen_by(&registry.remove(&player(1), 3, NOW), 30), ["[LS;675]", "remove 3"]);
    registry.remove(&player(1), 1, NOW);
    assert!([1, 2, 4].into_iter().all(|player_id| !registry.is_member(player_id)));
}

#[test]
fn a_member_who_leaves_the_game_stays_in_the_party() {
    let mut registry = party_of(2);
    let away = registry.leave_game(2, 20, NOW);
    assert_eq!(seen_by(&away, 10)[..2], ["add 2 ''", "unlink 2 20"]);
    assert_eq!(state_of(&registry, 2).percent_hp, HEALTH_UNKNOWN);
    let back = registry.enter(&Candidate { vid: 21, ..player(2) }, NOW);
    assert_eq!(seen_by(&back, 10), ["add 2 'p2'", "link 2 21", "state 2 role 0 hp 100"]);
    // After a warp the new connection may be there before the old one is gone.
    assert_eq!(registry.leave_game(2, 20, NOW), PartyOutcome::default());
    assert_eq!(state_of(&registry, 2).percent_hp, 100);
}

#[test]
fn a_member_on_another_core_has_a_name_but_no_health() {
    let mut registry = party_of(2);
    registry.leave_game(2, 20, NOW);
    let elsewhere = registry.set_name_elsewhere(2, Some(name_of(2)));
    assert_eq!(seen_by(&elsewhere, 10), ["add 2 'p2'", "state 2 role 0 hp 255"]);
    assert_eq!(registry.set_name_elsewhere(2, Some(name_of(2))), PartyOutcome::default());
    assert_eq!(seen_by(&registry.set_name_elsewhere(2, None), 10)[0], "add 2 ''");
    assert_eq!(registry.set_name_elsewhere(7, None), PartyOutcome::default());
}

#[test]
fn roles_depend_on_the_leadership_and_are_counted_anew() {
    let mut registry = party_of(4);
    let attacker = Role::Attacker as u8;
    let mut set = |by: u32, level: u8, member_id: u32, role: u8, is_given: bool| db_headers(&registry.set_role(&player(by), leadership(level), member_id, role, is_given, NOW));
    let changed = vec![game_to_db::PARTY_STATE_CHANGE];
    assert!(set(1, 9, 2, attacker, true).is_empty());
    assert!(set(2, 40, 2, attacker, true).is_empty(), "only the leader gives roles");
    assert_eq!(set(1, 10, 2, attacker, true), changed);
    assert!(set(1, 39, 3, attacker, true).is_empty(), "one attacker");
    assert_eq!(set(1, 40, 3, attacker, true), changed, "two of them from level 40 on");
    assert!(set(1, 40, 2, Role::Tanker as u8, true).is_empty(), "one role at a time");
    // The client names a wrong role when it takes one back: the original lost count then.
    assert_eq!(set(1, 40, 2, Role::Tanker as u8, false), changed);
    assert_eq!(set(1, 40, 4, attacker, true), changed);
    assert!(set(1, 40, 2, attacker, true).is_empty());
    assert!(set(1, 40, 1, attacker, false).is_empty(), "the leader stays the leader");
    assert!(set(1, 40, 2, 9, true).is_empty());
}

#[test]
fn a_role_works_near_the_leader_only() {
    let mut registry = party_of(2);
    let given = registry.set_role(&player(1), leadership(20), 2, Role::Tanker as u8, true, NOW);
    assert!(given.affected.contains(&20));
    // 50 + 1450 * 0.50.
    assert_eq!(registry.bonuses_of(2), Some(RoleBonuses { hit_points: 775, ..RoleBonuses::default() }));
    assert_eq!(state_of(&registry, 2).affects, [12, 0, 775, 0, 0, 0, 0]);
    registry.beat(&Candidate { x: 1000 + 2 * NEAR_DISTANCE, ..player(2) }, leadership(0), false, NOW);
    assert!(update(&mut registry, 20, NOW + UPDATE_INTERVAL_MS).affected.contains(&20));
    assert_eq!(registry.bonuses_of(2), Some(RoleBonuses::default()));
    assert_eq!(state_of(&registry, 2).affects, [0; 7]);
}

#[test]
fn the_bonuses_end_when_the_leader_goes() {
    let mut registry = party_of(3);
    registry.set_role(&player(1), leadership(40), 2, Role::Haste as u8, true, NOW);
    assert_eq!(registry.bonuses_of(2).unwrap().attack_speed, 7);
    assert!(registry.leave_game(1, 10, NOW).affected.contains(&20));
    assert_eq!(registry.bonuses_of(2), Some(RoleBonuses::default()));
}

#[test]
fn role_bonuses_grow_with_the_leadership() {
    let of = |role| RoleBonuses::of(role, 40, true);
    assert_eq!((of(Role::Attacker).attack, of(Role::Tanker).hit_points, of(Role::Buffer).support_seconds), (85, 1862, 61));
    assert_eq!((of(Role::SkillMaster).spell_points, of(Role::Haste).attack_speed, of(Role::Defender).defense), (775, 7, 42));
    assert_eq!(RoleBonuses::of(Role::Attacker, 40, false).attack, 10, "no power without a skill group");
}

#[test]
fn the_party_gives_more_experience_the_more_members_are_near() {
    let mut registry = party_of(3);
    update(&mut registry, 0, NOW + UPDATE_INTERVAL_MS);
    assert_eq!(state_of(&registry, 1).affects[0], 18);
    let with_item = Leadership { level: 0, has_experience_item: true };
    registry.beat(&player(1), with_item, false, NOW + 2 * UPDATE_INTERVAL_MS);
    assert_eq!(state_of(&registry, 1).affects[0], 48);
    let late = update(&mut registry, 0, NOW + LONG_TIME_MS + UPDATE_INTERVAL_MS);
    assert!(seen_by(&late, 20).contains(&"[LS;926]".to_string()));
    assert_eq!(registry.parties[&1].total_experience_bonus(), 23);
    assert!(!seen_by(&update(&mut registry, 0, NOW + LONG_TIME_MS + 2 * UPDATE_INTERVAL_MS), 20).contains(&"[LS;926]".to_string()), "said once");
}

#[test]
fn a_beat_shows_a_changed_health_and_the_places_of_those_far_away() {
    let mut registry = party_of(3);
    let hurt = Candidate { hit_points_percent: 40, ..player(2) };
    assert_eq!(seen_by(&registry.beat(&hurt, leadership(0), false, NOW), 30), ["state 2 role 0 hp 40"]);
    assert_eq!(registry.beat(&hurt, leadership(0), false, NOW), PartyOutcome::default());
    registry.beat(&Candidate { x: 1000 + 2 * POSITION_REPORT_DISTANCE, ..player(3) }, leadership(0), false, NOW);
    let report = registry.beat(&hurt, leadership(0), true, NOW);
    assert_eq!(seen_by(&report, 20), ["state 3 role 0 hp 100"], "the leader stands beside it");
    registry.beat(&Candidate { map_index: 2, x: 90_000, ..player(3) }, leadership(0), false, NOW);
    assert_eq!(registry.beat(&hurt, leadership(0), true, NOW), PartyOutcome::default());
}

#[test]
fn a_new_level_reaches_the_db_service() {
    let mut registry = party_of(2);
    assert_eq!(db_headers(&registry.beat(&Candidate { level: 51, ..player(2) }, leadership(0), false, NOW)), [game_to_db::PARTY_SET_MEMBER_LEVEL]);
}

#[test]
fn a_kill_is_shared_by_level_or_equally_among_those_near_the_monster() {
    let mut registry = party_of(3);
    registry.beat(&Candidate { x: 1000 + 2 * NEAR_DISTANCE, ..player(3) }, leadership(0), false, NOW);
    registry.beat(&Candidate { level: 40, ..player(2) }, leadership(0), false, NOW);
    update(&mut registry, 0, NOW + UPDATE_INTERVAL_MS);
    // The party did all the damage: 1000 and 12 percent for two near members, by the weights 1800 and 1180.
    let shares = registry.share_experience(1000, &[(20, 50)], 1, 1000, 1000);
    assert_eq!(shares, [(10, 676), (20, 443)]);
    registry.set_experience_mode(2, ExperienceMode::Equally);
    assert_eq!(registry.share_experience(1000, &[(20, 50)], 1, 1000, 1000), [(10, 560), (20, 560)]);
    // A stranger gets its own part; the damage of the members counts as one.
    assert_eq!(registry.share_experience(1000, &[(10, 30), (77, 40), (20, 30)], 1, 1000, 1000), [(77, 320), (10, 380), (20, 380)]);
    assert!(registry.share_experience(1000, &[(20, 50)], 2, 1000, 1000).is_empty(), "nobody is near");
}

#[test]
fn without_a_party_a_kill_is_shared_as_before() {
    let damage = [(5, 30), (6, 70)];
    assert_eq!(PartyRegistry::default().share_experience(1000, &damage, 1, 0, 0), crate::experience::split_by_damage(1000, &damage));
}

#[test]
fn the_members_near_the_monster_own_its_items_in_turn() {
    let mut registry = party_of(4);
    registry.beat(&Candidate { x: 1000 + 2 * LOOT_DISTANCE, ..player(3) }, leadership(0), false, NOW);
    let mut next = || registry.next_owner(2, 1, 1000, 1000).map(|(player_id, _)| player_id);
    assert_eq!([next(), next(), next(), next()], [Some(1), Some(2), Some(4), Some(1)]);
    assert_eq!(registry.next_owner(2, 9, 1000, 1000), None);
    assert_eq!(registry.next_owner(8, 1, 1000, 1000), None);
}

#[test]
fn only_a_leader_with_enough_leadership_calls_members() {
    let registry = party_of(3);
    let refused = |by: u32, level: u8, member_vid: u32| registry.summon(&player(by), leadership(level), member_vid).map_err(|outcome| seen_by(&outcome, by * 10));
    assert_eq!(refused(1, 20, 30), Ok(30));
    assert_eq!(refused(1, 19, 30), Err(vec!["[LS;923]".into()]));
    assert_eq!(refused(1, 20, 99), Err(vec!["[LS;685]".into()]));
    assert_eq!(refused(2, 20, 30), Err(vec!["[LS;684]".into()]));
    assert_eq!(refused(1, 20, 10), Err(vec![]));
}

#[test]
fn a_party_of_another_core_follows_its_changes() {
    let mut registry = PartyRegistry::default();
    let mut apply = |header: u8, packet: Vec<u8>| registry.apply_announcement(header, &packet, NOW).unwrap().unwrap();
    apply(db_to_game::PARTY_CREATE, PartyCreate { leader_pid: 1 }.to_wire_bytes());
    for (pid, state) in [(1, 0), (2, 3), (3, 0)] {
        apply(db_to_game::PARTY_ADD, DbPartyAdd { leader_pid: 1, pid, state }.to_wire_bytes());
    }
    apply(db_to_game::PARTY_STATE_CHANGE, PartyStateChange { leader_pid: 1, pid: 3, role: 2, flag: 1 }.to_wire_bytes());
    let entered = registry.enter(&player(3), NOW);
    assert_eq!(seen_by(&entered, 30), ["add 1 ''", "add 2 ''", "add 3 'p3'", "link 3 30", "state 1 role 1 hp 255", "state 2 role 3 hp 255", "state 3 role 2 hp 100", "mode 0"]);
    let removed = registry.apply_announcement(db_to_game::PARTY_REMOVE, &DbPartyRemove { leader_pid: 1, pid: 2 }.to_wire_bytes(), NOW).unwrap().unwrap();
    assert_eq!((seen_by(&removed, 30), removed.frames.len()), (vec!["remove 2".to_string()], 0));
    let deleted = registry.apply_announcement(db_to_game::PARTY_DELETE, &PartyDelete { leader_pid: 1 }.to_wire_bytes(), NOW).unwrap().unwrap();
    assert_eq!(seen_by(&deleted, 30), ["remove 3", "[LS;922]"]);
    assert!(!registry.is_member(3));
    assert!(registry.apply_announcement(db_to_game::BOOT, &[], NOW).is_none());
    assert!(registry.apply_announcement(db_to_game::PARTY_ADD, &[1], NOW).unwrap().is_err());
}

#[test]
fn party_chat_reaches_the_members_and_nobody_without_a_party() {
    let registry = party_of(2);
    let (leader_id, said) = registry.say(2, &chat::chat_packet(chat::CHAT_TYPE_PARTY, 20, 1, "p2 : hi")).unwrap();
    assert_eq!((leader_id, seen_by(&said, 10), seen_by(&said, 20)), (1, vec!["p2 : hi".to_string()], vec!["p2 : hi".to_string()]));
    assert!(registry.say(5, &[]).is_none());
}

#[test]
fn the_quests_of_the_leader_hear_of_a_kill_and_without_a_party_the_own_ones() {
    let mut registry = party_of(3);
    assert_eq!((registry.kill_witness(3, 30), registry.kill_witness(1, 10)), (Some(10), Some(10)));
    assert_eq!(registry.kill_witness(7, 70), Some(70), "no party");
    registry.leave_game(1, 10, NOW);
    assert_eq!(registry.kill_witness(3, 30), None, "the leader is not on this core");
}

#[test]
fn quests_ask_who_is_near_on_the_map_and_how_far_the_members_are() {
    let mut registry = party_of(3);
    registry.beat(&Candidate { map_index: 2, level: 40, ..player(2) }, leadership(0), false, NOW);
    registry.beat(&Candidate { level: 61, ..player(3) }, leadership(0), false, NOW);
    update(&mut registry, 0, NOW + UPDATE_INTERVAL_MS);
    assert_eq!((registry.members_on_map(1, 1), registry.members_on_map(1, 2)), (vec![1, 3], vec![2]));
    assert_eq!(registry.near_count_of(2), 2, "the leader and the one on its map");
    assert_eq!(registry.level_range_of(1), Some((40, 61)));
    assert_eq!((registry.members_on_map(7, 1), registry.near_count_of(7), registry.level_range_of(7)), (vec![], 0, None));
}

#[test]
fn a_member_whose_level_is_not_known_yet_does_not_count() {
    let mut registry = party_of(2);
    let added = DbPartyAdd { leader_pid: 1, pid: 5, state: 0 };
    registry.apply_announcement(db_to_game::PARTY_ADD, &added.to_wire_bytes(), NOW).unwrap().unwrap();
    assert_eq!(registry.level_range_of(1), Some((50, 50)));
}

#[test]
fn a_quest_flag_belongs_to_the_party_and_ends_with_it() {
    let mut registry = party_of(3);
    registry.set_quest_flag(2, "stage".into(), 4);
    assert_eq!((registry.quest_flag(1, "stage"), registry.quest_flag(1, "other"), registry.quest_flag(7, "stage")), (4, 0, 0));
    registry.set_quest_flag(7, "stage".into(), 9);
    registry.remove(&player(1), 1, NOW);
    invite_and_accept(&mut registry, &player(1), &player(2));
    assert_eq!(registry.quest_flag(1, "stage"), 0);
}
