//! Unit tests of `src/client/app/src/game/item_tooltip.rs` and its child modules; compiled into that module as
//! its `tests` child.

use std::collections::HashMap;

use hyunasf_assets::formats::client_proto::ClientItemDetails;
use hyunasf_protocol::apply_types::{APPLY_ATTBONUS_STONE, APPLY_HIT_PCT, APPLY_RANDOM, APPLY_SUNGMA_STR};
use hyunasf_protocol::generated::constants::{
    APPLY_ATT_SPEED, APPLY_MAX_HP, APPLY_STR, ITEM_SOCKET_UNIQUE_REMAIN_TIME, LIMIT_REAL_TIME, LIMIT_REAL_TIME_START_FIRST_USE, LIMIT_TIMER_BASED_ON_WEAR, METIN_GOLD, USE_ABILITY_UP, USE_POTION, WEARABLE_BODY, WEARABLE_WEAPON,
};

use super::*;

const NOW_SECONDS: i64 = 1_000_000;

fn texts() -> InterfaceTexts {
    let mut texts = InterfaceTexts::default();
    let lines = [
        "TOOLTIP_ITEM_LIMIT_LEVEL\tSeviye: %d",
        "TOOLTIP_ITEM_ATT_POWER\tSaldırı %d - %d",
        "TOOLTIP_ITEM_ATT_POWER_ONE_ARG\tSaldırı %d",
        "TOOLTIP_ITEM_MAGIC_ATT_POWER\tBüyü %d - %d",
        "TOOLTIP_ITEM_DEF_GRADE\tDefans %d",
        "TOOLTIP_ITEM_MAGIC_DEF_POWER\tBüyü savunması %d",
        "TOOLTIP_MAX_HP\tMax. HP +%d\tSA",
        "TOOLTIP_STR\tGüç +%d\tSA",
        "TOOLTIP_ATT_SPEED\tSaldırı hızı +%d%%\tSA",
        "TOOLTIP_ITEM_WEARABLE_JOB\t[ Giyilebilir ]",
        "TOOLTIP_WARRIOR\tSavaşçı",
        "TOOLTIP_ASSASSIN\tNinja",
        "TOOLTIP_SURA\tSura",
        "FOR_FEMALE\tkadın için",
        "CHANGE_LOOK_TITLE\tYansıtma",
        "TOOLTIP_SOCKET_EMPTY\tBoş",
        "TOOLTIP_APPLY_NOAFFECT\tEfekt yok.",
        "LEFT_TIME\tKalan Süre",
        "DAY\tg",
        "HOUR\tsa.",
        "MINUTE\tdk.",
        "CANNOT_USE\tOnu kullanamazsın.",
        "TOOLTIP_POTION_PLUS_HP_POINT\tHP: +%d",
        "TOOLTIP_POTION_PLUS_SP_PERCENT\tSP: +%%%d",
        "TOOLTIP_POTION_CURE\tOlumsuz sonuçları geri al.",
        "TOOLTIP_POTION_PLUS_ATTACK_SPEED\tSaldırı Hızı: +%d",
        "TOOLTIP_POTION_TIME\tSüre:",
        "TOOLTIP_POTION_MIN\tMin.",
        "TOOLTIP_POTION_SEC\tSn.",
        "TOOLTIP_SOCKET_REFINABLE_ITEM\t[Slotlu Nesne]",
        "TOOLTIP_ARMOR\tZırh",
        "TOOLTIP_WEAPON\tSilah",
        "TOOLTIP_FISHINGROD_LEVEL\tSeviye: %d",
        "TOOLTIP_FISHINGROD_EXP\tPuanlar %d / %d",
        "TOOLTIP_FISHINGROD_UPGRADE1\tOnu balıkçıya ver;",
        "TOOLTIP_FISHINGROD_UPGRADE2\tdaha iyi",
        "TOOLTIP_FISHINGROD_UPGRADE3\tbir olta almak için.",
        "TOOLTIP_FISH_LEN\tUzunluk: %.2fcm",
        "TOOLTIP_REST_USABLE_COUNT\tKalan: %d",
        "TOOLTIP_AUTO_POTION_USING\tEtkin",
        "TOOLTIP_AUTO_POTION_REST\tKalan miktar: %.2f%%",
        "DRAGON_SOUL_STEP_LEVEL2\tSaflık: berrak,",
        "DRAGON_SOUL_STRENGTH\tSeviye +%d\tSA",
        "TOOLTIP_ATTBONUS_STONE\t+%%%d Metin taşı karşısında güçlü\tSA",
        "TOOLTIP_SUNGMA_STR\t%d SungMa iradesi (STR)\tSA",
    ];
    texts.add_file(lines.join("\n").as_bytes(), hyunasf_assets::formats::code_page::CodePage::for_language_code("tr"));
    texts
}

/// The other items and the monsters a test's tooltip can name.
#[derive(Default)]
struct Tables {
    items: HashMap<u32, ItemEntry>,
    monster_names: HashMap<u32, &'static str>,
}

impl Tables {
    fn with_item(mut self, entry: ItemEntry) -> Self {
        self.items.insert(entry.vnum, entry);
        self
    }
}

impl TooltipCatalog for Tables {
    fn item(&self, vnum: u32) -> Option<&ItemEntry> {
        self.items.get(&vnum)
    }

    fn monster_name(&self, vnum: u32) -> Option<&str> {
        self.monster_names.get(&vnum).copied()
    }
}

fn typed(kind: u32, value: i32) -> ItemTypedValue {
    ItemTypedValue { kind: kind as u8, value }
}

fn applies(first: (u32, i32)) -> [ItemTypedValue; 3] {
    [typed(first.0, first.1), ItemTypedValue::default(), ItemTypedValue::default()]
}

fn limit(kind: u32, value: i32) -> [ItemTypedValue; 2] {
    [typed(kind, value), ItemTypedValue::default()]
}

fn item(vnum: u32, name: &str, details: ClientItemDetails) -> ItemEntry {
    ItemEntry { vnum, name: name.to_owned(), details, ..ItemEntry::default() }
}

fn warrior(level: i64) -> TooltipViewer {
    TooltipViewer { level, race: Some(PlayerRace::WarriorFemale), now_seconds: NOW_SECONDS, game_master: false }
}

type Written = Vec<(String, &'static str)>;

fn flattened(lines: Vec<TooltipLine>) -> Written {
    lines.into_iter().map(|line| (line.text, line.class.unwrap_or("-"))).collect()
}

fn written_with(entry: &ItemEntry, properties: &ItemProperties, viewer: TooltipViewer, tables: &Tables) -> Written {
    flattened(item_tooltip_lines(entry, properties, viewer, tables, &texts()))
}

fn written(entry: &ItemEntry, properties: &ItemProperties, character_level: i64) -> Written {
    written_with(entry, properties, warrior(character_level), &Tables::default())
}

fn expected(lines: &[(&str, &'static str)]) -> Written {
    lines.iter().map(|(text, class)| ((*text).to_owned(), *class)).collect()
}

fn sword() -> ItemEntry {
    let details = ClientItemDetails { item_type: ITEM_WEAPON as u8, anti_flags: ITEM_ANTIFLAG_SHAMAN | ITEM_ANTIFLAG_WOLFMAN | ITEM_ANTIFLAG_MALE, limits: limit(LIMIT_LEVEL, 30), applies: applies((APPLY_ATT_SPEED, 22)), values: [0, 0, 0, 40, 60, 25], ..ClientItemDetails::default() };
    item(19, "Kılıç+9", details)
}

#[test]
fn a_weapon_tells_its_level_power_bonuses_and_wearers() {
    let mut properties = ItemProperties { count: 1, ..ItemProperties::default() };
    assert_eq!(
        written(&sword(), &properties, 30),
        expected(&[("Kılıç+9", "title"), ("", "-"), ("Seviye: 30", "normal"), ("", "-"), ("Saldırı 65 - 85", "positive"), ("Saldırı hızı +22%", "positive"), ("", "-"), ("[ Giyilebilir ]", "normal"), ("Savaşçı Ninja Sura", "normal"), ("kadın için", "normal")])
    );
    // With added bonuses the title changes; the sixth bonus is a rare one, an unknown one says so.
    properties.attributes[0] = ItemAttribute { kind: APPLY_MAX_HP as u8, value: 500 };
    properties.attributes[1] = ItemAttribute { kind: APPLY_STR as u8, value: -3 };
    properties.attributes[5] = ItemAttribute { kind: APPLY_STR as u8, value: 4 };
    properties.attributes[6] = ItemAttribute { kind: 250, value: 1 };
    let lines = written(&sword(), &properties, 30);
    assert_eq!(lines[0], ("Kılıç+9".to_owned(), "special-title"));
    // A gap sets the added bonuses apart from the ones every item of the kind has (the user's wish, 2026-12-27).
    assert_eq!(lines[5..11], expected(&[("Saldırı hızı +22%", "positive"), ("", "-"), ("Max. HP +500", "bonus"), ("Güç +-3", "negative"), ("Güç +4", "rare-bonus"), ("UNKNOWN_TYPE[250] 1", "rare-bonus")]));
}

#[test]
fn the_seal_of_a_pet_tells_its_bonuses() {
    let seal = item(607_712, "Samuray Ruhu Peti", ClientItemDetails { item_type: item_type::PET, applies: applies((APPLY_STR, 5)), ..ClientItemDetails::default() });
    let lines = written(&seal, &ItemProperties { count: 1, ..ItemProperties::default() }, 30);
    assert!(lines.contains(&("Güç +5".to_owned(), "positive")), "{lines:?}");
}

/// A serpent sword: its three table bonuses are random ones (`APPLY_RANDOM` with the numbers of their groups).
fn serpent_sword() -> ItemEntry {
    let applies = [typed(APPLY_RANDOM, 18), typed(APPLY_RANDOM, 19), typed(APPLY_RANDOM, 20)];
    let details = ClientItemDetails { item_type: ITEM_WEAPON as u8, limits: limit(LIMIT_LEVEL, 30), applies, values: [0, 0, 0, 40, 60, 0], ..ClientItemDetails::default() };
    item(360, "Yılan Kılıcı+0", details)
}

#[test]
fn the_rolled_random_bonuses_stand_in_for_the_random_rows_right_before_the_added_bonuses() {
    let mut properties = ItemProperties { count: 1, ..ItemProperties::default() };
    // Not rolled (an item from before the system): the random rows say nothing, not "UNKNOWN_TYPE[244]".
    let unrolled = written(&serpent_sword(), &properties, 30);
    assert!(unrolled.iter().all(|(text, _)| !text.contains("UNKNOWN") && !text.contains("18")), "{unrolled:?}");
    properties.random_bonuses = [
        ItemAttribute { kind: APPLY_STR as u8, value: -2 },
        ItemAttribute { kind: APPLY_SUNGMA_STR as u8, value: 21 },
        ItemAttribute { kind: APPLY_ATTBONUS_STONE as u8, value: 7 },
    ];
    properties.attributes[0] = ItemAttribute { kind: APPLY_MAX_HP as u8, value: 500 };
    let lines = written(&serpent_sword(), &properties, 30);
    let power = lines.iter().position(|(text, _)| text == "Saldırı 40 - 60").expect("the attack power line");
    // Every rolled bonus keeps the random class whatever its sign, in the rows' order, and the added bonus follows after a gap.
    assert_eq!(
        lines[power + 1..power + 6],
        expected(&[("Güç +-2", "random-bonus"), ("21 SungMa iradesi (STR)", "random-bonus"), ("+%7 Metin taşı karşısında güçlü", "random-bonus"), ("", "-"), ("Max. HP +500", "bonus")])
    );
}

#[test]
fn the_added_bonuses_of_this_project_have_their_official_texts() {
    assert_eq!(bonus_text_key(APPLY_ATTBONUS_STONE), Some("TOOLTIP_ATTBONUS_STONE"));
    assert_eq!(bonus_text_key(APPLY_HIT_PCT), Some("TOOLTIP_HIT_PCT"));
    assert_eq!(bonus_text_key(APPLY_SUNGMA_STR), Some("TOOLTIP_SUNGMA_STR"));
    assert_eq!(bonus_text_key(APPLY_RANDOM), None, "a random row is no bonus");
}

#[test]
fn every_line_of_an_item_the_character_cannot_wear_is_disabled() {
    let properties = ItemProperties::default();
    let all_disabled = |viewer: TooltipViewer| written_with(&sword(), &properties, viewer, &Tables::default()).iter().all(|(text, class)| text.is_empty() || *class == "disabled");
    assert!(all_disabled(warrior(29)), "the level is too low");
    assert!(all_disabled(TooltipViewer { race: Some(PlayerRace::WarriorMale), ..warrior(99) }), "the sword is for women");
    assert!(all_disabled(TooltipViewer { race: Some(PlayerRace::ShamanFemale), ..warrior(99) }), "shamans cannot wear it");
    assert!(all_disabled(TooltipViewer { race: None, ..warrior(99) }), "nobody is played yet");
    assert!(!all_disabled(warrior(30)));
    // What is not equipment is never disabled as a whole, whoever looks at it.
    let potion = item(27001, "Kırmızı İksir", ClientItemDetails { item_type: ITEM_USE as u8, sub_type: 99, anti_flags: ITEM_ANTIFLAG_WARRIOR, ..ClientItemDetails::default() });
    assert_eq!(written(&potion, &properties, 1), expected(&[("Kırmızı İksir", "title")]));
}

#[test]
fn a_game_master_sees_the_vnum_kind_and_sockets_under_the_tooltip() {
    let mut properties = ItemProperties { count: 1, ..ItemProperties::default() };
    properties.sockets = [28030, 0, -1, 0, 7, 0];
    let game_master = TooltipViewer { game_master: true, ..warrior(30) };
    let player_lines = written(&sword(), &properties, 30);
    let game_master_lines = written_with(&sword(), &properties, game_master, &Tables::default());
    // The lines come after everything else the item says, each after a gap.
    assert_eq!(game_master_lines[..player_lines.len()], player_lines[..]);
    assert_eq!(
        game_master_lines[player_lines.len()..],
        expected(&[("", "-"), ("VNUM: 19", "game-master-vnum"), ("", "-"), ("TYPE: 1 SUBTYPE 0", "game-master-kind"), ("", "-"), ("SOCKET: 28030,0,-1,0,7,0", "game-master-sockets")])
    );
    // Like the old client, an item with nothing in its sockets still shows them, and an item the game master
    // cannot wear has these lines disabled too.
    let potion = item(27001, "Kırmızı İksir", ClientItemDetails { item_type: ITEM_USE as u8, sub_type: 99, ..ClientItemDetails::default() });
    let potion_lines = written_with(&potion, &ItemProperties::default(), game_master, &Tables::default());
    assert_eq!(potion_lines.last(), Some(&("SOCKET: 0,0,0,0,0,0".to_owned(), "game-master-sockets")));
    let too_low = written_with(&sword(), &properties, TooltipViewer { game_master: true, ..warrior(29) }, &Tables::default());
    assert_eq!(too_low.last(), Some(&("SOCKET: 28030,0,-1,0,7,0".to_owned(), "disabled")));
}

#[test]
fn a_player_who_is_not_a_game_master_sees_none_of_the_game_master_lines() {
    let lines = written(&sword(), &ItemProperties::default(), 30);
    assert!(lines.iter().all(|(text, _)| !text.starts_with("VNUM") && !text.starts_with("TYPE") && !text.starts_with("SOCKET")), "{lines:?}");
}

#[test]
fn an_armor_tells_its_defence_and_other_items_only_what_they_have() {
    let details = ClientItemDetails { item_type: ITEM_ARMOR as u8, anti_flags: ITEM_ANTIFLAG_ASSASSIN | ITEM_ANTIFLAG_SURA | ITEM_ANTIFLAG_SHAMAN | ITEM_ANTIFLAG_WOLFMAN, values: [8, 50, 0, 0, 0, 10], ..ClientItemDetails::default() };
    let armor = item(11209, "Zırh", details);
    let properties = ItemProperties::default();
    assert_eq!(written(&armor, &properties, 1), expected(&[("Zırh", "title"), ("", "-"), ("Defans 70", "positive"), ("Büyü savunması 8", "positive"), ("", "-"), ("[ Giyilebilir ]", "normal"), ("Savaşçı", "normal")]));
    let material = ItemEntry { vnum: 27987, name: "İstiridye".to_owned(), description: "Biraz can verir.|İçilir.".to_owned(), summary: "İksir".to_owned(), ..ItemEntry::default() };
    assert_eq!(written(&material, &properties, 1), expected(&[("İstiridye", "title"), ("", "-"), ("Biraz can verir.", "description"), ("İçilir.", "description"), ("", "-"), ("İksir", "condition")]));
    assert_eq!(written(&ItemEntry { vnum: 5, ..ItemEntry::default() }, &properties, 1), expected(&[("eşya 5", "title")]));
}

#[test]
fn descriptions_break_at_the_line_length_and_at_the_break_mark() {
    assert_eq!(split_description("aaa bbb ccc ddd", 7), ["aaa bbb", "ccc ddd"]);
    assert_eq!(split_description("one|two three", 35), ["one", "two three"]);
    assert!(split_description("  ", 35).is_empty());
}

#[test]
fn the_stones_in_the_sockets_are_entries_with_their_pictures_and_bonuses() {
    let stone = ItemEntry { icon_path: Some("icon/item/28030.tga".to_owned()), ..item(28030, "Güç Taşı+0", ClientItemDetails { item_type: ITEM_METIN as u8, applies: [typed(APPLY_STR, 2), typed(APPLY_MAX_HP, 100), ItemTypedValue::default()], ..ClientItemDetails::default() }) };
    let gold_stone = item(28960, "Kırık Taş", ClientItemDetails { item_type: ITEM_METIN as u8, sub_type: METIN_GOLD as u8, applies: applies((APPLY_STR, 9)), ..ClientItemDetails::default() });
    let tables = Tables::default().with_item(stone).with_item(gold_stone);
    let sockets_of = |sockets: [i32; 6]| {
        let lines = item_tooltip_lines(&sword(), &ItemProperties { sockets, ..ItemProperties::default() }, warrior(30), &tables, &texts());
        lines.into_iter().filter_map(|line| line.entry.map(|entry| (line.text, line.class.unwrap_or("-"), entry.icon, flattened(entry.details)))).collect::<Vec<_>>()
    };
    // Empty sockets alone are not worth a word; an unknown stone and a socket that is none are left out.
    assert!(sockets_of([1, 1, 2, 0, 0, 0]).is_empty());
    assert_eq!(
        sockets_of([28030, 1, 28960, 0, 0, 0]),
        [
            ("Güç Taşı+0".to_owned(), "socket", Some("icon/item/28030.tga".to_owned()), expected(&[("Güç +2", "positive"), ("Max. HP +100", "positive")])),
            ("Boş".to_owned(), "socket", None, Vec::new()),
            // The broken stone gives nothing, whatever its table row says.
            ("Kırık Taş".to_owned(), "gold-socket", None, expected(&[("Efekt yok.", "positive")])),
        ]
    );
    assert_eq!(sockets_of([28030, 77777, 0, 0, 0, 0]).len(), 1);
    // The sockets come last, each after a gap.
    let lines = written_with(&sword(), &ItemProperties { sockets: [28030, 0, 0, 0, 0, 0], ..ItemProperties::default() }, warrior(30), &tables);
    assert_eq!(lines[lines.len() - 2..], expected(&[("", "-"), ("Güç Taşı+0", "socket")]));
}

#[test]
fn an_accessory_tells_what_each_of_its_jewels_adds() {
    let jewel = item(50623, "Elmas", ClientItemDetails { item_type: ITEM_USE as u8, sub_type: USE_PUT_INTO_ACCESSORY_SOCKET_FOR_TEST, ..ClientItemDetails::default() });
    let tables = Tables::default().with_item(jewel);
    let bracelet = item(14009, "Bilezik+9", ClientItemDetails { item_type: ITEM_ARMOR as u8, sub_type: ARMOR_WRIST as u8, applies: applies((APPLY_MAX_HP, 1000)), ..ClientItemDetails::default() });
    // Two of three places are filled; the second jewel lasts another 3 hours and 5 minutes.
    let properties = ItemProperties { sockets: [2, 3, 3 * 3600 + 5 * 60, 0, 0, 0], ..ItemProperties::default() };
    let entries: Vec<(String, Written)> = item_tooltip_lines(&bracelet, &properties, warrior(1), &tables, &texts()).into_iter().filter_map(|line| line.entry.map(|entry| (line.text, flattened(entry.details)))).collect();
    assert_eq!(
        entries,
        [
            ("Elmas".to_owned(), expected(&[("Max. HP +100", "positive")])),
            ("Elmas".to_owned(), expected(&[("Max. HP +100", "positive"), ("Kalan Süre : 3sa. 5dk.", "positive")])),
            ("Boş".to_owned(), Vec::new()),
        ]
    );
    assert_eq!((sockets::accessory_material_vnum(14009, ARMOR_WRIST), sockets::accessory_material_vnum(16215, ARMOR_NECK), sockets::accessory_material_vnum(17543, ARMOR_EAR)), (50623, 50625, 50637));
    assert_eq!((sockets::accessory_material_vnum(16047, ARMOR_NECK), sockets::accessory_material_vnum(14400, ARMOR_WRIST), sockets::accessory_material_vnum(90, ARMOR_WRIST)), (50625, 50634, 0));
}

/// `USE_PUT_INTO_ACCESSORY_SOCKET`, as a sub type byte.
const USE_PUT_INTO_ACCESSORY_SOCKET_FOR_TEST: u8 = hyunasf_protocol::generated::constants::USE_PUT_INTO_ACCESSORY_SOCKET as u8;

#[test]
fn an_item_that_looks_like_another_names_it() {
    let tables = Tables::default().with_item(item(299, "Ejderha Kılıcı", ClientItemDetails { anti_flags: ITEM_ANTIFLAG_MALE, ..ClientItemDetails::default() }));
    let lines = written_with(&sword(), &ItemProperties { look: 299, ..ItemProperties::default() }, warrior(30), &tables);
    assert_eq!(lines[6..10], expected(&[("", "-"), ("[ Yansıtma ]", "look-title"), ("Ejderha Kılıcı (kadın için)", "look-name"), ("", "-")]));
    assert!(!written_with(&sword(), &ItemProperties { look: 5, ..ItemProperties::default() }, warrior(30), &tables).iter().any(|(_, class)| *class == "look-title"), "an unknown look says nothing");
}

#[test]
fn a_sash_gives_a_share_of_what_it_absorbed() {
    assert_eq!((values::absorbed_share(100, 25), values::absorbed_share(1, 10), values::absorbed_share(-10, 25), values::absorbed_share(7, 0), values::absorbed_share(0, 25)), (25, 1, -3, 7, 0));
    assert_eq!((values::absorbed_share(10, 25), values::absorbed_share(22, 20)), (3, 4), "2.5 becomes 3, 4.4 becomes 4");
    let tables = Tables::default().with_item(sword());
    let sash = item(85001, "Kuşak", ClientItemDetails { item_type: ITEM_COSTUME as u8, sub_type: COSTUME_ACCE as u8, ..ClientItemDetails::default() });
    let mut properties = ItemProperties { sockets: [20, 19, 0, 0, 0, 0], ..ItemProperties::default() };
    properties.attributes[0] = ItemAttribute { kind: APPLY_MAX_HP as u8, value: 500 };
    let lines = written_with(&sash, &properties, warrior(1), &tables);
    // 20% of the sword's 40 - 60 (+25), of its attack speed 22 and of the added 500 HP.
    assert_eq!(lines[..5], expected(&[("Kuşak", "special-title"), ("Saldırı 13 - 17", "positive"), ("Saldırı hızı +4%", "positive"), ("", "-"), ("Max. HP +100", "bonus")]));
    properties.sockets = [20, 0, 0, 0, 0, 0];
    assert_eq!(written_with(&sash, &properties, warrior(1), &tables)[2], ("Max. HP +500".to_owned(), "bonus"));
}

#[test]
fn potions_tell_what_they_give_and_for_how_long() {
    let properties = ItemProperties::default();
    let potion = item(27001, "İksir", ClientItemDetails { item_type: ITEM_USE as u8, sub_type: USE_POTION as u8, values: [300, 0, 1, 0, 15, 0], ..ClientItemDetails::default() });
    assert_eq!(written(&potion, &properties, 1), expected(&[("İksir", "title"), ("", "-"), ("HP: +300", "positive"), ("Olumsuz sonuçları geri al.", "normal"), ("SP: +%15", "positive")]));
    let speed_potion = item(27100, "Yeşil İksir", ClientItemDetails { item_type: ITEM_USE as u8, sub_type: USE_ABILITY_UP as u8, values: [APPLY_ATT_SPEED as i32, 330, 10, 0, 0, 0], ..ClientItemDetails::default() });
    assert_eq!(written(&speed_potion, &properties, 1), expected(&[("Yeşil İksir", "title"), ("", "-"), ("Saldırı Hızı: +10", "positive"), ("Süre:5Min. 30Sn.", "normal")]));
    let blend = item(50821, "Şebnem", ClientItemDetails { item_type: ITEM_BLEND as u8, ..ClientItemDetails::default() });
    let blended = ItemProperties { sockets: [APPLY_STR as i32, 8, 60, 0, 0, 0], ..ItemProperties::default() };
    assert_eq!(written(&blend, &blended, 1), expected(&[("Şebnem", "title"), ("", "-"), ("Güç +8", "normal"), ("Süre:1Min.", "normal")]));
    assert_eq!(written(&blend, &properties, 1)[2], ("BLEND_POTION_NO_TIME".to_owned(), "normal"), "a text the table lacks shows its key");
    let counted = ItemProperties { sockets: [4, 0, 0, 0, 0, 0], ..ItemProperties::default() };
    assert_eq!(written(&item(27989, "Pusula", ClientItemDetails { item_type: ITEM_USE as u8, sub_type: 99, ..ClientItemDetails::default() }), &counted, 1)[2], ("Kalan: 2".to_owned(), "normal"));
    let auto_potion = ItemProperties { sockets: [1, 250, 1000, 0, 0, 0], ..ItemProperties::default() };
    assert_eq!(
        written(&item(72723, "Güneş Özütü", ClientItemDetails { item_type: ITEM_USE as u8, sub_type: 99, ..ClientItemDetails::default() }), &auto_potion, 1)[1..],
        expected(&[("", "-"), ("(Etkin)", "bonus"), ("", "-"), ("Kalan miktar: 75.00%", "positive")])
    );
}

#[test]
fn tools_stones_fish_and_dragon_souls_tell_their_own_things() {
    let rod = item(27400, "Olta", ClientItemDetails { item_type: ITEM_ROD as u8, values: [25, 0, 40, 0, 0, 0], ..ClientItemDetails::default() });
    let full = ItemProperties { sockets: [40, 0, 0, 0, 0, 0], ..ItemProperties::default() };
    assert_eq!(written(&rod, &full, 1)[1..], expected(&[("", "-"), ("Seviye: 2", "normal"), ("Puanlar 40 / 40", "normal"), ("", "-"), ("Onu balıkçıya ver;", "normal"), ("daha iyi", "normal"), ("bir olta almak için.", "normal")]));
    assert_eq!(written(&rod, &ItemProperties::default(), 1).len(), 4);
    let stone = item(28030, "Güç Taşı", ClientItemDetails { item_type: ITEM_METIN as u8, wear_flags: WEARABLE_WEAPON | WEARABLE_BODY, applies: applies((APPLY_STR, 2)), ..ClientItemDetails::default() });
    assert_eq!(written(&stone, &ItemProperties::default(), 1)[1..], expected(&[("", "-"), ("Güç +2", "positive"), ("", "-"), ("[Slotlu Nesne]", "normal"), ("Zırh  Silah", "normal")]));
    let fish = item(27803, "Sazan", ClientItemDetails { item_type: ITEM_FISH as u8, ..ClientItemDetails::default() });
    assert_eq!(written(&fish, &ItemProperties { sockets: [1234, 0, 0, 0, 0, 0], ..ItemProperties::default() }, 1)[2], ("Uzunluk: 12.34cm".to_owned(), "normal"));
    let dragon_soul = item(110_130, "Ejderha Elması", ClientItemDetails { item_type: ITEM_DS as u8, ..ClientItemDetails::default() });
    assert_eq!(written(&dragon_soul, &ItemProperties::default(), 1)[1], ("Saflık: berrak, Seviye +3".to_owned(), "normal"));
    let marble = item(70104, "Dönüşüm Küresi", ClientItemDetails::default());
    let tables = Tables { monster_names: HashMap::from([(101, "Yabani Köpek")]), ..Tables::default() };
    assert_eq!(written_with(&marble, &ItemProperties { sockets: [101, 0, 0, 0, 0, 0], ..ItemProperties::default() }, warrior(1), &tables)[0], ("Yabani Köpek Dönüşüm Küresi".to_owned(), "title"));
}

#[test]
fn timed_items_tell_how_long_they_last() {
    let last_lines = |entry: &ItemEntry, sockets: [i32; 6]| {
        let lines = written(entry, &ItemProperties { sockets, ..ItemProperties::default() }, 1);
        lines[lines.len().saturating_sub(2)..].to_vec()
    };
    let rest = |text: &'static str| expected(&[("", "-"), (text, "normal")]);
    // Until a moment in real time, kept in the first socket: 1 day, 2 hours and 3 minutes from now.
    let costume = item(41001, "Kostüm", ClientItemDetails { item_type: ITEM_COSTUME as u8, limits: limit(LIMIT_REAL_TIME, 0), ..ClientItemDetails::default() });
    assert_eq!(last_lines(&costume, [(NOW_SECONDS + 86_400 + 2 * 3600 + 3 * 60 + 59) as i32, 0, 0, 0, 0, 0]), rest("Kalan Süre : 1g 2sa. 3dk."));
    assert_eq!(last_lines(&costume, [(NOW_SECONDS + 30) as i32, 0, 0, 0, 0, 0]), rest("Kalan Süre : 0dk."));
    // A unique item counts minutes in its last socket, or real time when its value says so.
    let mut sockets = [0; 6];
    sockets[ITEM_SOCKET_UNIQUE_REMAIN_TIME as usize] = 90;
    let ring = item(71001, "Yüzük", ClientItemDetails { item_type: ITEM_UNIQUE as u8, ..ClientItemDetails::default() });
    assert_eq!(last_lines(&ring, sockets), rest("Kalan Süre : 1sa. 30dk."));
    sockets[ITEM_SOCKET_UNIQUE_REMAIN_TIME as usize] = (NOW_SECONDS + 120) as i32;
    let real_time_ring = item(71002, "Yüzük", ClientItemDetails { item_type: ITEM_UNIQUE as u8, values: [0, 0, 1, 0, 0, 0], ..ClientItemDetails::default() });
    assert_eq!(last_lines(&real_time_ring, sockets), rest("Kalan Süre : 2dk."));
    // Time that starts with the first use: the whole limit before it, the kept end after it.
    let mount = item(71114, "Binek", ClientItemDetails { limits: limit(LIMIT_REAL_TIME_START_FIRST_USE, 7200), ..ClientItemDetails::default() });
    assert_eq!(last_lines(&mount, [0; 6]), rest("Kalan Süre : 2sa. "));
    assert_eq!(last_lines(&mount, [(NOW_SECONDS + 600) as i32, 1, 0, 0, 0, 0]), rest("Kalan Süre : 10dk."));
    // Time that runs while the item is worn.
    let worn = item(71200, "Rozet", ClientItemDetails { limits: limit(LIMIT_TIMER_BASED_ON_WEAR, 0), ..ClientItemDetails::default() });
    assert_eq!(last_lines(&worn, [300, 0, 0, 0, 0, 0]), rest("Kalan Süre : 5dk."));
    assert_eq!(last_lines(&worn, [0; 6]), expected(&[("", "-"), ("Onu kullanamazsın.", "disabled")]));
}
