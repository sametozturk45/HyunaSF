//! Unit tests of `src/client/app/src/game/wardrobe.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::client_proto::ClientItemDetails;
use hyunasf_protocol::generated::constants::{ITEM_ANTIFLAG_FEMALE, ITEM_ANTIFLAG_MALE, ITEM_ANTIFLAG_WARRIOR, ITEM_WEAPON, WEAPON_ARROW};

use super::*;

pub(crate) fn traits(slot: LookSlot, height_cells: usize) -> CostumeTraits {
    CostumeTraits { slot, name: "Kostüm".to_owned(), icon_path: "icon/costume.tga".to_owned(), height_cells, anti_flags: 0 }
}

/// Vnums below 100 are armour, below 200 swords' looks, the rest unknown to the tables.
fn tables(vnum: u32) -> Option<CostumeTraits> {
    match vnum {
        0..100 => Some(traits(LookSlot::Body, 2)),
        100..200 => Some(traits(LookSlot::Weapon(WEAPON_SWORD), 3)),
        _ => None,
    }
}

fn entry(item_type: u32, sub_type: u32, look_value: i32) -> ItemEntry {
    let mut details = ClientItemDetails { item_type: item_type as u8, sub_type: sub_type as u8, size: 2, ..ClientItemDetails::default() };
    details.values[3] = look_value;
    ItemEntry { vnum: 1, name: "Kostüm".to_owned(), details, icon_path: Some("icon/costume.tga".to_owned()), ..ItemEntry::default() }
}

fn applied(lines: &[&str]) -> Wardrobe {
    let mut wardrobe = Wardrobe::default();
    for line in lines {
        wardrobe.apply(&WardrobeNotice::parse(line).unwrap(), tables);
    }
    wardrobe
}

#[test]
fn every_kind_of_costume_has_its_slot_and_other_items_have_none() {
    let slot = |item_type, sub_type, value| CostumeTraits::of_item(&entry(item_type, sub_type, value)).map(|traits| traits.slot);
    assert_eq!(slot(ITEM_COSTUME, COSTUME_BODY, 0), Some(LookSlot::Body));
    assert_eq!(slot(ITEM_COSTUME, COSTUME_HAIR, 0), Some(LookSlot::Hair));
    assert_eq!(slot(ITEM_COSTUME, COSTUME_ACCE, 0), Some(LookSlot::Sash));
    assert_eq!(slot(ITEM_COSTUME, COSTUME_MOUNT, 0), Some(LookSlot::Mount));
    assert_eq!(slot(u32::from(item_type::PET), PET_PAY, 0), Some(LookSlot::Pet));
    assert_eq!(slot(ITEM_COSTUME, COSTUME_WEAPON, WEAPON_BOW as i32), Some(LookSlot::Weapon(WEAPON_BOW)));
    assert_eq!(slot(ITEM_COSTUME, COSTUME_WEAPON, WEAPON_ARROW as i32), None, "no look is made for arrows");
    assert_eq!(slot(ITEM_COSTUME, COSTUME_WEAPON, -1), None);
    assert_eq!(slot(ITEM_WEAPON, WEAPON_SWORD, 0), None);
    assert_eq!(CostumeTraits::of_item(&ItemEntry { icon_path: None, ..entry(ITEM_COSTUME, COSTUME_BODY, 0) }), None, "nothing to show it with");
}

/// The packs, when those of the added costumes (F4.41) are among them: they are not in every copy of the repository.
fn wardrobe_packs() -> Option<hyunasf_assets::client_pack::PackCollection> {
    let directory = crate::pack_location::pack_directory().ok()?;
    directory.join("hyunasf_wardrobe_1.nid").is_file().then(|| hyunasf_assets::client_pack::PackCollection::open(&directory).ok())?
}

/// The client's table numbers the pets' type differently from the server; without the packs there is nothing to check.
#[test]
fn the_costumes_and_pets_of_the_real_tables_have_their_slots() {
    let Some(packs) = wardrobe_packs() else { return };
    let catalog = crate::game::actor_catalog::ActorCatalog::load(&packs);
    let slot = |vnum| CostumeTraits::of_item(catalog.item(vnum).unwrap()).map(|traits| traits.slot);
    // The Samurai Spirit: the seal of the pet, and the mount.
    assert_eq!((slot(607_712), slot(607_711)), (Some(LookSlot::Pet), Some(LookSlot::Mount)));
    assert_eq!((slot(606_300), slot(606_302)), (Some(LookSlot::Body), Some(LookSlot::Hair)));
}

/// These four had no row in the client's `item_list.txt`, so a game master's wardrobe could not show them.
#[test]
fn the_pets_and_mounts_that_had_no_icon_row_are_shown_with_their_own_pictures() {
    let Some(packs) = wardrobe_packs() else { return };
    let catalog = crate::game::actor_catalog::ActorCatalog::load(&packs);
    for (vnum, slot) in [(53_233, LookSlot::Pet), (53_234, LookSlot::Pet), (71_224, LookSlot::Mount), (71_225, LookSlot::Mount)] {
        let icon_path = format!("icon/item/{vnum}.tga");
        let traits = catalog.item(vnum).and_then(CostumeTraits::of_item).map(|traits| (traits.slot, traits.icon_path));
        assert_eq!(traits, Some((slot, icon_path.clone())), "item {vnum}");
        assert!(packs.read(&icon_path).is_ok(), "{icon_path} is in the packs");
    }
}

#[test]
fn a_look_suits_those_who_could_wear_the_costume() {
    let costume = CostumeTraits { anti_flags: ITEM_ANTIFLAG_WARRIOR | ITEM_ANTIFLAG_MALE, ..traits(LookSlot::Body, 2) };
    assert!(costume.suits(Some(PlayerRace::ShamanFemale)));
    assert!(!costume.suits(Some(PlayerRace::ShamanMale)));
    assert!(!costume.suits(Some(PlayerRace::WarriorFemale)));
    assert!(costume.suits(None));
}

#[test]
fn a_costume_of_the_other_sex_cannot_be_broken_and_one_of_another_class_can() {
    let wardrobe = applied(&["WardrobeClear"]);
    let reason = |anti_flags, race| wardrobe.reason_not_to_break(5, Some(&CostumeTraits { anti_flags, ..traits(LookSlot::Body, 2) }), false, race);
    assert_eq!(reason(ITEM_ANTIFLAG_MALE, Some(PlayerRace::WarriorMale)), Some(OTHER_SEX_TEXT));
    assert_eq!(reason(ITEM_ANTIFLAG_FEMALE, Some(PlayerRace::WarriorFemale)), Some(OTHER_SEX_TEXT));
    assert_eq!(reason(ITEM_ANTIFLAG_FEMALE, Some(PlayerRace::WarriorMale)), None);
    assert_eq!(reason(ITEM_ANTIFLAG_MALE, Some(PlayerRace::WarriorFemale)), None);
    assert_eq!(reason(ITEM_ANTIFLAG_WARRIOR, Some(PlayerRace::WarriorMale)), None, "of another class only");
    assert_eq!(reason(ITEM_ANTIFLAG_MALE, None), None, "nobody knows yet: the server decides");
}

#[test]
fn the_player_is_told_why_an_item_cannot_be_broken() {
    let wardrobe = applied(&["WardrobeClear", "WardrobeItems 5"]);
    let costume = traits(LookSlot::Body, 2);
    let reason = |wardrobe: &Wardrobe, vnum, is_worn| wardrobe.reason_not_to_break(vnum, Some(&costume), is_worn, Some(PlayerRace::WarriorMale));
    assert_eq!(wardrobe.reason_not_to_break(6, None, false, None), Some(NOT_A_COSTUME_TEXT));
    assert_eq!(reason(&wardrobe, 5, false), Some(ALREADY_COLLECTED_TEXT));
    assert_eq!(reason(&wardrobe, 6, true), Some(WORN_COSTUME_TEXT));
    assert_eq!(reason(&wardrobe, 6, false), None);
    assert_eq!(reason(&Wardrobe::default(), 6, false), Some(UNKNOWN_WARDROBE_TEXT));
}

#[test]
fn the_lines_of_the_server_are_read() {
    let parsed = |line| WardrobeNotice::parse(line).unwrap();
    assert_eq!(parsed("WardrobeClear"), WardrobeNotice::Cleared);
    assert_eq!(parsed("WardrobeItems 1 2 3"), WardrobeNotice::Collected(vec![1, 2, 3]));
    assert_eq!(parsed("WardrobeAdded 7"), WardrobeNotice::Added(7));
    assert_eq!(parsed("WardrobeLook -"), WardrobeNotice::LooksShown(Looks::new()));
    let looks = Looks::from([(LookSlot::Body, 5), (LookSlot::Weapon(WEAPON_TWO_HANDED), 150)]);
    assert_eq!(parsed("WardrobeLook two-handed=150,body=5"), WardrobeNotice::LooksShown(looks.clone()));
    assert_eq!(parsed("WardrobePreset 2 body=5,two-handed=150 Kara Gece"), WardrobeNotice::PresetKept(Preset { number: 2, name: "Kara Gece".to_owned(), looks }));
    assert_eq!(parsed("WardrobePresetRemoved 2"), WardrobeNotice::PresetRemoved(2));
    assert_eq!(parsed("WardrobeRefused owned"), WardrobeNotice::Refused("owned".to_owned()));
    for broken in ["WardrobeItems 1 x", "WardrobeAdded", "WardrobeLook cape=5", "WardrobeLook body", "WardrobePreset 1 -", "WardrobePreset x - a"] {
        assert_eq!(parsed(broken), WardrobeNotice::Unreadable(broken.to_owned()));
    }
    assert_eq!(WardrobeNotice::parse("ShowMeSafeboxPassword"), None);
}

#[test]
fn every_wish_has_the_line_the_server_knows() {
    let line = |wish: WardrobeWish| wish.line().unwrap();
    assert_eq!(line(WardrobeWish::Break { cell: 12, vnum: 600_001 }), "/wardrobe_break 12 600001");
    assert_eq!(line(WardrobeWish::Wear { vnum: 5 }), "/wardrobe_wear 5");
    assert_eq!(line(WardrobeWish::TakeOff { slot: None }), "/wardrobe_take_off all");
    assert_eq!(line(WardrobeWish::TakeOff { slot: Some(LookSlot::Weapon(WEAPON_TWO_HANDED)) }), "/wardrobe_take_off two-handed");
    assert_eq!(line(WardrobeWish::SavePreset { name: "Kara Gece".to_owned() }), "/wardrobe_preset_save Kara Gece");
    assert_eq!(line(WardrobeWish::WearPreset { number: 3 }), "/wardrobe_preset_wear 3");
    assert_eq!(line(WardrobeWish::DeletePreset { number: 3 }), "/wardrobe_preset_delete 3");
}

#[test]
fn a_preset_name_has_single_blanks_and_a_limit() {
    assert_eq!(preset_name("  Kara   Gece "), Some("Kara Gece".to_owned()));
    assert_eq!(preset_name("   "), None);
    assert_eq!(preset_name("şşşşşşşşşşşşşşş şş").unwrap(), "şşşşşşşşşşşşşşş", "cut at sixteen letters, without a blank at the end");
}

#[test]
fn the_question_warns_that_the_costume_is_gone_for_good() {
    assert_eq!(break_question("Kara Zırh"), "Kara Zırh\nBu kostümü kırmak istiyor musun?\nKalıcı olarak yok edilecektir.");
}

#[test]
fn a_look_is_collected_once_and_forgotten_only_when_the_server_starts_anew() {
    let mut wardrobe = applied(&["WardrobeClear", "WardrobeItems 1 2 100", "WardrobeAdded 2"]);
    assert_eq!(wardrobe.collected_count(), 3);
    assert!(wardrobe.is_collected(100) && !wardrobe.is_collected(3));
    assert_eq!(wardrobe.apply(&WardrobeNotice::Collected(vec![3, 999]), tables), [999], "the tables do not know it");
    wardrobe.apply(&WardrobeNotice::Refused("owned".to_owned()), tables);
    assert_eq!(wardrobe.collected_count(), 4);
    assert_eq!(applied(&["WardrobeItems 1", "WardrobeClear"]).collected_count(), 0);
    assert!(!Wardrobe::default().is_known() && applied(&["WardrobeClear"]).is_known());
}

#[test]
fn a_weapon_look_is_the_one_for_the_kind_in_hand() {
    let wardrobe = applied(&["WardrobeLook dagger=150,bow=160,body=5"]);
    let weapon = |held| wardrobe.look_of(WardrobeCategory::Weapon, held).map(|(_, vnum)| vnum);
    assert_eq!((weapon(Some(WEAPON_DAGGER)), weapon(Some(WEAPON_BOW)), weapon(Some(WEAPON_SWORD))), (Some(150), Some(160), None));
    assert_eq!(weapon(None), Some(150));
    assert_eq!(wardrobe.look_of(WardrobeCategory::Body, Some(WEAPON_SWORD)), Some((LookSlot::Body, 5)));
    assert_eq!(wardrobe.look_of(WardrobeCategory::Hair, None), None);
}

#[test]
fn a_preset_is_shown_when_all_its_looks_are_and_no_other() {
    let wardrobe = applied(&["WardrobePreset 1 body=5 Bir", "WardrobePreset 2 body=5,hair=9 İki", "WardrobePreset 1 body=6 Bir", "WardrobeLook body=5,hair=9"]);
    let shown: Vec<(&str, bool)> = wardrobe.presets().map(|preset| (preset.name.as_str(), wardrobe.is_preset_shown(preset))).collect();
    assert_eq!(shown, [("Bir", false), ("İki", true)]);
}

#[test]
fn looks_are_laid_out_in_rows_as_high_as_the_highest_and_go_on_over_the_page() {
    let armour: String = (1..=35).map(|vnum| format!(" {vnum}")).collect();
    let wardrobe = applied(&[&format!("WardrobeItems{armour}"), "WardrobeItems 100 101"]);
    assert_eq!((wardrobe.page_count(WardrobeCategory::Body), wardrobe.page_count(WardrobeCategory::Weapon), wardrobe.page_count(WardrobeCategory::Pet)), (2, 1, 1));
    let cells = |page| wardrobe.page(WardrobeCategory::Body, page).iter().map(|look| (look.vnum, look.cell)).collect::<Vec<_>>();
    assert_eq!((cells(0)[0], cells(0)[9], cells(0)[10], cells(0)[29]), ((1, 0), (10, 9), (11, 20), (30, 49)));
    assert_eq!(cells(1), [(31, 0), (32, 1), (33, 2), (34, 3), (35, 4)]);
    assert_eq!(cells(2), []);
}
