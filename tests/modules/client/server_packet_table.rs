//! The framing table must agree with the wire layouts of the generated server packet types.

use hyunasf_client::server_packets::{PacketLength, SERVER_PACKETS, server_packet_spec};
use hyunasf_protocol::generated::{common_packets as common, game_to_client as gc};
use hyunasf_protocol::wire::{FixedCString, WireCodec};

#[test]
fn the_table_is_sorted_and_free_of_duplicate_headers() {
    assert!(SERVER_PACKETS.windows(2).all(|pair| pair[0].header < pair[1].header));
}

#[test]
fn lookup_finds_known_headers_and_rejects_unknown_ones() {
    assert_eq!(server_packet_spec(253).unwrap().name, "Phase");
    assert_eq!(server_packet_spec(253).unwrap().length, PacketLength::Fixed(2));
    assert_eq!(server_packet_spec(4).unwrap().length, PacketLength::Dynamic);
    assert_eq!(server_packet_spec(139).unwrap().length, PacketLength::LargeDynamic);
    assert!(server_packet_spec(0).is_none());
}

/// Header → wire size of the generated Rust type that carries it. Dynamic packets are checked by their fixed part.
macro_rules! wire_sizes {
    ($($header:expr => $type:ty),* $(,)?) => {
        vec![$(($header, <$type as WireCodec>::WIRE_SIZE, stringify!($type))),*]
    };
}

#[test]
fn fixed_sizes_match_the_generated_packet_types() {
    let expected: Vec<(u8, usize, &str)> = wire_sizes![
        1 => gc::CharacterAdd, 2 => gc::CharacterDelete, 3 => gc::Move, 7 => gc::LoginFailure, 8 => gc::PlayerCreateSuccess,
        9 => gc::CreateFailure, 13 => gc::Stun, 14 => gc::Dead, 16 => gc::Points, 17 => gc::PointChange, 18 => gc::ChangeSpeed,
        19 => gc::CharacterUpdate, 21 => gc::ItemSet, 22 => common::ItemUse, 25 => gc::ItemUpdate, 26 => gc::ItemGroundAdd,
        27 => gc::ItemGroundDel, 28 => common::QuickslotAdd, 29 => common::QuickslotDel, 30 => common::QuickslotSwap,
        31 => gc::ItemOwnership, 32 => gc::LoginSuccess, 36 => common::Motion, 39 => gc::ShopSign, 41 => gc::PVP,
        42 => common::Exchange, 43 => common::Position, 44 => gc::Ping, 46 => gc::QuestConfirm, 61 => common::Mount, 62 => gc::Ownership,
        63 => gc::Target, 65 => gc::Warp, 69 => gc::FlyTargeting, 70 => gc::CreateFly, 71 => gc::FlyTargeting, 76 => gc::SkillLevel,
        77 => gc::PartyInvite, 78 => gc::PartyAdd, 79 => gc::PartyUpdate, 80 => gc::PartyRemove, 83 => gc::PartyParameter,
        84 => gc::SafeboxMoneyChange, 85 => gc::ItemSet, 89 => gc::Fishing, 90 => gc::Empire, 91 => gc::PartyLink, 92 => gc::PartyUnlink,
        99 => common::ViewEquip, 106 => gc::Time, 107 => gc::ChangeName, 111 => gc::WalkMode,
        112 => gc::ChangeSkillGroup, 113 => gc::MainCharacter, 114 => gc::SpecialEffect, 118 => gc::LoginKey, 119 => gc::RefineInformation, 121 => gc::Channel,
        123 => gc::TargetUpdate, 124 => gc::TargetDelete, 125 => gc::TargetCreate, 126 => gc::AffectAdd, 127 => gc::AffectRemove,
        128 => gc::ItemSet, 131 => gc::LoverInfo, 132 => gc::LovePointUpdate, 134 => gc::DigMotion, 135 => gc::DamageInfo, 136 => gc::CharacterAdditionalInfo,
        137 => gc::MainCharacter3BGM, 138 => gc::MainCharacter4BGMVOL, 140 => gc::TargetInfo, 141 => gc::RefineClose, 150 => gc::AuthSuccess,
        161 => gc::GuildToken, 208 => gc::SpecificEffect, 209 => gc::DragonSoulRefine, 215 => common::Acce, 230 => common::KingdomWar,
        231 => gc::CubeRenewalReceive, 241 => gc::BuffiSkill, 250 => common::KeyAgreementCompleted, 251 => common::KeyAgreement,
        253 => gc::Phase, 254 => gc::BindUDP, 255 => gc::Handshake,
    ];
    let mut mismatches = Vec::new();
    for (header, wire_size, type_name) in expected {
        match server_packet_spec(header).map(|spec| spec.length) {
            Some(PacketLength::Fixed(size)) if size == wire_size => {}
            other => mismatches.push(format!("header {header} ({type_name}): Rust wire size {wire_size}, table {other:?}")),
        }
    }
    assert!(mismatches.is_empty(), "differences:\n{}", mismatches.join("\n"));
}

/// A text of any length stands behind the fixed part: a table with the fixed size alone cuts what follows in the wrong
/// place.
#[test]
fn a_whisper_is_as_long_as_it_says() {
    assert_eq!(server_packet_spec(34).unwrap().length, PacketLength::Dynamic);
    let bytes = gc::Whisper { header: 34, size: 0x1234, kind: 0, name_from: FixedCString::from_text("hero"), ..Default::default() }.to_wire_bytes();
    assert_eq!(bytes[1..3], [0x34, 0x12], "the length stands right behind the header");
}
