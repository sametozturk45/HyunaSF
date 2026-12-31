//! Unit tests of `src/game/src/wardrobe.rs`; compiled into that module as its `tests` child.

use hyunasf_protocol::generated::constants::{APPLY_MAX_HP, APPLY_MOUNT, APPLY_MOV_SPEED, ITEM_ANTIFLAG_MALE, ITEM_ANTIFLAG_WARRIOR, ITEM_ARMOR, ITEM_PET, PET_PAY, WEAPON_ARROW, WEARABLE_BODY, WEARABLE_WEAPON};
use hyunasf_protocol::generated::tables::{ItemApply, MobTable, PlayerTable};

use super::*;
use crate::gm::GmLevel;
use crate::item_use::ItemUseRegistry;

const OUTFIT: u32 = 41_003;
const OTHER_OUTFIT: u32 = 41_005;
const HAIRDO: u32 = 45_003;
const SASH: u32 = 85_001;
const SWORD_SKIN: u32 = 40_101;
const DAGGER_SKIN: u32 = 40_201;
const REAL_SWORD_SKIN: u32 = 40_103;
const SHAMAN_OUTFIT: u32 = 41_900;
const WOMANS_HAIRDO: u32 = 45_900;
const PET_SEAL: u32 = 57_581;
const LION: u32 = 52_001;
const DRAGON: u32 = 52_002;
/// A mount whose animal the mob table does not have.
const GHOST: u32 = 52_003;
const SWORD: u32 = 19;
const DAGGER: u32 = 1_009;
const ARMOR: u32 = 11_200;
const LION_ANIMAL: u32 = 20_201;
const DRAGON_ANIMAL: u32 = 20_209;

fn tables() -> BootTables {
    let costume = |vnum, sub_type: u32, look_value: u32| ItemTable { vnum, size: 1, kind: ITEM_COSTUME as u8, sub_type: sub_type as u8, values: [0, 0, 0, look_value as i32, 0, 0], ..ItemTable::default() };
    let with_bonus = |proto: ItemTable, kind: u32, value| {
        let mut proto = proto;
        proto.applies[0] = ItemApply { kind: kind as u8, value };
        proto
    };
    let mount = |vnum, animal: u32, speed| {
        let mut proto = costume(vnum, COSTUME_MOUNT, 0);
        proto.applies = [ItemApply { kind: APPLY_MOUNT as u8, value: animal as i32 }, ItemApply { kind: APPLY_MOV_SPEED as u8, value: speed }, ItemApply::default()];
        proto
    };
    let weapon = |vnum, sub_type: u32| ItemTable { vnum, size: 1, kind: ITEM_WEAPON as u8, sub_type: sub_type as u8, wear_flags: WEARABLE_WEAPON, ..ItemTable::default() };
    let items = [
        with_bonus(costume(OUTFIT, COSTUME_BODY, 0), APPLY_MAX_HP, 500),
        with_bonus(costume(OTHER_OUTFIT, COSTUME_BODY, 0), APPLY_MAX_HP, 1_000),
        costume(HAIRDO, COSTUME_HAIR, 141),
        costume(SASH, COSTUME_ACCE, 0),
        costume(SWORD_SKIN, COSTUME_WEAPON, WEAPON_SWORD),
        costume(DAGGER_SKIN, COSTUME_WEAPON, WEAPON_DAGGER),
        costume(REAL_SWORD_SKIN, COSTUME_WEAPON, WEAPON_SWORD),
        ItemTable { anti_flags: ITEM_ANTIFLAG_WARRIOR, ..costume(SHAMAN_OUTFIT, COSTUME_BODY, 0) },
        ItemTable { anti_flags: ITEM_ANTIFLAG_MALE, ..costume(WOMANS_HAIRDO, COSTUME_HAIR, 142) },
        ItemTable { vnum: PET_SEAL, size: 1, kind: ITEM_PET as u8, sub_type: PET_PAY as u8, values: [34_437, 0, 0, 0, 0, 0], ..ItemTable::default() },
        mount(LION, LION_ANIMAL, 30),
        mount(DRAGON, DRAGON_ANIMAL, 60),
        mount(GHOST, 29_999, 60),
        weapon(SWORD, WEAPON_SWORD),
        weapon(DAGGER, WEAPON_DAGGER),
        ItemTable { vnum: ARMOR, size: 2, kind: ITEM_ARMOR as u8, wear_flags: WEARABLE_BODY, ..ItemTable::default() },
    ];
    let animal = |vnum| (vnum, MobTable { vnum, ..MobTable::decode(&mut &vec![0u8; MobTable::WIRE_SIZE][..]).unwrap() });
    BootTables { items: items.into_iter().map(|item| (item.vnum, item)).collect(), mobs: [animal(LION_ANIMAL), animal(DRAGON_ANIMAL), animal(34_437)].into(), ..BootTables::default() }
}

/// A warrior (a man) with these items from cell 0 on, and with `collected` in the wardrobe.
fn collector(carried: &[u32], collected: &[u32], tables: &BootTables) -> PlayerCharacter {
    let table = PlayerTable { id: 900, level: 50, hp: 100, ..PlayerTable::default() };
    logged_in(table, GmLevel::PLAYER, carried, StoredWardrobe { collected: collected.to_vec(), ..StoredWardrobe::default() }, tables)
}

/// The same character as a game master of the lowest rank, who broke nothing.
fn game_master(carried: &[u32], tables: &BootTables) -> PlayerCharacter {
    logged_in(PlayerTable { id: 900, level: 50, hp: 100, ..PlayerTable::default() }, GmLevel::LOW_WIZARD, carried, StoredWardrobe::default(), tables)
}

/// A character as it comes from the db service, in the order of the connection: rank, wardrobe, items.
fn logged_in(table: PlayerTable, level: GmLevel, carried: &[u32], stored: StoredWardrobe, tables: &BootTables) -> PlayerCharacter {
    let mut character = PlayerCharacter::new(7, table, 1);
    character.set_gm_level(level);
    character.load_wardrobe(stored);
    let items = carried.iter().enumerate().map(|(cell, vnum)| PlayerItem { id: cell as u32 + 1, window: WINDOW_INVENTORY, pos: cell as u16, vnum: *vnum, count: 1, ..PlayerItem::default() });
    character.inventory.load(items.collect(), Some(tables));
    character.equipment_loaded(Some(tables));
    character
}

fn use_cell(character: &mut PlayerCharacter, cell: u16, tables: &BootTables) -> ItemChange {
    character.use_item(&ItemPos { window_type: WINDOW_INVENTORY, cell }, Some(tables), &ItemUseRegistry::standard())
}

fn wear(character: &mut PlayerCharacter, vnum: u32, tables: &BootTables) -> WardrobeStep {
    character.change_looks(&WardrobeCommand::Wear { vnum }, tables).unwrap()
}

fn take_off(character: &mut PlayerCharacter, slot: Option<LookSlot>, tables: &BootTables) -> WardrobeStep {
    character.change_looks(&WardrobeCommand::TakeOff { slot }, tables).unwrap()
}

fn listed(character: &PlayerCharacter) -> (u32, u32, u32) {
    (character.table().costume_armor, character.table().costume_hair, character.table().costume_weapon)
}

#[test]
fn every_kind_of_costume_has_its_slot_and_nothing_else_has_one() {
    let tables = tables();
    let slot = |vnum| slot_of_item(tables.item(vnum).unwrap());
    let expected = [(OUTFIT, LookSlot::Body), (HAIRDO, LookSlot::Hair), (SASH, LookSlot::Sash), (SWORD_SKIN, LookSlot::Sword), (DAGGER_SKIN, LookSlot::Dagger), (LION, LookSlot::Mount), (PET_SEAL, LookSlot::Pet)];
    for (vnum, expected) in expected {
        assert_eq!(slot(vnum), Some(expected), "{vnum}");
    }
    assert_eq!((slot(SWORD), slot(ARMOR)), (None, None));
    let arrows = ItemTable { values: [0, 0, 0, WEAPON_ARROW as i32, 0, 0], ..tables.item(SWORD_SKIN).unwrap().clone() };
    assert_eq!(slot_of_item(&arrows), None);
}

/// The words and lines the module of the client reads (`src/client/app/src/game/wardrobe.rs`).
#[test]
fn a_client_is_told_everything_from_the_start() {
    let look = |slot, vnum| ChosenLook { slot, vnum };
    let every_look: Vec<ChosenLook> = LookSlot::ALL.into_iter().zip(1..).map(|(slot, vnum)| look(slot, vnum)).collect();
    let stored = StoredWardrobe {
        collected: (1..=120).collect(),
        looks: every_look,
        presets: vec![LookPreset { number: 2, name: "Kış şöleni".into(), looks: vec![look(LookSlot::TwoHanded, 9), look(LookSlot::Body, 1)] }, LookPreset { number: 5, name: "Boş".into(), looks: Vec::new() }],
    };
    let lines = Wardrobe::from(stored).lines(0, Some(&tables()));
    assert_eq!(lines[0], "WardrobeClear");
    let collected: Vec<Vec<u32>> = lines[1..4].iter().map(|line| line.strip_prefix("WardrobeItems ").unwrap().split(' ').map(|vnum| vnum.parse().unwrap()).collect()).collect();
    assert_eq!(collected.iter().map(Vec::len).collect::<Vec<_>>(), [50, 50, 20]);
    assert_eq!(collected.concat(), (1..=120).collect::<Vec<u32>>());
    assert_eq!(lines[4], "WardrobeLook body=1,hair=2,sash=3,mount=4,pet=5,sword=6,dagger=7,bow=8,two-handed=9,bell=10,fan=11,claw=12");
    assert_eq!(lines[5..], ["WardrobePreset 2 body=1,two-handed=9 Kış şöleni", "WardrobePreset 5 - Boş"]);
    assert_eq!(Wardrobe::default().lines(0, Some(&tables())), ["WardrobeClear", "WardrobeLook -"]);
}

#[test]
fn the_words_of_a_command_are_read_or_refused() {
    use WardrobeCommand as Command;
    assert_eq!(Command::read_break(&["12", "41003"]), Ok(Command::Break { cell: 12, vnum: OUTFIT }));
    for words in [&[][..], &["12"], &["-1", "41003"], &["12", "x"], &["70000", "41003"]] {
        assert_eq!(Command::read_break(words), Err(WardrobeRefusal::Gone));
    }
    assert_eq!((Command::read_wear(&["41003"]), Command::read_wear(&["outfit"])), (Ok(Command::Wear { vnum: OUTFIT }), Err(WardrobeRefusal::NotOwned)));
    assert_eq!(Command::read_take_off(&["two-handed"]), Ok(Command::TakeOff { slot: Some(LookSlot::TwoHanded) }));
    assert_eq!((Command::read_take_off(&["all"]), Command::read_take_off(&["head"])), (Ok(Command::TakeOff { slot: None }), Err(WardrobeRefusal::NotOwned)));
    let name = |words: &[&str]| Command::read_save_preset(words).map(|command| if let Command::SavePreset { name } = command { name } else { panic!("another command") });
    assert_eq!(name(&["Kış", "şöleni"]), Ok("Kış şöleni".to_string()));
    assert_eq!(name(&["ğğğğğğğğğğğğğğğ", "şşş"]), Ok("ğğğğğğğğğğğğğğğ".to_string()), "sixteen characters, no blank at the end");
    assert_eq!((name(&[]), name(&["\u{7}"])), (Err(WardrobeRefusal::PresetName), Err(WardrobeRefusal::PresetName)));
    assert_eq!((Command::read_wear_preset(&["3"]), Command::read_delete_preset(&["300"])), (Ok(Command::WearPreset { number: 3 }), Err(WardrobeRefusal::NotOwned)));
}

#[test]
fn a_look_hides_what_is_worn_and_brings_no_bonuses() {
    let tables = tables();
    let mut character = collector(&[ARMOR, OUTFIT], &[OTHER_OUTFIT, HAIRDO, SASH], &tables);
    let bare_body = character.table().parts[0];
    // Without anything underneath.
    for vnum in [OTHER_OUTFIT, HAIRDO, SASH] {
        wear(&mut character, vnum, &tables);
    }
    assert_eq!(character.table().parts, [OTHER_OUTFIT, 0, 0, 141, SASH]);
    take_off(&mut character, None, &tables);
    assert_eq!(character.table().parts, [bare_body, 0, 0, 0, 0]);

    // Over armor and a real outfit: the health is that of the real one, whatever is shown.
    use_cell(&mut character, 0, &tables);
    use_cell(&mut character, 1, &tables);
    let (points, maximum) = (character.points_packet(), character.vitals.snapshot());
    let step = wear(&mut character, OTHER_OUTFIT, &tables);
    assert_eq!(character.table().parts[0], OTHER_OUTFIT);
    assert_eq!((character.points_packet(), character.vitals.snapshot()), (points.clone(), maximum));
    assert!(step.change.appearance_changed && step.change.saves.is_empty() && step.change.destroys.is_empty());
    assert_eq!(step.change.packets, [character.update_packet().to_wire_bytes()], "the look and nothing else");
    assert_eq!(step.lines, [format!("WardrobeLook body={OTHER_OUTFIT}")]);
    assert_eq!(step.request, Some(WardrobeRequest::KeepLooks { player_id: 900, looks: vec![ChosenLook { slot: LookSlot::Body, vnum: OTHER_OUTFIT }] }));

    // The same look once more changes nothing.
    let again = wear(&mut character, OTHER_OUTFIT, &tables);
    assert_eq!((again.lines, again.request, again.change.appearance_changed), (step.lines, None, false));
    take_off(&mut character, Some(LookSlot::Body), &tables);
    assert_eq!((character.table().parts[0], character.points_packet()), (OUTFIT, points), "the real outfit is seen again");
}

#[test]
fn a_weapon_look_shows_over_its_own_kind_of_weapon_only() {
    let tables = tables();
    let mut character = collector(&[SWORD, DAGGER, REAL_SWORD_SKIN], &[SWORD_SKIN, DAGGER_SKIN], &tables);
    wear(&mut character, SWORD_SKIN, &tables);
    assert_eq!(character.table().parts[1], 0, "empty hands stay empty");
    use_cell(&mut character, 0, &tables);
    assert_eq!(character.table().parts[1], SWORD_SKIN);
    // The real costume lies under the look and is seen when that is taken off.
    use_cell(&mut character, 2, &tables);
    assert_eq!(character.table().parts[1], SWORD_SKIN);
    take_off(&mut character, Some(LookSlot::Sword), &tables);
    assert_eq!(character.table().parts[1], REAL_SWORD_SKIN);

    wear(&mut character, SWORD_SKIN, &tables);
    use_cell(&mut character, 1, &tables);
    assert_eq!(character.table().parts[1], DAGGER);
    wear(&mut character, DAGGER_SKIN, &tables);
    assert_eq!(character.table().parts[1], DAGGER_SKIN);
    assert_eq!(listed(&character).2, DAGGER_SKIN);
}

#[test]
fn the_character_list_follows_the_looks_and_lets_go_of_them() {
    let tables = tables();
    let mut character = collector(&[OUTFIT], &[OTHER_OUTFIT, HAIRDO], &tables);
    wear(&mut character, OTHER_OUTFIT, &tables);
    wear(&mut character, HAIRDO, &tables);
    assert_eq!(listed(&character), (OTHER_OUTFIT, HAIRDO, 0));
    use_cell(&mut character, 0, &tables);
    assert_eq!(listed(&character), (OTHER_OUTFIT, HAIRDO, 0));
    take_off(&mut character, None, &tables);
    assert_eq!(listed(&character), (OUTFIT, 0, 0), "the worn costume, and nothing where only a look was");
    // Without looks the list keeps a costume that was taken off, as before (F4.40).
    let worn = inventory::client_cell((WINDOW_EQUIPMENT, u16::from(equipment::WEAR_COSTUME_BODY)));
    character.use_item(&worn, Some(&tables), &ItemUseRegistry::standard());
    assert_eq!(listed(&character), (OUTFIT, 0, 0));
}

#[test]
fn a_mount_look_changes_the_animal_and_not_the_ride() {
    let tables = tables();
    let mut character = collector(&[LION], &[DRAGON, GHOST], &tables);
    wear(&mut character, DRAGON, &tables);
    assert_eq!((character.shown_mount_vnum(), character.is_riding()), (0, false), "nobody rides a look");

    let change = character.ride_mount(Some(&tables)).unwrap();
    assert!(change.mount_changed);
    assert_eq!((character.mount_vnum(), character.update_packet().mount_vnum, character.additional_info_packet().mount_vnum), (LION_ANIMAL, DRAGON_ANIMAL, DRAGON_ANIMAL));
    let points = character.points_packet();
    let step = take_off(&mut character, Some(LookSlot::Mount), &tables);
    assert!(step.change.mount_changed && step.change.packets.contains(&character.appearance_packets()), "the client reads the mount only when a character appears");
    assert_eq!((character.shown_mount_vnum(), character.points_packet()), (LION_ANIMAL, points));

    // Beside its owner it looks the same as under it.
    character.dismount(Some(&tables));
    assert_eq!(character.walking_mount_vnum(Some(&tables)), Some(LION_ANIMAL));
    wear(&mut character, DRAGON, &tables);
    assert_eq!(character.walking_mount_vnum(Some(&tables)), Some(DRAGON_ANIMAL));
    wear(&mut character, GHOST, &tables);
    assert_eq!(character.walking_mount_vnum(Some(&tables)), Some(LION_ANIMAL), "an animal nobody knows is not shown");
}

#[test]
fn only_a_collected_look_for_the_character_is_worn() {
    let tables = tables();
    let mut character = collector(&[], &[SHAMAN_OUTFIT, WOMANS_HAIRDO, SWORD], &tables);
    let mut refusal = |vnum| character.change_looks(&WardrobeCommand::Wear { vnum }, &tables).unwrap_err();
    assert_eq!(refusal(OUTFIT), WardrobeRefusal::NotOwned);
    assert_eq!((refusal(SHAMAN_OUTFIT), refusal(WOMANS_HAIRDO)), (WardrobeRefusal::WrongWearer, WardrobeRefusal::WrongWearer));
    assert_eq!(refusal(SWORD), WardrobeRefusal::NotACostume);
    // A look from before the character changed its class is kept but not shown.
    character.load_wardrobe(StoredWardrobe { collected: vec![SHAMAN_OUTFIT], looks: vec![ChosenLook { slot: LookSlot::Body, vnum: SHAMAN_OUTFIT }], presets: Vec::new() });
    let bare_body = character.table().parts[0];
    character.equipment_loaded(Some(&tables));
    assert_eq!(character.table().parts[0], bare_body);

    let mut stranger = PlayerCharacter::new(7, PlayerTable::default(), 1);
    assert_eq!(stranger.change_looks(&WardrobeCommand::TakeOff { slot: None }, &tables).unwrap_err(), WardrobeRefusal::Busy, "its wardrobe did not come yet");
}

#[test]
fn a_preset_is_put_on_as_a_whole() {
    let tables = tables();
    let mut character = collector(&[], &[OUTFIT, OTHER_OUTFIT, HAIRDO, SASH], &tables);
    let save = |character: &mut PlayerCharacter, name: &str| character.change_looks(&WardrobeCommand::SavePreset { name: name.into() }, &tables);
    wear(&mut character, OUTFIT, &tables);
    wear(&mut character, HAIRDO, &tables);
    let saved = save(&mut character, "Kış").unwrap();
    assert_eq!(saved.lines, [format!("WardrobePreset 1 body={OUTFIT},hair={HAIRDO} Kış")]);
    assert!(matches!(saved.request, Some(WardrobeRequest::KeepPreset { player_id: 900, preset: LookPreset { number: 1, .. } })));

    take_off(&mut character, None, &tables);
    wear(&mut character, SASH, &tables);
    let worn = character.change_looks(&WardrobeCommand::WearPreset { number: 1 }, &tables).unwrap();
    assert_eq!(worn.lines, [format!("WardrobeLook body={OUTFIT},hair={HAIRDO}")]);
    assert_eq!(character.table().parts, [OUTFIT, 0, 0, 141, 0], "the sash is not part of it");

    // The same name is the same preset; a new one takes the lowest free number, until there are twenty.
    wear(&mut character, OTHER_OUTFIT, &tables);
    assert!(save(&mut character, "Kış").unwrap().lines[0].starts_with(&format!("WardrobePreset 1 body={OTHER_OUTFIT},")));
    assert_eq!(MAXIMUM_PRESET_COUNT, 20);
    for number in 2..=MAXIMUM_PRESET_COUNT {
        assert!(save(&mut character, &format!("Şablon {number}")).unwrap().lines[0].starts_with(&format!("WardrobePreset {number} ")));
    }
    assert_eq!(save(&mut character, "Fazla").unwrap_err(), WardrobeRefusal::PresetLimit);
    assert!(save(&mut character, "Kış").is_ok());
    let delete = |character: &mut PlayerCharacter| character.change_looks(&WardrobeCommand::DeletePreset { number: 4 }, &tables).unwrap();
    let deleted = delete(&mut character);
    assert_eq!((deleted.lines, deleted.request), (vec!["WardrobePresetRemoved 4".to_string()], Some(WardrobeRequest::DeletePreset { player_id: 900, number: 4 })));
    assert_eq!(delete(&mut character).request, None);
    assert_eq!(character.change_looks(&WardrobeCommand::WearPreset { number: 4 }, &tables).unwrap_err(), WardrobeRefusal::NotOwned);
    assert!(save(&mut character, "Fazla").unwrap().lines[0].starts_with("WardrobePreset 4 "));
}

#[test]
fn a_costume_leaves_the_inventory_to_be_broken_and_nothing_is_stored_yet() {
    let tables = tables();
    let mut character = collector(&[OUTFIT, SHAMAN_OUTFIT, WOMANS_HAIRDO], &[], &tables);
    let (item, change) = character.take_costume_to_break(0, OUTFIT, &tables).unwrap();
    assert_eq!((item.id, character.inventory.slot_of_id(1)), (1, None));
    assert!(change.saves.is_empty() && change.destroys.is_empty(), "the db service decides what becomes of the item");
    assert_eq!(change.packets, [inventory::item_delete_packet((WINDOW_INVENTORY, 0)).to_wire_bytes()]);
    character.collect_look(OUTFIT);
    assert!(character.wardrobe().unwrap().is_collected(OUTFIT));
    // A costume for another class may be collected, one for the other sex may not.
    assert!(character.take_costume_to_break(1, SHAMAN_OUTFIT, &tables).is_ok());
    assert_eq!(character.take_costume_to_break(2, WOMANS_HAIRDO, &tables).unwrap_err(), WardrobeRefusal::WrongWearer);
    assert!(character.change_sex());
    assert!(character.take_costume_to_break(2, WOMANS_HAIRDO, &tables).is_ok());
}

#[test]
fn a_change_of_the_sex_empties_the_wardrobe_and_shows_what_is_worn() {
    let tables = tables();
    let mut character = collector(&[OUTFIT], &[OTHER_OUTFIT, HAIRDO], &tables);
    use_cell(&mut character, 0, &tables);
    wear(&mut character, OTHER_OUTFIT, &tables);
    wear(&mut character, HAIRDO, &tables);
    character.change_looks(&WardrobeCommand::SavePreset { name: "Kış".into() }, &tables).unwrap();
    assert_eq!(listed(&character), (OTHER_OUTFIT, HAIRDO, 0));

    assert!(character.change_sex());
    let step = character.empty_wardrobe(Some(&tables));
    assert_eq!(step.request, Some(WardrobeRequest::Empty { player_id: 900 }));
    assert_eq!(step.lines, ["WardrobeClear", "WardrobeLook -"], "the client forgets the presets too");
    assert!(step.change.appearance_changed && step.change.destroys.is_empty(), "real costumes stay");
    assert_eq!(character.table().parts, [OUTFIT, 0, 0, 0, 0]);
    assert_eq!(listed(&character), (OUTFIT, 0, 0));
    assert_eq!(character.wardrobe(), Some(&Wardrobe::default()));

    // The db service forgets the looks of a character whose wardrobe could not be read as well.
    let mut stranger = PlayerCharacter::new(7, PlayerTable { id: 901, ..PlayerTable::default() }, 1);
    let step = stranger.empty_wardrobe(Some(&tables));
    assert_eq!((step.request, step.lines.len(), stranger.wardrobe()), (Some(WardrobeRequest::Empty { player_id: 901 }), 0, None));
}

#[test]
fn what_cannot_be_broken_stays() {
    let tables = tables();
    let mut character = collector(&[OUTFIT, SWORD, HAIRDO, PET_SEAL, SASH], &[HAIRDO], &tables);
    let refusal = |character: &mut PlayerCharacter, cell, vnum| character.take_costume_to_break(cell, vnum, &tables).unwrap_err();
    assert_eq!(refusal(&mut character, 0, OTHER_OUTFIT), WardrobeRefusal::Gone, "another costume than the player saw");
    assert_eq!((refusal(&mut character, 9, OUTFIT), refusal(&mut character, u16::MAX, OUTFIT)), (WardrobeRefusal::Gone, WardrobeRefusal::Gone));
    assert_eq!(refusal(&mut character, 1, SWORD), WardrobeRefusal::NotACostume);
    assert_eq!(refusal(&mut character, 2, HAIRDO), WardrobeRefusal::Owned);
    character.pet_summoned((WINDOW_INVENTORY, 3), Some(&tables));
    assert_eq!(refusal(&mut character, 3, PET_SEAL), WardrobeRefusal::InUse);
    character.pet_dismissed(Some(&tables));
    assert!(character.take_costume_to_break(3, PET_SEAL, &tables).is_ok());
    use_cell(&mut character, 0, &tables);
    let worn = inventory::client_cell((WINDOW_EQUIPMENT, u16::from(equipment::WEAR_COSTUME_BODY)));
    assert_eq!(refusal(&mut character, worn.cell, OUTFIT), WardrobeRefusal::Worn);
    character.inventory.set_offered([5].into());
    assert_eq!(refusal(&mut character, 4, SASH), WardrobeRefusal::Busy);
    assert_eq!(character.inventory.len(), 4, "only the pet item went");
}

#[test]
fn a_costume_that_was_not_broken_comes_back() {
    let tables = tables();
    let mut character = collector(&[OUTFIT], &[], &tables);
    let (item, _) = character.take_costume_to_break(0, OUTFIT, &tables).unwrap();
    let change = character.return_costume(item, &tables);
    assert_eq!((character.inventory.slot_of_id(1), change.saves.len(), change.packets.len()), (Some((WINDOW_INVENTORY, 0)), 0, 1), "it is stored there already");

    // Something else took its place meanwhile.
    let (item, _) = character.take_costume_to_break(0, OUTFIT, &tables).unwrap();
    character.inventory.put(PlayerItem { id: 9, window: WINDOW_INVENTORY, pos: 0, vnum: SWORD, count: 1, ..PlayerItem::default() });
    let change = character.return_costume(item, &tables);
    let slot = character.inventory.slot_of_id(1).unwrap();
    assert_ne!(slot, (WINDOW_INVENTORY, 0));
    assert_eq!((change.saves[0].id, change.saves[0].pos), (1, slot.1));

    // No room at all: it falls to the ground like any item that finds none, and is no longer stored as carried.
    let (item, _) = character.take_costume_to_break(slot.1, OUTFIT, &tables).unwrap();
    for cell in (0..u16::MAX).filter(|cell| hyunasf_protocol::carried_cells::is_carried_cell(*cell)) {
        character.inventory.put(PlayerItem { id: 100 + u32::from(cell), window: WINDOW_INVENTORY, pos: cell, vnum: SWORD, count: 1, ..PlayerItem::default() });
    }
    let change = character.return_costume(item, &tables);
    assert_eq!((change.destroys, change.to_ground[0].id), (vec![1], 1));
}

/// Every costume, mount and pet of [`tables`] for a man, by number: those of other classes too.
const EVERY_LOOK: [u32; 12] = [SWORD_SKIN, REAL_SWORD_SKIN, DAGGER_SKIN, OUTFIT, OTHER_OUTFIT, SHAMAN_OUTFIT, HAIRDO, LION, DRAGON, GHOST, PET_SEAL, SASH];

fn every_look_line() -> String {
    format!("WardrobeItems {}", EVERY_LOOK.map(|vnum| vnum.to_string()).join(" "))
}

#[test]
fn a_game_master_has_every_look_and_those_added_later() {
    let mut tables = tables();
    let mut character = game_master(&[OUTFIT, WOMANS_HAIRDO], &tables);
    assert_eq!(character.wardrobe().unwrap().lines(0, Some(&tables)), ["WardrobeClear".to_string(), every_look_line(), "WardrobeLook -".to_string()]);
    let step = wear(&mut character, OTHER_OUTFIT, &tables);
    assert_eq!(character.table().parts[0], OTHER_OUTFIT);
    assert!(matches!(step.request, Some(WardrobeRequest::KeepLooks { .. })), "what is worn is stored, what is there is not");

    // Who may wear a look is asked as always; what is no costume is not there.
    let mut refusal = |vnum| character.change_looks(&WardrobeCommand::Wear { vnum }, &tables).unwrap_err();
    assert_eq!((refusal(SHAMAN_OUTFIT), refusal(WOMANS_HAIRDO)), (WardrobeRefusal::WrongWearer, WardrobeRefusal::NotOwned));
    assert_eq!((refusal(SWORD), refusal(1)), (WardrobeRefusal::NotOwned, WardrobeRefusal::NotOwned));
    // No real costume is lost for a look that is there already.
    assert_eq!(character.take_costume_to_break(0, OUTFIT, &tables).unwrap_err(), WardrobeRefusal::Owned);
    assert_eq!(character.take_costume_to_break(1, WOMANS_HAIRDO, &tables).unwrap_err(), WardrobeRefusal::WrongWearer);

    let added = ItemTable { vnum: 41_999, ..tables.items[&OUTFIT].clone() };
    tables.items.insert(added.vnum, added);
    assert!(character.wardrobe().unwrap().lines(0, Some(&tables))[1].contains(" 41999 "));
    wear(&mut character, 41_999, &tables);
    assert_eq!(character.table().parts[0], 41_999);

    // A player has what it broke.
    let player = collector(&[], &[OUTFIT], &tables);
    assert_eq!(player.wardrobe().unwrap().lines(0, Some(&tables)), ["WardrobeClear".to_string(), format!("WardrobeItems {OUTFIT}"), "WardrobeLook -".to_string()]);
}

#[test]
fn the_character_list_keeps_the_real_costumes_of_a_game_master() {
    let tables = tables();
    let mut character = game_master(&[OUTFIT], &tables);
    use_cell(&mut character, 0, &tables);
    assert_eq!(listed(&character), (OUTFIT, 0, 0));
    wear(&mut character, OTHER_OUTFIT, &tables);
    wear(&mut character, HAIRDO, &tables);
    assert_eq!(listed(&character), (OTHER_OUTFIT, HAIRDO, 0));
    // Keeping a preset and a refusal change nothing.
    character.change_looks(&WardrobeCommand::SavePreset { name: "Kış".into() }, &tables).unwrap();
    character.change_looks(&WardrobeCommand::Wear { vnum: SHAMAN_OUTFIT }, &tables).unwrap_err();
    assert_eq!(listed(&character), (OTHER_OUTFIT, HAIRDO, 0));
    take_off(&mut character, None, &tables);
    assert_eq!(listed(&character), (OUTFIT, 0, 0), "a look does not stay, though it was never broken");
    // As for a player, a real costume stays listed after it was taken off (F4.40).
    let worn = inventory::client_cell((WINDOW_EQUIPMENT, u16::from(equipment::WEAR_COSTUME_BODY)));
    character.use_item(&worn, Some(&tables), &ItemUseRegistry::standard());
    assert_eq!((character.table().parts[0], listed(&character)), (0, (OUTFIT, 0, 0)));
}

#[test]
fn who_is_no_game_master_any_more_is_left_with_what_was_broken() {
    let tables = tables();
    let look = |slot, vnum| ChosenLook { slot, vnum };
    let looks = vec![look(LookSlot::Body, OTHER_OUTFIT), look(LookSlot::Hair, HAIRDO)];
    let stored = StoredWardrobe { collected: vec![HAIRDO], looks: looks.clone(), presets: vec![LookPreset { number: 1, name: "Kış".into(), looks }] };
    // The list still shows how the game master looked at the logout.
    let table = PlayerTable { id: 900, level: 50, hp: 100, costume_armor: OTHER_OUTFIT, costume_hair: HAIRDO, ..PlayerTable::default() };
    let again = |level| logged_in(table.clone(), level, &[], stored.clone(), &tables);

    let mut player = again(GmLevel::PLAYER);
    assert_eq!((player.table().parts, listed(&player)), ([0, 0, 0, 141, 0], (0, HAIRDO, 0)));
    let look_line = format!("WardrobeLook hair={HAIRDO}");
    assert_eq!(player.wardrobe().unwrap().lines(0, Some(&tables)), ["WardrobeClear".to_string(), format!("WardrobeItems {HAIRDO}"), look_line.clone(), format!("WardrobePreset 1 hair={HAIRDO} Kış")]);
    take_off(&mut player, None, &tables);
    let worn = player.change_looks(&WardrobeCommand::WearPreset { number: 1 }, &tables).unwrap();
    assert_eq!((worn.lines, player.table().parts[0]), (vec![look_line], 0));
    assert_eq!(player.change_looks(&WardrobeCommand::Wear { vnum: OTHER_OUTFIT }, &tables).unwrap_err(), WardrobeRefusal::NotOwned);

    // The same rows for one who still is a game master.
    let still = again(GmLevel::LOW_WIZARD);
    assert_eq!((still.table().parts, listed(&still)), ([OTHER_OUTFIT, 0, 0, 141, 0], (OTHER_OUTFIT, HAIRDO, 0)));
}

#[test]
fn a_game_master_has_every_look_again_after_the_change_of_the_sex() {
    let tables = tables();
    let mut character = game_master(&[OUTFIT], &tables);
    use_cell(&mut character, 0, &tables);
    wear(&mut character, OTHER_OUTFIT, &tables);
    character.change_looks(&WardrobeCommand::SavePreset { name: "Kış".into() }, &tables).unwrap();
    assert!(character.change_sex());
    let step = character.empty_wardrobe(Some(&tables));
    let line_of_a_woman = every_look_line().replace(&format!(" {HAIRDO} "), &format!(" {HAIRDO} {WOMANS_HAIRDO} "));
    assert_eq!(step.lines, ["WardrobeClear".to_string(), line_of_a_woman, "WardrobeLook -".to_string()], "the looks for the new sex; what is worn and the presets are gone");
    assert_eq!((character.table().parts[0], listed(&character)), (OUTFIT, (OUTFIT, 0, 0)));
    wear(&mut character, WOMANS_HAIRDO, &tables);
    assert_eq!(character.table().parts[3], 142);
}
