//! Unit tests of `src/client/core/src/party.rs`; compiled into that module as its `tests` child.

use hyunasf_protocol::wire::FixedCString;

use super::*;

fn decoded(bytes: Vec<u8>) -> PartyNotice {
    PartyNotice::decode(bytes[0], &bytes).unwrap().expect("a packet about parties")
}

#[test]
fn a_member_is_told_with_its_bonuses_in_the_order_of_the_packet() {
    let update = PartyUpdate { header: game_to_client::PARTY_UPDATE, pid: 9, role: 6, percent_hp: 40, affects: [1, 2, 3, 4, 5, 6, 7], x: 1000, y: -5 };
    let PartyNotice::MemberChanged { player_id, state } = decoded(update.to_wire_bytes()) else { panic!("a member changed") };
    assert_eq!((player_id, state.role, state.health_percent, state.x, state.y), (9, PartyRole::Haste, Some(40), 1000, -5));
    assert_eq!(state.bonuses, PartyBonuses { experience: 1, attack: 2, hit_points: 3, support_seconds: 4, spell_points: 5, attack_speed: 6, defense: 7 });
    let far_away = decoded(PartyUpdate { percent_hp: 255, role: 99, ..update }.to_wire_bytes());
    assert!(matches!(far_away, PartyNotice::MemberChanged { state: MemberState { role: PartyRole::Normal, health_percent: None, .. }, .. }), "255 is no health, and 99 no role");
}

#[test]
fn every_other_packet_about_parties_is_told_apart() {
    let name = FixedCString::from_text("Ayşe");
    assert_eq!(decoded(PartyInvite { header: game_to_client::PARTY_INVITE, leader_vid: 7 }.to_wire_bytes()), PartyNotice::Invited { leader_vid: 7 });
    assert_eq!(decoded(PartyAdd { header: game_to_client::PARTY_ADD, pid: 9, name }.to_wire_bytes()), PartyNotice::MemberAdded { player_id: 9, name: "Ayşe".to_string() });
    assert_eq!(decoded(PartyRemove { header: game_to_client::PARTY_REMOVE, pid: 9 }.to_wire_bytes()), PartyNotice::MemberRemoved { player_id: 9 });
    assert_eq!(decoded(PartyLink { header: game_to_client::PARTY_LINK, pid: 9, vid: 70 }.to_wire_bytes()), PartyNotice::MemberLinked { player_id: 9, vid: 70 });
    assert_eq!(decoded(PartyUnlink { header: game_to_client::PARTY_UNLINK, pid: 9, vid: 70 }.to_wire_bytes()), PartyNotice::MemberUnlinked { player_id: 9 });
    for (distribute_mode, sharing) in [(0, ExperienceSharing::ByLevel), (1, ExperienceSharing::Equally)] {
        assert_eq!(decoded(PartyParameter { header: game_to_client::PARTY_PARAMETER, distribute_mode }.to_wire_bytes()), PartyNotice::SharingChanged(sharing));
    }
    assert_eq!(PartyNotice::decode(game_to_client::CHAT, &[game_to_client::CHAT]).unwrap(), None);
    assert!(PartyNotice::decode(game_to_client::PARTY_LINK, &[game_to_client::PARTY_LINK, 1, 2]).is_err(), "a cut packet is an error");
}

#[test]
fn a_request_puts_its_values_where_the_server_reads_them() {
    let bytes = |request: PartyRequest| request.to_wire_bytes();
    assert_eq!(bytes(PartyRequest::Invite { vid: 0x0102_0304 }), [72, 4, 3, 2, 1]);
    assert_eq!(bytes(PartyRequest::AnswerInvitation { leader_vid: 5, is_accepted: true }), [73, 5, 0, 0, 0, 1]);
    assert_eq!(bytes(PartyRequest::AnswerInvitation { leader_vid: 5, is_accepted: false }), [73, 5, 0, 0, 0, 0]);
    assert_eq!(bytes(PartyRequest::Remove { player_id: 6 }), [74, 6, 0, 0, 0]);
    assert_eq!(bytes(PartyRequest::GiveRole { player_id: 6, role: PartyRole::Defender }), [75, 6, 0, 0, 0, 7, 1]);
    assert_eq!(bytes(PartyRequest::TakeRole { player_id: 6, role: PartyRole::Tanker }), [75, 6, 0, 0, 0, 3, 0]);
    assert_eq!(bytes(PartyRequest::CallMember { vid: 8 }), [76, 2, 8, 0, 0, 0]);
    assert_eq!(bytes(PartyRequest::ShareExperience(ExperienceSharing::Equally)), [78, 1]);
}
