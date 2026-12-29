//! Unit tests of `src/client/app/src/game/party.rs`; compiled into that module as its `tests` child.

use super::*;

const HERO: u32 = 900;
const HERO_VID: u32 = 1;
const FRIEND: u32 = 904;
const FRIEND_VID: u32 = 2;
const STRANGER_VID: u32 = 7;

fn changed(player_id: u32, role: PartyRole, health_percent: Option<u8>) -> PartyNotice {
    PartyNotice::MemberChanged { player_id, state: MemberState { role, health_percent, x: 100, y: 200, ..MemberState::default() } }
}

/// The party as the server tells it to the hero, who is member or leader of it.
fn party(leader: u32) -> Party {
    let mut party = Party::default();
    let role_of = |player_id: u32| if player_id == leader { PartyRole::Leader } else { PartyRole::Normal };
    let notices = [
        PartyNotice::MemberAdded { player_id: HERO, name: "Kahraman".to_owned() },
        PartyNotice::MemberAdded { player_id: FRIEND, name: "Cabbar".to_owned() },
        PartyNotice::MemberLinked { player_id: HERO, vid: HERO_VID },
        PartyNotice::MemberLinked { player_id: FRIEND, vid: FRIEND_VID },
        changed(HERO, role_of(HERO), Some(100)),
        changed(FRIEND, role_of(FRIEND), Some(40)),
    ];
    for notice in &notices {
        party.apply(notice, Some(HERO_VID));
    }
    party
}

fn names(party: &Party) -> Vec<&str> {
    party.members().iter().map(|member| member.name.as_str()).collect()
}

#[test]
fn a_member_told_again_is_the_same_member() {
    let mut party = party(HERO);
    party.apply(&PartyNotice::MemberAdded { player_id: FRIEND, name: String::new() }, Some(HERO_VID));
    party.apply(&PartyNotice::MemberUnlinked { player_id: FRIEND }, Some(HERO_VID));
    assert_eq!(names(&party), ["Kahraman", ""]);
    assert!(!party.has_actor(FRIEND_VID));
    // News about somebody who is no member makes nobody one.
    party.apply(&changed(55, PartyRole::Normal, Some(1)), Some(HERO_VID));
    party.apply(&PartyNotice::MemberLinked { player_id: 55, vid: 9 }, Some(HERO_VID));
    assert_eq!(party.members().len(), 2);
}

#[test]
fn the_party_is_over_when_the_character_itself_is_removed() {
    let mut party = party(HERO);
    party.apply(&PartyNotice::MemberRemoved { player_id: 55 }, Some(HERO_VID));
    assert_eq!(party.others().map(|member| member.player_id).collect::<Vec<_>>(), [FRIEND]);
    party.apply(&PartyNotice::SharingChanged(ExperienceSharing::Equally), Some(HERO_VID));
    party.apply(&PartyNotice::MemberRemoved { player_id: HERO }, Some(HERO_VID));
    assert!(party.is_empty() && !party.is_led_by_player());
    assert_eq!((party.sharing, party.leaving_request()), (ExperienceSharing::ByLevel, None), "nothing of it stays for the next one");

    let mut party = self::party(HERO);
    party.apply(&PartyNotice::MemberRemoved { player_id: FRIEND }, Some(HERO_VID));
    assert_eq!(names(&party), ["Kahraman"]);
}

#[test]
fn the_leadership_opens_the_orders_one_after_the_other() {
    use MemberOrder::{Call, Expel, GiveRole, TakeRole};
    use PartyRole::{Attacker, Buffer, Defender, Haste, SkillMaster, Tanker};
    let mut party = party(HERO);
    assert_eq!(party.orders_for(FRIEND, 9), [Expel]);
    assert_eq!(party.orders_for(FRIEND, 10), [GiveRole(Attacker), Expel]);
    assert_eq!(party.orders_for(FRIEND, 20), [GiveRole(Attacker), GiveRole(Haste), GiveRole(Tanker), Call, Expel]);
    assert_eq!(party.orders_for(FRIEND, 40), [GiveRole(Attacker), GiveRole(Haste), GiveRole(Tanker), GiveRole(Buffer), GiveRole(SkillMaster), GiveRole(Defender), Call, Expel]);
    // The role the member has is taken back in its place, also by a leader who could not give it any more.
    party.apply(&changed(FRIEND, Haste, Some(40)), Some(HERO_VID));
    assert_eq!(party.orders_for(FRIEND, 20), [GiveRole(Attacker), TakeRole, GiveRole(Tanker), Call, Expel]);
    assert_eq!(party.orders_for(FRIEND, 10), [GiveRole(Attacker), TakeRole, Expel]);
    // A member on another core cannot be called.
    party.apply(&PartyNotice::MemberUnlinked { player_id: FRIEND }, Some(HERO_VID));
    assert!(!party.orders_for(FRIEND, 20).contains(&Call));
    assert_eq!(party.orders_for(HERO, 40), [], "nobody orders the leader");
    assert_eq!(self::party(FRIEND).orders_for(FRIEND, 40), []);
    assert_eq!(self::party(FRIEND).orders_for(HERO, 40), [], "only the leader has orders");
}

#[test]
fn a_role_is_taken_back_before_another_one_is_given() {
    let mut party = party(HERO);
    let give = MemberOrder::GiveRole(PartyRole::Tanker);
    assert_eq!(party.requests_of(FRIEND, give, 20), [PartyRequest::GiveRole { player_id: FRIEND, role: PartyRole::Tanker }]);
    assert_eq!(party.requests_of(FRIEND, MemberOrder::TakeRole, 20), []);
    party.apply(&changed(FRIEND, PartyRole::Attacker, Some(40)), Some(HERO_VID));
    let take = PartyRequest::TakeRole { player_id: FRIEND, role: PartyRole::Attacker };
    assert_eq!(party.requests_of(FRIEND, give, 20), [take, PartyRequest::GiveRole { player_id: FRIEND, role: PartyRole::Tanker }]);
    assert_eq!(party.requests_of(FRIEND, MemberOrder::TakeRole, 20), [take]);
    assert_eq!(party.requests_of(FRIEND, MemberOrder::Call, 20), [PartyRequest::CallMember { vid: FRIEND_VID }]);
    assert_eq!(party.requests_of(FRIEND, MemberOrder::Expel, 0), [PartyRequest::Remove { player_id: FRIEND }]);
}

#[test]
fn a_role_that_is_taken_is_not_given_twice() {
    let mut party = party(HERO);
    party.apply(&PartyNotice::MemberAdded { player_id: 905, name: "Ayşe".to_owned() }, Some(HERO_VID));
    party.apply(&changed(905, PartyRole::Attacker, None), Some(HERO_VID));
    party.apply(&changed(FRIEND, PartyRole::Haste, Some(40)), Some(HERO_VID));
    let attacker = MemberOrder::GiveRole(PartyRole::Attacker);
    assert!(!party.can_be_followed(attacker, 39));
    assert_eq!(party.requests_of(FRIEND, attacker, 39), [], "the member keeps the role it has");
    assert!(party.can_be_followed(attacker, 40), "a perfect leader has two attackers");
}

#[test]
fn the_target_board_offers_what_makes_sense() {
    let alone = Party::default();
    assert_eq!(alone.choice_for(STRANGER_VID, false), Some(PartyChoice::Invite));
    assert_eq!(alone.choice_for(STRANGER_VID, true), Some(PartyChoice::AskToJoin));
    let led = party(HERO);
    assert_eq!(led.choice_for(STRANGER_VID, true), Some(PartyChoice::Invite));
    assert_eq!(led.choice_for(FRIEND_VID, true), Some(PartyChoice::Expel { player_id: FRIEND }));
    let mut followed = party(FRIEND);
    assert_eq!(followed.choice_for(FRIEND_VID, true), Some(PartyChoice::Leave));
    assert_eq!(followed.choice_for(STRANGER_VID, false), None, "only the leader invites");
    followed.apply(&PartyNotice::MemberAdded { player_id: 905, name: "Ayşe".to_owned() }, Some(HERO_VID));
    followed.apply(&PartyNotice::MemberLinked { player_id: 905, vid: 3 }, Some(HERO_VID));
    assert_eq!(followed.choice_for(3, true), None);
    assert_eq!(followed.leaving_request(), Some(PartyRequest::Remove { player_id: HERO }));
}

#[test]
fn a_member_in_sight_is_where_it_is_seen_and_the_others_where_the_server_says() {
    let mut party = party(HERO);
    party.apply(&PartyNotice::MemberAdded { player_id: 905, name: "Ayşe".to_owned() }, Some(HERO_VID));
    party.apply(&changed(905, PartyRole::Normal, None), Some(HERO_VID));
    let seen = Vec2::new(5.0, 6.0);
    assert_eq!(party.places_of_others(|vid| (vid == FRIEND_VID).then_some(seen)).collect::<Vec<_>>(), [("Cabbar", seen)], "neither the character itself nor one on another core");
    assert_eq!(party.places_of_others(|_| None).collect::<Vec<_>>(), [("Cabbar", Vec2::new(100.0, 200.0))]);
}

#[test]
fn an_invitation_is_accepted_within_fifty_metres() {
    assert!(is_inviter_near(Vec2::ZERO, Vec2::new(5000.0, 0.0)));
    assert!(!is_inviter_near(Vec2::ZERO, Vec2::new(5001.0, 0.0)));
}

#[test]
fn the_commands_of_the_server_and_the_lines_to_it() {
    assert_eq!(PartyCommand::parse("PartyRequest 42"), Some(PartyCommand::WishToJoin { vid: 42 }));
    assert_eq!(PartyCommand::parse("PartyRequestDenied"), Some(PartyCommand::WishDenied));
    for other in ["PartyRequest", "PartyRequest x", "CloseSafebox", ""] {
        assert_eq!(PartyCommand::parse(other), None, "{other:?}");
    }
    assert_eq!((wish_to_join_line(7), wish_answer_line(7, true), wish_answer_line(7, false)), ("/party_request 7".to_owned(), "/party_request_accept 7".to_owned(), "/party_request_deny 7".to_owned()));
}
