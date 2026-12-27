//! Unit tests of `src/client/core/src/events.rs`; compiled into that module as its `tests` child.

use hyunasf_protocol::wire::FixedCString;

use super::*;

#[test]
fn a_phase_packet_becomes_a_phase_change() {
    assert_eq!(decode_server_packet(Bytes::from_static(&[253, 3])).unwrap(), ServerEvent::PhaseChanged(3));
}

#[test]
fn chat_text_is_cut_from_the_variable_part() {
    let mut packet = Chat { header: header::CHAT, size: 0, kind: 1, id: 42, empire: 2, can_format: false, country: Default::default() }.to_wire_bytes();
    packet.extend_from_slice(b"hero : hi\0");
    let size = packet.len() as u16;
    packet[1..3].copy_from_slice(&size.to_le_bytes());
    let ServerEvent::Chat(message) = decode_server_packet(Bytes::from(packet)).unwrap() else { panic!("not a chat") };
    assert_eq!((message.kind, message.speaker_vid, message.text.as_str()), (1, 42, "hero : hi"));
}

#[test]
fn target_and_death_packets_are_decoded() {
    let target = Target { header: header::TARGET, vid: 7, hp_percent: 40, min_hp: 4, max_hp: 10, elements: [0, 1, 90, 0, 0, 5] }.to_wire_bytes();
    assert_eq!(decode_server_packet(Bytes::from(target)).unwrap(), ServerEvent::TargetUpdated { vid: 7, hit_points_percent: 40, hit_points: 4, maximum_hit_points: 10, elements: [0, 1, 90, 0, 0, 5] });
    let dead = Dead { header: header::DEAD, vid: 7 }.to_wire_bytes();
    assert_eq!(decode_server_packet(Bytes::from(dead)).unwrap(), ServerEvent::Died { vid: 7 });
    let damage = DamageInfo { header: header::DAMAGE_INFO, vid: 7, flag: 1, damage: 35 }.to_wire_bytes();
    assert_eq!(decode_server_packet(Bytes::from(damage)).unwrap(), ServerEvent::Damaged { vid: 7, flag: 1, damage: 35 });
}

#[test]
fn a_special_effect_says_what_is_shown_and_an_unknown_kind_stays_raw() {
    let packet = |kind: u8| Bytes::from(SpecialEffect { header: header::SEPCIAL_EFFECT, kind, vid: 7 }.to_wire_bytes());
    let shown = |kind: u8| decode_server_packet(packet(kind)).unwrap();
    assert_eq!(shown(1), ServerEvent::SpecialEffectShown { vid: 7, kind: SpecialEffectKind::HitPointsUp });
    assert_eq!(shown(5), ServerEvent::SpecialEffectShown { vid: 7, kind: SpecialEffectKind::CriticalHit });
    assert_eq!(shown(6), ServerEvent::SpecialEffectShown { vid: 7, kind: SpecialEffectKind::PenetratingHit });
    assert_eq!(shown(9), ServerEvent::Other { header: header::SEPCIAL_EFFECT, bytes: packet(9) });
    assert!(decode_server_packet(packet(5).slice(..3)).is_err(), "a cut packet is an error");
}

#[test]
fn ground_item_packets_are_decoded() {
    let added = ItemGroundAdd { header: header::ITEM_GROUND_ADD, x: 1000, y: 2000, z: 0, vid: 9, vnum: 27001 }.to_wire_bytes();
    assert_eq!(decode_server_packet(Bytes::from(added)).unwrap(), ServerEvent::GroundItemAdded { vid: 9, vnum: 27001, x: 1000, y: 2000 });
    let owned = ItemOwnership { header: header::ITEM_OWNERSHIP, vid: 9, name: FixedCString::from_text("hero") }.to_wire_bytes();
    assert_eq!(decode_server_packet(Bytes::from(owned)).unwrap(), ServerEvent::GroundItemOwned { vid: 9, owner_name: "hero".into() });
    let removed = ItemGroundDel { header: header::ITEM_GROUND_DEL, vid: 9 }.to_wire_bytes();
    assert_eq!(decode_server_packet(Bytes::from(removed)).unwrap(), ServerEvent::GroundItemRemoved { vid: 9 });
}

#[test]
fn owned_item_packets_are_decoded() {
    let place = ItemPlace { window: 1, cell: 1084 };
    let mut properties = ItemProperties { count: 3, sockets: [1, 0, 0, 0, 0, 28430], look: 12019, ..ItemProperties::default() };
    properties.attributes[1] = ItemAttribute { kind: 9, value: -5 };
    // A random base bonus: the roll's kind and amount reach the client, its path stays the server's.
    properties.random_bonuses[2] = ItemAttribute { kind: 214, value: -15 };
    let mut attr: [PlayerItemAttribute; ITEM_ATTRIBUTE_COUNT] = Default::default();
    attr[1] = PlayerItemAttribute { kind: 9, value: -5 };
    let mut apply_random: [PlayerItemApplyRandom; ITEM_APPLY_COUNT] = Default::default();
    apply_random[2] = PlayerItemApplyRandom { kind: 214, value: -15, path: 2 };
    let set = ItemSet { header: header::ITEM_SET, cell: place.to_wire(), vnum: 19, count: 3, sockets: properties.sockets, attr: attr.clone(), apply_random: apply_random.clone(), look: 12019, ..ItemSet::default() }.to_wire_bytes();
    assert_eq!(decode_server_packet(Bytes::from(set)).unwrap(), ServerEvent::ItemPlaced { place, vnum: 19, properties, is_new: false });
    let update = ItemUpdate { header: header::ITEM_UPDATE, cell: place.to_wire(), count: 3, sockets: properties.sockets, attr, apply_random, look: 12019 }.to_wire_bytes();
    assert_eq!(decode_server_packet(Bytes::from(update)).unwrap(), ServerEvent::ItemChanged { place, properties });
    let removed = ItemDelDeprecated { header: header::ITEM_DEL, cell: place.to_wire(), ..ItemDelDeprecated::default() }.to_wire_bytes();
    assert_eq!(decode_server_packet(Bytes::from(removed)).unwrap(), ServerEvent::ItemRemoved { place });
}

#[test]
fn unknown_packets_stay_raw() {
    let event = decode_server_packet(Bytes::from_static(&[44])).unwrap(); // PING
    assert_eq!(event, ServerEvent::Other { header: 44, bytes: Bytes::from_static(&[44]) });
}

#[test]
fn skill_packets_are_decoded() {
    let mut levels = SkillLevel { header: header::SKILL_LEVEL, ..SkillLevel::default() };
    (levels.skills[61].master_type, levels.skills[61].level) = (1, 22);
    levels.skills[121].level = 4;
    let ServerEvent::SkillRanks(ranks) = decode_server_packet(Bytes::from(levels.to_wire_bytes())).unwrap() else { panic!("not the skill ranks") };
    // The position in the list is the skill's vnum.
    assert_eq!((ranks.len(), ranks[61], ranks[121], ranks[62]), (255, SkillRank { master_type: 1, level: 22 }, SkillRank { master_type: 0, level: 4 }, SkillRank::default()));
    let group = ChangeSkillGroup { header: header::SKILL_GROUP, skill_group: 2 }.to_wire_bytes();
    assert_eq!(decode_server_packet(Bytes::from(group)).unwrap(), ServerEvent::SkillGroupChanged(2));
}

#[test]
fn quick_slot_packets_say_what_a_slot_points_at() {
    let added = |kind: u32, pos: u8| decode_server_packet(Bytes::from(QuickslotAdd { header: header::QUICKSLOT_ADD, pos: 9, slot: Quickslot { kind: kind as u8, pos } }.to_wire_bytes())).unwrap();
    assert_eq!(added(QUICKSLOT_TYPE_ITEM, 12), ServerEvent::QuickSlotSet { position: 9, content: QuickSlotContent::Item { cell: 12 } });
    assert_eq!(added(QUICKSLOT_TYPE_SKILL, 101), ServerEvent::QuickSlotSet { position: 9, content: QuickSlotContent::Skill { skill_slot: 101 } });
    assert_eq!(added(QUICKSLOT_TYPE_COMMAND, 3), ServerEvent::QuickSlotSet { position: 9, content: QuickSlotContent::Emotion { index: 3 } });
    // A slot of no kind, or of one the client does not know, is an empty slot.
    assert_eq!((added(0, 0), added(77, 1)), (ServerEvent::QuickSlotCleared { position: 9 }, ServerEvent::QuickSlotCleared { position: 9 }));
    let deleted = QuickslotDel { header: header::QUICKSLOT_DEL, pos: 4 }.to_wire_bytes();
    assert_eq!(decode_server_packet(Bytes::from(deleted)).unwrap(), ServerEvent::QuickSlotCleared { position: 4 });
    let swapped = QuickslotSwap { header: header::QUICKSLOT_SWAP, pos: 2, pos_to: 13 }.to_wire_bytes();
    assert_eq!(decode_server_packet(Bytes::from(swapped)).unwrap(), ServerEvent::QuickSlotsSwapped { first: 2, second: 13 });
    // What the client asks for goes out the way it came in.
    assert_eq!(QuickSlotContent::Skill { skill_slot: 2 }.to_wire(), Quickslot { kind: QUICKSLOT_TYPE_SKILL as u8, pos: 2 });
    assert_eq!(QuickSlotContent::Item { cell: 44 }.to_wire(), Quickslot { kind: QUICKSLOT_TYPE_ITEM as u8, pos: 44 });
}

#[test]
fn a_script_packet_is_what_a_quest_says() {
    // header, size (6 + 11), skin 1, text length 11, then the page.
    let mut packet = vec![header::SCRIPT, 17, 0, 1, 11, 0];
    packet.extend_from_slice(b"Selam[DONE]");
    let event = decode_server_packet(Bytes::from(packet)).unwrap();
    assert_eq!(event, ServerEvent::QuestTalked(QuestScript { skin: 1, text: b"Selam[DONE]".to_vec() }));
}

#[test]
fn an_aimed_flight_names_the_shooter_and_the_target() {
    let packet = |header: u8| Bytes::from(FlyTargeting { header, shooter_vid: 7, target_vid: 9, x: 100, y: -200 }.to_wire_bytes());
    assert_eq!(decode_server_packet(packet(header::FLY_TARGETING)).unwrap(), ServerEvent::FlightAimed { shooter_vid: 7, target_vid: 9, x: 100, y: -200, is_further: false });
    assert_eq!(decode_server_packet(packet(header::ADD_FLY_TARGETING)).unwrap(), ServerEvent::FlightAimed { shooter_vid: 7, target_vid: 9, x: 100, y: -200, is_further: true });
    assert!(decode_server_packet(packet(header::FLY_TARGETING).slice(..16)).is_err(), "a cut packet is an error");
}

#[test]
fn what_the_server_sends_flying_names_both_ends() {
    let packet = Bytes::from(CreateFly { header: header::CREATE_FLY, kind: 15, start_vid: 7, end_vid: 1 }.to_wire_bytes());
    assert_eq!(decode_server_packet(packet.clone()).unwrap(), ServerEvent::FlightSent { kind: 15, start_vid: 7, end_vid: 1 });
    assert!(decode_server_packet(packet.slice(..9)).is_err(), "a cut packet is an error");
}

#[test]
fn effects_on_the_character_come_and_go() {
    let elem = hyunasf_protocol::generated::common_packets::AffectElement { kind: 541, apply_on: 3, apply_value: 12, flag: 0, duration: 60, sp_cost: 0 };
    let added = AffectAdd { header: header::AFFECT_ADD, elem }.to_wire_bytes();
    assert_eq!(decode_server_packet(Bytes::from(added.clone())).unwrap(), ServerEvent::AffectAdded { kind: 541, apply_on: 3, apply_value: 12, duration_seconds: 60 });
    let removed = AffectRemove { header: header::AFFECT_REMOVE, kind: 541, apply_on: 3 }.to_wire_bytes();
    assert_eq!(decode_server_packet(Bytes::from(removed)).unwrap(), ServerEvent::AffectRemoved { kind: 541, apply_on: 3 });
    assert!(decode_server_packet(Bytes::from(added).slice(..9)).is_err(), "a cut packet is an error");
}

#[test]
fn an_answer_about_dragon_stones_says_what_became_of_them() {
    let place = ItemPlace { window: 5, cell: 33 };
    let packet = |sub_type: u8| Bytes::from(DragonSoulRefine { header: header::DRAGON_SOUL_REFINE, sub_type, pos: place.to_wire() }.to_wire_bytes());
    let answer = |sub_type: u8| decode_server_packet(packet(sub_type)).unwrap();
    assert_eq!(answer(0), ServerEvent::DragonSoulRefined(DragonSoulRefineAnswer::Opened));
    assert_eq!(answer(5), ServerEvent::DragonSoulRefined(DragonSoulRefineAnswer::Failed(place)));
    assert_eq!(answer(11), ServerEvent::DragonSoulRefined(DragonSoulRefineAnswer::Succeeded(place)));
    for refusal in 6..=10 {
        assert_eq!(answer(refusal), ServerEvent::DragonSoulRefined(DragonSoulRefineAnswer::Refused), "{refusal}");
    }
    assert_eq!(answer(12), ServerEvent::Other { header: header::DRAGON_SOUL_REFINE, bytes: packet(12) });
}

#[test]
fn an_effect_file_and_a_walk_mode_name_who_they_are_about() {
    let effect = Bytes::from(SpecificEffect { header: header::SPECIFIC_EFFECT, vid: 7, effect_file: FixedCString::from_text("d:\\ymir work\\effect\\a.mse") }.to_wire_bytes());
    assert_eq!(decode_server_packet(effect.clone()).unwrap(), ServerEvent::EffectFileShown { vid: 7, effect_file: "d:\\ymir work\\effect\\a.mse".into() });
    assert!(decode_server_packet(effect.slice(..20)).is_err(), "a cut packet is an error");
    let mode = |mode: u8| decode_server_packet(Bytes::from(WalkMode { header: header::WALK_MODE, vid: 7, mode }.to_wire_bytes())).unwrap();
    assert_eq!(mode(0), ServerEvent::WalkModeChanged { vid: 7, walks: false });
    assert_eq!(mode(1), ServerEvent::WalkModeChanged { vid: 7, walks: true });
}
