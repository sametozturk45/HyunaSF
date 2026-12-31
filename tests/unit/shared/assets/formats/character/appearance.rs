//! Unit tests of `src/shared/assets/src/formats/character/appearance.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::formats::character::item_catalog::armor_sub_type;
use crate::formats::character::item_scale::ItemScaleTable;
use crate::formats::client_proto::ClientItemDetails;
use crate::formats::motion::race_data::{Hair, Shape};

const BASE_MODEL: &str = "d:/ymir work/pc/assassin/assassin_novice.gr2";
const ARMOR_VNUM: u32 = 11_400;
const WEDDING_DRESS_VNUM: u32 = 11_901;
const DAGGER_VNUM: u32 = 1_000;
const BOW_VNUM: u32 = 2_000;
const FAN_VNUM: u32 = 7_000;
const ROD_VNUM: u32 = 27_400;
const SASH_VNUM: u32 = 85_001;

fn race_data() -> RaceData {
    let skin = |source: &str, target: &str| SkinReplacement { source: source.to_owned(), target: target.to_owned() };
    RaceData {
        base_model_file: Some("D:/Ymir Work/pc/assassin/assassin_novice.GR2".to_owned()),
        shapes: vec![Shape { index: 7, model_file: "d:/ymir work/pc/assassin/assassin_seven.gr2".to_owned(), skins: vec![skin("a.dds", "d:/skins/red.dds"), skin("b.dds", "d:/skins/gone.dds")] }, Shape { index: 8, model_file: "d:/ymir work/pc/assassin/gone.gr2".to_owned(), skins: Vec::new() }, Shape { index: WEDDING_DRESS_SHAPE, model_file: "d:/ymir work/pc/assassin/assassin_wedding.gr2".to_owned(), skins: Vec::new() }, Shape { index: 100, model_file: "d:/ymir work/pc/assassin/assassin_bear.gr2".to_owned(), skins: Vec::new() }],
        hairs: vec![Hair { index: 3, model_file: "d:/ymir work/pc/assassin/hair/hair_3.gr2".to_owned(), skin: skin("hair.dds", "d:/skins/hair_white.dds") }, Hair { index: 4, model_file: "d:/ymir work/pc/assassin/hair/gone.gr2".to_owned(), skin: skin("hair.dds", "d:/skins/hair_white.dds") }, Hair { index: 5, model_file: "d:/ymir work/pc/assassin/hair/hair_3.gr2".to_owned(), skin: skin("hair.dds", "d:/skins/gone.dds") }],
        ..RaceData::default()
    }
}

fn catalog() -> ItemCatalog {
    let mut catalog = ItemCatalog::default();
    catalog.set_scales(ItemScaleTable::parse(b"85001\tJOB_ASSASSIN\tF\t62\t62\t62\r\n"));
    let mut add = |vnum: u32, item_type: u8, sub_type: u8, look_value: i32, model: Option<&str>| {
        let details = ClientItemDetails { item_type, sub_type, values: [0, 0, 0, look_value, 0, 0], specular: 50, ..ClientItemDetails::default() };
        catalog.insert(ItemEntry { vnum, vnum_range: 0, in_item_table: true, name: String::new(), description: String::new(), summary: String::new(), details, icon_path: None, model_path: model.map(str::to_owned) });
    };
    add(ARMOR_VNUM, item_type::ARMOR, armor_sub_type::BODY, 7, None);
    add(ARMOR_VNUM + 1, item_type::ARMOR, armor_sub_type::BODY, 8, None);
    add(ARMOR_VNUM + 2, item_type::ARMOR, armor_sub_type::BODY, 55, None);
    add(WEDDING_DRESS_VNUM, item_type::ARMOR, armor_sub_type::BODY, WEDDING_DRESS_SHAPE as i32, None);
    add(WEDDING_DRESS_VNUM + 1, item_type::ARMOR, armor_sub_type::BODY, 100, None);
    add(10, item_type::WEAPON, WeaponType::Sword as u8, 0, Some("D:\\Ymir Work\\item\\weapon\\00010.GR2"));
    add(DAGGER_VNUM, item_type::WEAPON, WeaponType::Dagger as u8, 0, Some("d:/ymir work/item/weapon/01000.gr2"));
    add(BOW_VNUM, item_type::WEAPON, WeaponType::Bow as u8, 0, Some("d:/ymir work/item/weapon/02000.gr2"));
    add(FAN_VNUM, item_type::WEAPON, WeaponType::Fan as u8, 0, Some("d:/ymir work/item/weapon/07000.gr2"));
    add(3_000, item_type::WEAPON, WeaponType::TwoHanded as u8, 0, None);
    add(3_010, item_type::WEAPON, WeaponType::TwoHanded as u8, 0, Some("d:/ymir work/item/weapon/gone.gr2"));
    add(40_100, item_type::COSTUME, costume_sub_type::WEAPON, WeaponType::Bell as i32, Some("d:/ymir work/item/weapon/costume_bell.gr2"));
    add(ROD_VNUM, item_type::ROD, 0, 0, Some("d:/ymir work/item/weapon/rod.gr2"));
    add(*PICKAXE_VNUMS.start(), item_type::PICK, 0, 0, Some("d:/ymir work/item/weapon/pick.gr2"));
    add(*BOUQUET_VNUMS.start(), item_type::WEAPON, WeaponType::Bell as u8, 0, Some("d:/ymir work/item/weapon/bouquet.gr2"));
    add(SASH_VNUM, item_type::COSTUME, costume_sub_type::SASH, 0, Some("d:/ymir work/item/wing/sash.gr2"));
    add(SASH_VNUM + 100, item_type::COSTUME, costume_sub_type::SASH, 0, Some("d:/ymir work/item/wing/unscaled.gr2"));
    catalog
}

/// Every path exists except the ones named `gone`.
fn everything_but_gone(path: &str) -> bool {
    !path.contains("gone")
}

fn with_source<Output>(race: PlayerRace, run: impl FnOnce(&AppearanceSource<'_>) -> Output) -> Output {
    let (race_data, items) = (race_data(), catalog());
    run(&AppearanceSource { race, race_data: &race_data, items: &items, assets: &everything_but_gone })
}

fn reasons(unresolved: &[UnresolvedPart]) -> Vec<(AppearancePart, UnresolvedReason)> {
    unresolved.iter().map(|entry| (entry.part, entry.reason.clone())).collect()
}

#[test]
fn an_armor_item_selects_its_shape_and_keeps_the_skins_that_exist() {
    with_source(PlayerRace::AssassinFemale, |source| {
        let body = resolve_body(source, ARMOR_VNUM);
        let appearance = body.value.unwrap();
        assert_eq!((appearance.shape, appearance.model_path.as_str(), appearance.uses_base_model), (7, "d:/ymir work/pc/assassin/assassin_seven.gr2", false));
        assert_eq!(appearance.skins.len(), 1);
        assert_eq!(appearance.skins[0].target, "d:/skins/red.dds");
        assert!((appearance.specular_power - 0.5).abs() < 1e-6);
        assert_eq!(reasons(&body.unresolved), [(AppearancePart::Body, UnresolvedReason::TextureNotInPacks { path: "d:/skins/gone.dds".to_owned() })]);
    });
}

#[test]
fn the_body_falls_back_to_the_base_model() {
    with_source(PlayerRace::AssassinFemale, |source| {
        // 0 and 1 are bare shape numbers; without an entry they are the base model and nothing is wrong.
        let naked = resolve_body(source, 0);
        assert_eq!(naked.value.as_ref().map(|body| (body.shape, body.model_path.as_str(), body.uses_base_model)), Some((0, BASE_MODEL, true)));
        assert!(naked.unresolved.is_empty());
        // A number that is no item is a shape number.
        assert_eq!(resolve_body(source, 7).value.unwrap().model_path, "d:/ymir work/pc/assassin/assassin_seven.gr2");
        let unknown_shape = resolve_body(source, ARMOR_VNUM + 2);
        assert_eq!(unknown_shape.value.unwrap().model_path, BASE_MODEL);
        assert_eq!(reasons(&unknown_shape.unresolved), [(AppearancePart::Body, UnresolvedReason::UnknownShape { shape: 55 })]);
        let missing_model = resolve_body(source, ARMOR_VNUM + 1);
        assert_eq!(missing_model.value.as_ref().map(|body| (body.shape, body.uses_base_model)), Some((8, true)));
        assert_eq!(reasons(&missing_model.unresolved), [(AppearancePart::Body, UnresolvedReason::ModelNotInPacks { path: "d:/ymir work/pc/assassin/gone.gr2".to_owned() })]);
    });
    let (items, empty_race) = (catalog(), RaceData::default());
    let body = resolve_body(&AppearanceSource { race: PlayerRace::SuraMale, race_data: &empty_race, items: &items, assets: &EveryAssetPresent }, 0);
    assert_eq!((body.value, reasons(&body.unresolved)), (None, vec![(AppearancePart::Body, UnresolvedReason::RaceHasNoModel)]));
}

#[test]
fn the_hair_part_is_the_hair_index() {
    with_source(PlayerRace::AssassinFemale, |source| {
        let hair = resolve_hair(source, 3);
        assert_eq!(
            hair.value,
            Some(HairAppearance {
                hair_index: 3,
                model_path: "d:/ymir work/pc/assassin/hair/hair_3.gr2".to_owned(),
                skin: Some(SkinReplacement { source: "hair.dds".to_owned(), target: "d:/skins/hair_white.dds".to_owned() })
            })
        );
        assert_eq!(resolve_hair(source, 0), PartResolution::nothing());
        assert_eq!(reasons(&resolve_hair(source, 9).unresolved), [(AppearancePart::Hair, UnresolvedReason::UnknownHair { hair_index: 9 })]);
        let missing_model = resolve_hair(source, 4);
        assert_eq!((missing_model.value, missing_model.unresolved.len()), (None, 1));
        let missing_texture = resolve_hair(source, 5);
        assert_eq!(missing_texture.value.unwrap().skin, None);
        assert_eq!(reasons(&missing_texture.unresolved), [(AppearancePart::Hair, UnresolvedReason::TextureNotInPacks { path: "d:/skins/gone.dds".to_owned() })]);
    });
}

#[test]
fn weapons_hang_on_the_hands_their_type_asks_for() {
    let hands = |race: PlayerRace, weapon_part: u32, mounted: bool| with_source(race, |source| resolve_weapon(source, weapon_part, 0, mounted));
    let models = |resolution: &PartResolution<WeaponAppearance>| resolution.value.as_ref().unwrap().models.iter().map(|model| (model.hand, model.bone_name)).collect::<Vec<_>>();

    let sword = hands(PlayerRace::WarriorMale, 10, false);
    assert_eq!(models(&sword), [(WeaponHand::Right, "equip_right_hand")]);
    assert_eq!(sword.value.as_ref().unwrap().models[0].model_path, "d:/ymir work/item/weapon/00010.gr2", "paths are normalised");
    assert_eq!(models(&hands(PlayerRace::AssassinFemale, DAGGER_VNUM, false)), [(WeaponHand::Right, "equip_right"), (WeaponHand::Left, "equip_left")]);
    assert_eq!(models(&hands(PlayerRace::AssassinMale, BOW_VNUM, false)), [(WeaponHand::Left, "equip_left")]);
    assert_eq!(models(&hands(PlayerRace::ShamanFemale, FAN_VNUM, false)), [(WeaponHand::Right, "equip_right")]);
    assert_eq!(models(&hands(PlayerRace::ShamanFemale, FAN_VNUM, true)), [(WeaponHand::Right, "equip_right"), (WeaponHand::Left, "equip_left")]);
    // A weapon costume takes its type from value 3.
    assert_eq!(hands(PlayerRace::ShamanMale, 40_100, false).value.unwrap().weapon_type, Some(WeaponType::Bell));
    // The wolfman's tools use another bone than his claws.
    assert_eq!(models(&hands(PlayerRace::WolfmanMale, ROD_VNUM, false)), [(WeaponHand::Right, "equip_right")]);
    assert_eq!(models(&hands(PlayerRace::WolfmanMale, 10, false)), [(WeaponHand::Right, "equip_right_weapon")]);

    // A warrior has no left hand bone: a bow draws nothing, and says so.
    let warrior_bow = hands(PlayerRace::WarriorMale, BOW_VNUM, false);
    assert!(warrior_bow.value.as_ref().unwrap().models.is_empty());
    assert_eq!(reasons(&warrior_bow.unresolved), [(AppearancePart::LeftWeapon, UnresolvedReason::RaceHasNoBone)]);
}

#[test]
fn unresolvable_weapons_are_reported_not_failed() {
    with_source(PlayerRace::WarriorMale, |source| {
        assert_eq!(resolve_weapon(source, 0, 0, false), PartResolution::nothing());
        let unknown = resolve_weapon(source, 99_999, 0, false);
        assert_eq!((unknown.value, reasons(&unknown.unresolved)), (None, vec![(AppearancePart::Weapon, UnresolvedReason::UnknownItem { vnum: 99_999 })]));
        // Known item without a model: nothing is drawn, the weapon (and its motion mode) is still known.
        let no_model = resolve_weapon(source, 3_000, 0, false);
        assert_eq!(no_model.value.as_ref().map(|weapon| (weapon.weapon_type, weapon.models.len())), Some((Some(WeaponType::TwoHanded), 0)));
        assert_eq!(reasons(&no_model.unresolved), [(AppearancePart::Weapon, UnresolvedReason::ItemHasNoModel { vnum: 3_000 })]);
        assert_eq!(weapon_motion_mode(source.items, 3_000, 0, false), MotionMode::TwoHandSword);
        assert_eq!(no_model.value.unwrap().hand_bones, ["equip_right_hand"], "a glow still finds the hand");
        let missing_file = resolve_weapon(source, 3_010, 0, false);
        assert_eq!(reasons(&missing_file.unresolved), [(AppearancePart::Weapon, UnresolvedReason::ModelNotInPacks { path: "d:/ymir work/item/weapon/gone.gr2".to_owned() })]);
    });
}

#[test]
fn the_motion_mode_follows_the_weapon_and_the_mount() {
    let items = catalog();
    let mode = |weapon_part: u32, mounted: bool| weapon_motion_mode(&items, weapon_part, 0, mounted);
    assert_eq!((mode(0, false), mode(0, true)), (MotionMode::General, MotionMode::Horse));
    assert_eq!((mode(10, false), mode(10, true)), (MotionMode::OneHandSword, MotionMode::HorseOneHandSword));
    assert_eq!((mode(DAGGER_VNUM, false), mode(DAGGER_VNUM, true)), (MotionMode::DualHandSword, MotionMode::HorseDualHandSword));
    assert_eq!((mode(BOW_VNUM, false), mode(BOW_VNUM, true)), (MotionMode::Bow, MotionMode::HorseBow));
    assert_eq!((mode(FAN_VNUM, false), mode(FAN_VNUM, true)), (MotionMode::Fan, MotionMode::HorseFan));
    assert_eq!(mode(40_100, false), MotionMode::Bell);
    assert_eq!((mode(ROD_VNUM, false), mode(ROD_VNUM, true)), (MotionMode::Fishing, MotionMode::Horse));
    assert_eq!((mode(*PICKAXE_VNUMS.start(), false), mode(*PICKAXE_VNUMS.start(), true)), (MotionMode::General, MotionMode::Horse));
    assert_eq!(mode(99_999, false), MotionMode::General, "an unknown item has no weapon type");
    for weapon_type in [WeaponType::Arrow, WeaponType::MountSpear, WeaponType::Quiver] {
        assert_eq!(weapon_type.motion_mode(false), MotionMode::General);
    }
    assert_eq!(WeaponType::from_number(8), Some(WeaponType::Claw));
    assert_eq!((WeaponType::from_number(10), WeaponType::from_number(-1)), (None, None));
    assert_eq!((WeaponType::Claw.motion_mode(false), WeaponType::Claw.motion_mode(true)), (MotionMode::Claw, MotionMode::HorseClaw));
}

#[test]
fn a_sash_hangs_on_the_spine_with_its_scale() {
    with_source(PlayerRace::AssassinFemale, |source| {
        let sash = resolve_sash(source, SASH_VNUM, 0).value.unwrap();
        assert_eq!((sash.item_vnum, sash.model_path.as_str(), sash.bone_name, sash.back_effect), (SASH_VNUM, "d:/ymir work/item/wing/sash.gr2", "Bip01 Spine2", false));
        assert!(sash.scale.is_some_and(|scale| (scale[0] - 0.62).abs() < 1e-6));
        // +500 marks the back effect and stands for the same item.
        let marked = resolve_sash(source, SASH_VNUM + 500, 0).value.unwrap();
        assert_eq!((marked.item_vnum, marked.back_effect), (SASH_VNUM, true));
        assert_eq!(resolve_sash(source, SASH_VNUM + 100, 0).value.unwrap().scale, None);
        assert_eq!(resolve_sash(source, 0, 0), PartResolution::nothing());
        assert_eq!(reasons(&resolve_sash(source, 86_000, 0).unresolved), [(AppearancePart::Sash, UnresolvedReason::UnknownItem { vnum: 86_000 })]);
        assert_eq!(reasons(&resolve_sash(source, ARMOR_VNUM, 0).unresolved), [(AppearancePart::Sash, UnresolvedReason::ItemHasNoModel { vnum: ARMOR_VNUM })]);
    });
}

#[test]
fn outfits_hide_weapon_and_sash() {
    with_source(PlayerRace::AssassinFemale, |source| {
        let parts = |armor: u32, weapon: u32| CharacterParts::from([armor, weapon, 0, 3, SASH_VNUM]);
        let dressed = resolve_appearance(source, parts(WEDDING_DRESS_VNUM, DAGGER_VNUM), false);
        assert_eq!(dressed.body.as_ref().unwrap().shape, WEDDING_DRESS_SHAPE);
        assert_eq!((dressed.weapon.is_none(), dressed.sash.is_none(), dressed.motion_mode), (true, true, MotionMode::WeddingDress));
        let hidden = UnresolvedReason::HiddenByOutfit { shape: WEDDING_DRESS_SHAPE };
        assert_eq!(reasons(&dressed.unresolved), [(AppearancePart::Weapon, hidden.clone()), (AppearancePart::Sash, hidden)]);
        assert_eq!(dressed.sash_item_vnum, None);
        // A bouquet stays in the hand.
        let with_bouquet = resolve_appearance(source, parts(WEDDING_DRESS_VNUM, *BOUQUET_VNUMS.start()), false);
        assert_eq!(with_bouquet.weapon.unwrap().models.len(), 1);
        assert_eq!(with_bouquet.motion_mode, MotionMode::WeddingDress);
        let animal = resolve_appearance(source, parts(WEDDING_DRESS_VNUM + 1, DAGGER_VNUM), true);
        assert_eq!((animal.weapon.is_none(), animal.sash.is_none(), animal.motion_mode), (true, true, MotionMode::Horse));
    });
}

#[test]
fn a_whole_character_resolves_in_part_order() {
    with_source(PlayerRace::AssassinFemale, |source| {
        let appearance = resolve_appearance(source, CharacterParts::from([ARMOR_VNUM, DAGGER_VNUM, 12_345, 3, SASH_VNUM]), false);
        assert_eq!(appearance.body.unwrap().shape, 7);
        assert_eq!(appearance.hair.unwrap().hair_index, 3);
        assert_eq!(appearance.weapon.unwrap().models.len(), 2);
        assert_eq!((appearance.sash.unwrap().item_vnum, appearance.sash_item_vnum), (SASH_VNUM, Some(SASH_VNUM)));
        let without_model = resolve_appearance(source, CharacterParts::from([0, 0, 0, 0, ARMOR_VNUM]), false);
        assert_eq!((without_model.sash.is_none(), without_model.sash_item_vnum), (true, Some(ARMOR_VNUM)), "wings may be an effect only");
        assert_eq!(appearance.motion_mode, MotionMode::DualHandSword);
        // Only the armor's missing skin texture is reported; the head part is ignored.
        assert_eq!(appearance.unresolved.len(), 1);
        assert_eq!(appearance.unresolved[0].to_string(), "gövde: doku paketlerde yok: d:/skins/gone.dds");
    });
}
