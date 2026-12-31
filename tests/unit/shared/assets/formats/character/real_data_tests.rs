//! The appearance resolution against the client's real tables and packs. Every test returns silently when the packs
//! are not in the repository. The full scan prints a report:
//! `cargo test --release -p hyunasf-assets every_wearable_item_resolves_to_a_model -- --ignored --nocapture`.

use std::collections::{BTreeMap, HashSet};

use super::appearance::{AppearancePart, AppearanceSource, CharacterParts, PartResolution, UnresolvedReason, WeaponHand, WeaponType, resolve_appearance, resolve_body, resolve_hair, resolve_sash, resolve_weapon};
use super::equipment_shine::{EQUIPMENT_SHINE_PATH, EquipmentShineTable};
use super::item_catalog::{ItemCatalog, ItemEntry, armor_sub_type, costume_sub_type, item_type};
use super::item_scale::PlayerSex;
use crate::client_pack::PackCollection;
use crate::formats::effect::effect_data::EffectData;
use crate::formats::motion::motion_names::MotionMode;
use crate::formats::motion::player_motion_table::{PlayerJob, PlayerRace};
use crate::formats::motion::race_data::RaceData;
use crate::formats::test_packs::packs;

/// The language whose item table the tests read (every language holds the same vnums).
const LANGUAGE: &str = "tr";
/// How many examples of each failure the report prints.
const EXAMPLE_LIMIT: usize = 5;

/// `CItemData::EItemAntiFlag`: who may not wear an item.
mod anti_flag {
    pub const FEMALE: u32 = 1 << 0;
    pub const MALE: u32 = 1 << 1;
    pub const WARRIOR: u32 = 1 << 2;
    pub const ASSASSIN: u32 = 1 << 3;
    pub const SURA: u32 = 1 << 4;
    pub const SHAMAN: u32 = 1 << 5;
    pub const WOLFMAN: u32 = 1 << 18;
}

fn wearable_by(item: &ItemEntry, race: PlayerRace) -> bool {
    let sex_flag = match PlayerSex::of(race) {
        PlayerSex::Male => anti_flag::MALE,
        PlayerSex::Female => anti_flag::FEMALE,
    };
    let job_flag = match race.job() {
        PlayerJob::Warrior => anti_flag::WARRIOR,
        PlayerJob::Assassin => anti_flag::ASSASSIN,
        PlayerJob::Sura => anti_flag::SURA,
        PlayerJob::Shaman => anti_flag::SHAMAN,
        PlayerJob::Wolfman => anti_flag::WOLFMAN,
    };
    item.details.anti_flags & (sex_flag | job_flag) == 0
}

fn race_data(packs: &PackCollection, race: PlayerRace) -> RaceData {
    RaceData::parse(&packs.read(race.description_file()).expect("the race description is in the packs")).expect("the race description parses")
}

/// The table items of one kind a race may wear, sorted by vnum.
fn wearable_items(items: &ItemCatalog, race: PlayerRace, is_kind: impl Fn(&ItemEntry) -> bool) -> Vec<&ItemEntry> {
    let mut wearable: Vec<&ItemEntry> = items.iter().filter(|item| item.in_item_table && is_kind(item) && wearable_by(item, race)).collect();
    wearable.sort_by_key(|item| item.vnum);
    wearable
}

fn is_body_armor(item: &ItemEntry) -> bool {
    (item.details.item_type == item_type::ARMOR && item.details.sub_type == armor_sub_type::BODY) || item.is_costume(costume_sub_type::BODY)
}

fn is_held_weapon(item: &ItemEntry) -> bool {
    let is_weapon = item.details.item_type == item_type::WEAPON && !matches!(WeaponType::of(item), Some(WeaponType::Arrow | WeaponType::Quiver) | None);
    is_weapon || item.is_costume(costume_sub_type::WEAPON)
}

#[test]
fn a_dressed_warrior_resolves_against_the_real_tables() {
    let Some(packs) = packs() else { return };
    let items = ItemCatalog::from_packs(&packs, LANGUAGE).unwrap();
    assert!(items.len() > 10_000, "{} items", items.len());
    let race = PlayerRace::WarriorMale;
    let race_data = race_data(&packs, race);
    let source = AppearanceSource { race, race_data: &race_data, items: &items, assets: &packs };

    // Sword+9 (vnum 19) and the first warrior armor the table holds.
    let armor = wearable_items(&items, race, |item| item.details.item_type == item_type::ARMOR && item.details.sub_type == armor_sub_type::BODY)[0];
    let appearance = resolve_appearance(&source, CharacterParts::from([armor.vnum, 19, 0, 0, 0]), false);
    let body = appearance.body.expect("the armor has a model");
    assert!(!body.uses_base_model && packs.contains(&body.model_path), "{body:?}");
    let weapon = appearance.weapon.expect("the sword is known");
    assert_eq!((weapon.weapon_type, weapon.models.len()), (Some(WeaponType::Sword), 1));
    assert_eq!((weapon.models[0].hand, weapon.models[0].bone_name), (WeaponHand::Right, "equip_right_hand"));
    assert!(packs.contains(&weapon.models[0].model_path));
    assert_eq!(appearance.motion_mode, MotionMode::OneHandSword);
    assert!(appearance.sash.is_none() && appearance.unresolved.is_empty(), "{:?}", appearance.unresolved);

    // No armor at all is the race's base model.
    let naked = resolve_body(&source, 0).value.expect("the base model exists");
    assert!(packs.contains(&naked.model_path));
}

/// Counts of one kind of part for one race.
#[derive(Default)]
struct Tally {
    total: usize,
    resolved: usize,
    /// Failure label -> examples (`vnum / value: reason`).
    failures: BTreeMap<&'static str, Vec<String>>,
}

impl Tally {
    fn record<Value>(&mut self, label: String, resolution: &PartResolution<Value>, is_resolved: impl Fn(&Value) -> bool) {
        self.total += 1;
        if resolution.value.as_ref().is_some_and(is_resolved) && resolution.unresolved.iter().all(|entry| matches!(entry.reason, UnresolvedReason::TextureNotInPacks { .. })) {
            self.resolved += 1;
        }
        for entry in &resolution.unresolved {
            let kind = match entry.reason {
                UnresolvedReason::UnknownItem { .. } => "tabloda yok",
                UnresolvedReason::ItemHasNoModel { .. } => "item_list'te model yok",
                UnresolvedReason::UnknownShape { .. } => "ırkta şekil yok",
                UnresolvedReason::UnknownHair { .. } => "ırkta saç yok",
                UnresolvedReason::HairHasNoModel { .. } => "saçın modeli yok",
                UnresolvedReason::ModelNotInPacks { .. } => "model pakette yok",
                UnresolvedReason::TextureNotInPacks { .. } => "doku pakette yok (parça çizilir)",
                UnresolvedReason::RaceHasNoBone => "ırkta kemik yok",
                UnresolvedReason::HiddenByOutfit { .. } => "kıyafet gizliyor",
                UnresolvedReason::RaceHasNoModel => "ırkta model yok",
            };
            // The second hand of a dagger repeats the right hand's reason.
            if entry.part == AppearancePart::LeftWeapon && !matches!(entry.reason, UnresolvedReason::RaceHasNoBone) {
                continue;
            }
            self.failures.entry(kind).or_default().push(format!("{label}: {}", entry.reason));
        }
    }

    fn print(&self, title: &str) {
        println!("  {title}: {} / {} çözüldü", self.resolved, self.total);
        for (kind, examples) in &self.failures {
            println!("    {kind}: {} (ör. {})", examples.len(), examples.iter().take(EXAMPLE_LIMIT).cloned().collect::<Vec<_>>().join(" | "));
        }
    }
}

#[test]
#[ignore = "scans every wearable item of the client; run with --ignored --nocapture"]
fn every_wearable_item_resolves_to_a_model() {
    let Some(packs) = packs() else { return };
    let items = ItemCatalog::from_packs(&packs, LANGUAGE).unwrap();
    println!("eşya kataloğu: {} eşya ({} tabloda, {} modelli)", items.len(), items.iter().filter(|item| item.in_item_table).count(), items.iter().filter(|item| item.model_path.is_some()).count());
    let (mut total, mut resolved) = (0, 0);
    for race in PlayerRace::ALL {
        let race_data = race_data(&packs, race);
        let source = AppearanceSource { race, race_data: &race_data, items: &items, assets: &packs };
        println!("{race:?}: {} şekil, {} saç", race_data.shapes.len(), race_data.hairs.len());

        let mut armors = Tally::default();
        for item in wearable_items(&items, race, is_body_armor) {
            armors.record(format!("{} (şekil {})", item.vnum, item.look_value()), &resolve_body(&source, item.vnum), |body| !body.uses_base_model);
        }
        let mut weapons = Tally::default();
        for item in wearable_items(&items, race, is_held_weapon) {
            weapons.record(item.vnum.to_string(), &resolve_weapon(&source, item.vnum, 0, false), |weapon| !weapon.models.is_empty());
        }
        let mut hair_items = Tally::default();
        for item in wearable_items(&items, race, |item| item.is_costume(costume_sub_type::HAIR)) {
            hair_items.record(format!("{} (saç {})", item.vnum, item.look_value()), &resolve_hair(&source, item.look_value() as u32), |_| true);
        }
        let mut hair_entries = Tally::default();
        for hair in &race_data.hairs {
            hair_entries.record(format!("saç {}", hair.index), &resolve_hair(&source, hair.index), |_| true);
        }
        let mut sashes = Tally::default();
        let mut unscaled_sashes = Vec::new();
        for item in wearable_items(&items, race, |item| item.is_costume(costume_sub_type::SASH)) {
            let resolution = resolve_sash(&source, item.vnum, 0);
            if resolution.value.as_ref().is_some_and(|sash| sash.scale.is_none()) {
                unscaled_sashes.push(item.vnum);
            }
            sashes.record(item.vnum.to_string(), &resolution, |_| true);
        }
        armors.print("zırh / gövde kostümü");
        weapons.print("silah / silah kostümü");
        hair_items.print("saç kostümü eşyası");
        hair_entries.print("ırkın saç girdisi");
        sashes.print("kuşak");
        if !unscaled_sashes.is_empty() {
            println!("    item_scale.txt'de ölçeği olmayan kuşak: {} (ör. {:?})", unscaled_sashes.len(), &unscaled_sashes[..unscaled_sashes.len().min(EXAMPLE_LIMIT)]);
        }
        for tally in [&armors, &weapons, &hair_items, &hair_entries, &sashes] {
            total += tally.total;
            resolved += tally.resolved;
        }
        // The bulk of what a race may wear must resolve; the report above lists the rest.
        assert!(armors.resolved * 10 >= armors.total * 8, "{race:?}: {} / {} armors", armors.resolved, armors.total);
        assert!(weapons.resolved * 10 >= weapons.total * 8, "{race:?}: {} / {} weapons", weapons.resolved, weapons.total);
    }
    println!("toplam: {resolved} / {total} çözüldü");
}

/// Every item can lie on the ground: it has a name, and its drop model (its own, or the bag) is in the packs.
#[test]
fn items_have_names_and_drop_models() {
    use super::item_catalog::DEFAULT_DROP_MODEL_PATH;
    let Some(packs) = packs() else { return };
    let items = ItemCatalog::from_packs(&packs, LANGUAGE).unwrap();
    let in_packs = |path: &str| packs.contains(&path.trim().replace('\\', "/").to_lowercase());
    assert!(in_packs(DEFAULT_DROP_MODEL_PATH), "the bag model is missing");
    // Gold (vnum 1) and a potion.
    let (gold, potion) = (items.get(1).expect("gold"), items.get(27_001).expect("potion"));
    println!("gold: {:?} -> {} · potion: {:?} -> {}", gold.name, gold.drop_model_path(), potion.name, potion.drop_model_path());
    assert!(!gold.name.is_empty() && !potion.name.is_empty() && in_packs(gold.drop_model_path()) && in_packs(potion.drop_model_path()));
    let table_items: Vec<&ItemEntry> = items.iter().filter(|item| item.in_item_table).collect();
    let unnamed = table_items.iter().filter(|item| item.name.is_empty()).count();
    let mut missing_models: Vec<&str> = table_items.iter().map(|item| item.drop_model_path()).filter(|path| !in_packs(path)).collect();
    missing_models.sort_unstable();
    missing_models.dedup();
    println!("{} items · {unnamed} without a name · {} drop models missing from the packs {:?}", table_items.len(), missing_models.len(), &missing_models[..missing_models.len().min(EXAMPLE_LIMIT)]);
    assert!(unnamed * 100 < table_items.len(), "{unnamed} items without a name");
}

#[test]
fn everything_that_glows_is_a_costume_with_a_readable_effect_on_each_race_that_may_wear_it() {
    let Some(packs) = packs() else { return };
    // The table came with the costume sets, whose packs the original client does not have.
    if !packs.contains(EQUIPMENT_SHINE_PATH) {
        return;
    }
    let items = ItemCatalog::from_packs(&packs, LANGUAGE).unwrap();
    let table = EquipmentShineTable::parse(&packs.read(EQUIPMENT_SHINE_PATH).unwrap());
    assert!(table.len() >= 18 && table.rejected_lines.is_empty(), "{} entries, rejected: {:?}", table.len(), table.rejected_lines);
    let (mut read_effects, mut broken_effects) = (HashSet::new(), Vec::new());
    for (vnum, shine) in table.iter() {
        let item = items.get(vnum).unwrap_or_else(|| panic!("{vnum} is in the item table"));
        assert!([costume_sub_type::BODY, costume_sub_type::WEAPON, costume_sub_type::SASH].into_iter().any(|sub_type| item.is_costume(sub_type)), "{vnum} is an outfit, a weapon costume or a sash");
        if read_effects.insert(shine.effect_file.as_str()) {
            let effect = EffectData::parse(&packs.read(&shine.effect_file).unwrap_or_else(|error| panic!("{vnum}: {error:#}")), &shine.effect_file).unwrap();
            let missing_meshes: Vec<&str> = effect.meshes.iter().map(|mesh| mesh.mesh_file.as_str()).filter(|path| packs.read(path).is_err()).collect();
            if !effect.unreadable_elements.is_empty() || !missing_meshes.is_empty() {
                broken_effects.push(format!("{vnum} {}: {:?} {missing_meshes:?}", shine.effect_file, effect.unreadable_elements));
            }
        }
    }
    assert!(broken_effects.is_empty(), "{broken_effects:#?}");
    for race in PlayerRace::ALL {
        let race_data = race_data(&packs, race);
        let source = AppearanceSource { race, race_data: &race_data, items: &items, assets: &packs };
        for (vnum, _) in table.iter().filter(|(vnum, _)| items.get(*vnum).is_some_and(|item| item.is_costume(costume_sub_type::WEAPON) && wearable_by(item, race))) {
            let weapon = resolve_weapon(&source, vnum, 0, false).value.unwrap();
            let expected_hands = if weapon.weapon_type == Some(WeaponType::Dagger) { 2 } else { 1 };
            assert_eq!(weapon.hand_bones.len(), expected_hands, "{vnum} on {race:?}");
        }
    }
}
