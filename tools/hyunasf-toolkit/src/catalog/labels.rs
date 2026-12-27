//! Readable Turkish labels for the identifiers of the proto files (`ITEM_WEAPON`, `APPLY_ATT_SPEED`, `S_KNIGHT`, ...).
//! The identifiers themselves come from the server's proto tables (`common/item_length.h`, `common/length.h`); a name
//! without an entry here is shown in a tidied form of the identifier, so new values never disappear.

/// `ITEM_TREASURE_BOX` -> `Treasure box` (prefix removed, underscores to spaces, sentence case).
pub fn tidy_identifier(identifier: &str, prefixes: &[&str]) -> String {
    let stripped = prefixes.iter().find_map(|prefix| identifier.strip_prefix(prefix)).unwrap_or(identifier);
    let lowered = stripped.replace('_', " ").to_lowercase();
    let mut characters = lowered.chars();
    match characters.next() {
        Some(first) => first.to_uppercase().chain(characters).collect(),
        None => String::new(),
    }
}

fn lookup(table: &[(&str, &'static str)], identifier: &str) -> Option<&'static str> {
    table.iter().find(|(name, _)| *name == identifier).map(|(_, label)| *label)
}

const ITEM_TYPES: &[(&str, &str)] = &[
    ("ITEM_NONE", "Diğer"),
    ("ITEM_WEAPON", "Silah"),
    ("ITEM_ARMOR", "Zırh ve takı"),
    ("ITEM_USE", "Kullanılabilir"),
    ("ITEM_MATERIAL", "Malzeme"),
    ("ITEM_METIN", "Ruh taşı"),
    ("ITEM_SPECIAL", "Özel"),
    ("ITEM_FISH", "Balık"),
    ("ITEM_ROD", "Olta"),
    ("ITEM_RESOURCE", "Kaynak"),
    ("ITEM_CAMPFIRE", "Kamp ateşi"),
    ("ITEM_UNIQUE", "Eşsiz"),
    ("ITEM_SKILLBOOK", "Beceri kitabı"),
    ("ITEM_QUEST", "Görev eşyası"),
    ("ITEM_POLYMORPH", "Dönüşüm"),
    ("ITEM_TREASURE_BOX", "Hazine sandığı"),
    ("ITEM_TREASURE_KEY", "Hazine anahtarı"),
    ("ITEM_SKILLFORGET", "Beceri unutma"),
    ("ITEM_GIFTBOX", "Sandık"),
    ("ITEM_PICK", "Kazma"),
    ("ITEM_BLEND", "Karışım"),
    ("ITEM_COSTUME", "Kostüm"),
    ("ITEM_DS", "Simya taşı"),
    ("ITEM_EXTRACT", "Çıkarma aracı"),
    ("ITEM_BELT", "Kemer"),
    ("ITEM_PET", "Evcil hayvan"),
    ("ITEM_GROWTHPET", "Gelişen evcil hayvan"),
    ("ITEM_SHINING", "Parıltı"),
    ("ITEM_GACHA", "Şans kutusu"),
    ("ITEM_BUFFI", "Destekçi"),
    ("ITEM_MEDIUM", "Aktarım"),
    ("ITEM_LOTTERY", "Piyango"),
    ("ITEM_ELK", "Yang"),
    ("ITEM_CONTAINER", "Kap"),
];

const ITEM_SUB_TYPES: &[(&str, &str)] = &[
    ("WEAPON_SWORD", "Kılıç"),
    ("WEAPON_DAGGER", "Hançer"),
    ("WEAPON_BOW", "Yay"),
    ("WEAPON_TWO_HANDED", "Çift el"),
    ("WEAPON_BELL", "Çan"),
    ("WEAPON_FAN", "Yelpaze"),
    ("WEAPON_ARROW", "Ok"),
    ("WEAPON_MOUNT_SPEAR", "Binek mızrağı"),
    ("WEAPON_CLAW", "Pençe"),
    ("WEAPON_QUIVER", "Sadak"),
    ("WEAPON_BOUQUET", "Buket"),
    ("ARMOR_BODY", "Zırh"),
    ("ARMOR_HEAD", "Kask"),
    ("ARMOR_SHIELD", "Kalkan"),
    ("ARMOR_WRIST", "Bilezik"),
    ("ARMOR_FOOTS", "Ayakkabı"),
    ("ARMOR_NECK", "Kolye"),
    ("ARMOR_EAR", "Küpe"),
    ("ARMOR_PENDANT", "Tılsım"),
    ("ARMOR_GLOVE", "Eldiven"),
    ("COSTUME_BODY", "Kostüm"),
    ("COSTUME_HAIR", "Saç"),
    ("COSTUME_MOUNT", "Binek"),
    ("COSTUME_WEAPON", "Silah kostümü"),
    ("COSTUME_ACCE", "Kuşak"),
    ("MATERIAL_LEATHER", "Deri"),
    ("METIN_NORMAL", "Ruh taşı"),
    ("USE_POTION", "İksir"),
    ("USE_POTION_NODELAY", "Anında iksir"),
    ("USE_AFFECT", "Etki"),
    ("USE_ABILITY_UP", "Güçlendirme"),
    ("USE_SPECIAL", "Özel kullanım"),
    ("USE_TUNING", "Yükseltme malzemesi"),
    ("USE_TALISMAN", "Tılsım"),
    ("USE_BAIT", "Yem"),
    ("USE_RECIPE", "Tarif"),
    ("USE_CHANGE_ATTRIBUTE", "Bonus değiştirme"),
    ("USE_ADD_ATTRIBUTE", "Bonus ekleme"),
    ("USE_CLEAN_SOCKET", "Yuva temizleme"),
    ("USE_PUT_INTO_ACCESSORY_SOCKET", "Takı cevheri"),
    ("USE_INVISIBILITY", "Görünmezlik"),
    ("FISH_ALIVE", "Canlı balık"),
    ("FISH_DEAD", "Ölü balık"),
    ("PET_PAY", "Evcil hayvan"),
    ("PET_SKILL", "Evcil hayvan becerisi"),
    ("UNIQUE_NONE", "Eşsiz"),
    ("SPECIAL_MAP", "Harita"),
    ("SHINING_WEAPON", "Silah parıltısı"),
    ("SHINING_ARMOR", "Zırh parıltısı"),
];

const APPLIES: &[(&str, &str)] = &[
    ("APPLY_MAX_HP", "Maks. HP"),
    ("APPLY_MAX_SP", "Maks. SP"),
    ("APPLY_CON", "Canlılık"),
    ("APPLY_INT", "Zeka"),
    ("APPLY_STR", "Güç"),
    ("APPLY_DEX", "Çeviklik"),
    ("APPLY_ATT_SPEED", "Saldırı hızı"),
    ("APPLY_MOV_SPEED", "Hareket hızı"),
    ("APPLY_CAST_SPEED", "Büyü hızı"),
    ("APPLY_HP_REGEN", "HP üretimi"),
    ("APPLY_SP_REGEN", "SP üretimi"),
    ("APPLY_POISON_PCT", "Zehirleme şansı"),
    ("APPLY_STUN_PCT", "Sersemletme şansı"),
    ("APPLY_SLOW_PCT", "Yavaşlatma şansı"),
    ("APPLY_CRITICAL_PCT", "Kritik vuruş şansı"),
    ("APPLY_PENETRATE_PCT", "Delici vuruş şansı"),
    ("APPLY_ATTBONUS_HUMAN", "Yarı insanlara karşı güç"),
    ("APPLY_ATTBONUS_ANIMAL", "Hayvanlara karşı güç"),
    ("APPLY_ATTBONUS_ORC", "Orklara karşı güç"),
    ("APPLY_ATTBONUS_MILGYO", "Mistiklere karşı güç"),
    ("APPLY_ATTBONUS_UNDEAD", "Ölümsüzlere karşı güç"),
    ("APPLY_ATTBONUS_DEVIL", "Şeytanlara karşı güç"),
    ("APPLY_ATTBONUS_MONSTER", "Canavarlara karşı güç"),
    ("APPLY_ATTBONUS_WARRIOR", "Savaşçılara karşı güç"),
    ("APPLY_ATTBONUS_ASSASSIN", "Ninjalara karşı güç"),
    ("APPLY_ATTBONUS_SURA", "Suralara karşı güç"),
    ("APPLY_ATTBONUS_SHAMAN", "Şamanlara karşı güç"),
    ("APPLY_ATTBONUS_WOLFMAN", "Lycanlara karşı güç"),
    ("APPLY_STEAL_HP", "HP emme"),
    ("APPLY_STEAL_SP", "SP emme"),
    ("APPLY_MANA_BURN_PCT", "SP yakma şansı"),
    ("APPLY_BLOCK", "Yakın saldırıyı bloklama"),
    ("APPLY_DODGE", "Oklardan kaçınma"),
    ("APPLY_RESIST_SWORD", "Kılıç savunması"),
    ("APPLY_RESIST_TWOHAND", "Çift el savunması"),
    ("APPLY_RESIST_DAGGER", "Hançer savunması"),
    ("APPLY_RESIST_BELL", "Çan savunması"),
    ("APPLY_RESIST_FAN", "Yelpaze savunması"),
    ("APPLY_RESIST_BOW", "Ok savunması"),
    ("APPLY_RESIST_FIRE", "Ateş direnci"),
    ("APPLY_RESIST_ELEC", "Şimşek direnci"),
    ("APPLY_RESIST_MAGIC", "Büyü direnci"),
    ("APPLY_RESIST_WIND", "Rüzgar direnci"),
    ("APPLY_RESIST_ICE", "Buz direnci"),
    ("APPLY_RESIST_EARTH", "Toprak direnci"),
    ("APPLY_RESIST_DARK", "Karanlık direnci"),
    ("APPLY_RESIST_WARRIOR", "Savaşçı saldırılarına direnç"),
    ("APPLY_RESIST_ASSASSIN", "Ninja saldırılarına direnç"),
    ("APPLY_RESIST_SURA", "Sura saldırılarına direnç"),
    ("APPLY_RESIST_SHAMAN", "Şaman saldırılarına direnç"),
    ("APPLY_RESIST_WOLFMAN", "Lycan saldırılarına direnç"),
    ("APPLY_REFLECT_MELEE", "Yakın saldırıyı yansıtma"),
    ("APPLY_POISON_REDUCE", "Zehir direnci"),
    ("APPLY_KILL_SP_RECOVER", "Öldürünce SP kazanma"),
    ("APPLY_KILL_HP_RECOVER", "Öldürünce HP kazanma"),
    ("APPLY_EXP_DOUBLE_BONUS", "Çift tecrübe şansı"),
    ("APPLY_GOLD_DOUBLE_BONUS", "Çift Yang şansı"),
    ("APPLY_ITEM_DROP_BONUS", "Eşya düşürme şansı"),
    ("APPLY_ATT_GRADE_BONUS", "Saldırı değeri"),
    ("APPLY_DEF_GRADE_BONUS", "Savunma değeri"),
    ("APPLY_SKILL_DAMAGE_BONUS", "Beceri hasarı"),
    ("APPLY_NORMAL_HIT_DAMAGE_BONUS", "Ortalama hasar"),
    ("APPLY_SKILL_DEFEND_BONUS", "Beceri hasarına direnç"),
    ("APPLY_NORMAL_HIT_DEFEND_BONUS", "Ortalama hasara direnç"),
    ("APPLY_MALL_EXPBONUS", "Tecrübe bonusu"),
    ("APPLY_MALL_ITEMBONUS", "Eşya düşürme bonusu"),
    ("APPLY_DAMAGE_SP_RECOVER", "Vurunca SP kazanma şansı"),
    ("APPLY_REFLECT_CURSE", "Lanet yansıtma"),
    ("APPLY_POTION_BONUS", "İksir etkisi"),
    ("APPLY_IMMUNE_STUN", "Sersemlemeye bağışıklık"),
    ("APPLY_IMMUNE_SLOW", "Yavaşlamaya bağışıklık"),
    ("APPLY_IMMUNE_FALL", "Yere düşmeye bağışıklık"),
    ("APPLY_BOW_DISTANCE", "Yay menzili"),
    ("APPLY_MAGIC_ATT_GRADE", "Büyülü saldırı değeri"),
    ("APPLY_MAGIC_DEF_GRADE", "Büyü savunması"),
    ("APPLY_MALL_ATTBONUS", "Saldırı değeri (%)"),
    ("APPLY_MALL_GOLDBONUS", "Yang düşürme bonusu"),
    ("APPLY_PC_BANG_EXP_BONUS", "iCafe tecrübe bonusu"),
    ("APPLY_PC_BANG_DROP_BONUS", "iCafe eşya düşürme bonusu"),
    ("APPLY_ENERGY", "Enerji"),
    ("APPLY_COSTUME_ATTR_BONUS", "Kostüm bonusu"),
    ("APPLY_MAGIC_ATTBONUS_PER", "Büyü saldırısı (%)"),
    ("APPLY_ANTI_CRITICAL_PCT", "Kritik vuruş direnci"),
    ("APPLY_ANTI_PENETRATE_PCT", "Delici vuruş direnci"),
    ("APPLY_ATTBONUS_CZ", "Zodyak canavarlarına karşı güç"),
    ("APPLY_ATTBONUS_INSECT", "Böceklere karşı güç"),
    ("APPLY_ATTBONUS_DESERT", "Çöl canavarlarına karşı güç"),
    ("APPLY_ATTBONUS_SWORD", "Kılıç savunmasını delme"),
    ("APPLY_ATTBONUS_TWOHAND", "Çift el savunmasını delme"),
    ("APPLY_ATTBONUS_DAGGER", "Hançer savunmasını delme"),
    ("APPLY_ATTBONUS_BELL", "Çan savunmasını delme"),
    ("APPLY_ATTBONUS_FAN", "Yelpaze savunmasını delme"),
    ("APPLY_ATTBONUS_BOW", "Ok savunmasını delme"),
    ("APPLY_ATTBONUS_CLAW", "Pençe savunmasını delme"),
    ("APPLY_RESIST_HUMAN", "Yarı insanlara karşı direnç"),
    ("APPLY_RESIST_MOUNT_FALL", "Binekten düşme direnci"),
    ("APPLY_BLEEDING_PCT", "Kanatma şansı"),
    ("APPLY_BLEEDING_REDUCE", "Kanama direnci"),
    ("APPLY_RESIST_CLAW", "Pençe savunması"),
    ("APPLY_ATTBONUS_STONE", "Metin taşlarına karşı güç"),
    ("APPLY_SUNGMA_STR", "SungMa iradesi (STR)"),
    ("APPLY_SUNGMA_HP", "SungMa iradesi (VIT)"),
    ("APPLY_SUNGMA_MOVE", "SungMa iradesi (RES)"),
    ("APPLY_SUNGMA_IMMUNE", "SungMa iradesi (INT)"),
    ("APPLY_HIT_PCT", "Tamlık"),
    ("APPLY_MALL_DEFBONUS", "Savunma bonusu"),
    ("APPLY_MAX_HP_PCT", "Maks. HP (%)"),
    ("APPLY_MAX_SP_PCT", "Maks. SP (%)"),
    ("APPLY_MAX_STAMINA", "Maks. dayanıklılık"),
    ("APPLY_ENCHANT_FIRE", "Ateş gücü"),
    ("APPLY_ENCHANT_ICE", "Buz gücü"),
    ("APPLY_ENCHANT_WIND", "Rüzgar gücü"),
    ("APPLY_ENCHANT_ELECT", "Şimşek gücü"),
    ("APPLY_ENCHANT_EARTH", "Toprak gücü"),
    ("APPLY_ENCHANT_DARK", "Karanlık gücü"),
    ("APPLY_MELEE_MAGIC_ATTBONUS_PER", "Saldırı ve büyü gücü (%)"),
    ("APPLY_ACCEDRAIN_RATE", "Kuşak emiş oranı"),
    ("APPLY_RESIST_MAGIC_REDUCTION", "Büyü direncini delme"),
    ("APPLY_MOUNT", "Binek"),
    ("APPLY_SKILL", "Beceri"),
];

const MOB_RANKS: &[(&str, &str)] = &[
    ("PAWN", "Sıradan"),
    ("S_PAWN", "Güçlü"),
    ("KNIGHT", "Seçkin"),
    ("S_KNIGHT", "Üst seçkin"),
    ("BOSS", "Patron"),
    ("KING", "Kral"),
];

const MOB_TYPES: &[(&str, &str)] = &[
    ("MONSTER", "Canavar"),
    ("NPC", "NPC"),
    ("STONE", "Metin taşı"),
    ("WARP", "Geçit"),
    ("DOOR", "Kapı"),
    ("BUILDING", "Yapı"),
    ("GOTO", "Işınlanma noktası"),
    ("PC", "Oyuncu"),
    ("POLYMORPH_PC", "Dönüşmüş oyuncu"),
    ("HORSE", "At"),
];

const BATTLE_TYPES: &[(&str, &str)] = &[
    ("MELEE", "Yakın dövüş"),
    ("RANGE", "Uzak dövüş"),
    ("MAGIC", "Büyü"),
    ("SPECIAL", "Özel"),
    ("POWER", "Güçlü vuruş"),
    ("TANKER", "Dayanıklı"),
];

const MOB_FLAGS: &[(&str, &str)] = &[
    ("AGGR", "Saldırgan"),
    ("NOMOVE", "Yerinden oynamaz"),
    ("COWARD", "Korkak"),
    ("BERSERK", "Öfkelenir"),
    ("STONESKIN", "Taş deri"),
    ("GODSPEED", "Hızlanır"),
    ("DEATHBLOW", "Ölümcül vuruş"),
    ("REVIVE", "Dirilir"),
    ("REFLECT", "Hasar yansıtır"),
    ("ANIMAL", "Hayvan"),
    ("UNDEAD", "Ölümsüz"),
    ("DEVIL", "Şeytan"),
    ("HUMAN", "Yarı insan"),
    ("ORC", "Ork"),
    ("MILGYO", "Mistik"),
    ("INSECT", "Böcek"),
    ("FIRE", "Ateş"),
    ("ICE", "Buz"),
    ("DESERT", "Çöl"),
    ("ATT_ELEC", "Şimşek saldırısı"),
    ("ATT_FIRE", "Ateş saldırısı"),
    ("ATT_ICE", "Buz saldırısı"),
    ("ATT_WIND", "Rüzgar saldırısı"),
    ("ATT_EARTH", "Toprak saldırısı"),
    ("ATT_DARK", "Karanlık saldırısı"),
    ("STUN", "Sersemlemez"),
    ("SLOW", "Yavaşlamaz"),
    ("CURSE", "Lanetlenmez"),
    ("POISON", "Zehirlenmez"),
    ("TERROR", "Korkmaz"),
];

const ITEM_FLAGS: &[(&str, &str)] = &[
    ("ITEM_TUNABLE", "Yükseltilebilir"),
    ("ITEM_STACKABLE", "İstiflenebilir"),
    ("STACKABLE", "İstiflenebilir"),
    ("ITEM_IRREMOVABLE", "Atılamaz"),
    ("CONFIRM_WHEN_USE", "Kullanırken onay ister"),
    ("QUEST_USE", "Görevde kullanılır"),
    ("QUEST_USE_MULTIPLE", "Görevde çoklu kullanılır"),
    ("QUEST_GIVE", "Görevde verilir"),
    ("LOG", "Kayıt tutulur"),
    ("ITEM_SLOW_QUERY", "Gecikmeli kayıt"),
    ("COUNT_PER_1GOLD", "Adet fiyatlı"),
];

/// Character classes an item can be restricted from (`ANTI_*` flags).
const CLASSES: &[(&str, &str)] = &[
    ("ANTI_MUSA", "Savaşçı"),
    ("ANTI_ASSASSIN", "Ninja"),
    ("ANTI_SURA", "Sura"),
    ("ANTI_MUDANG", "Şaman"),
    ("ANTI_WOLFMAN", "Lycan"),
];

const TRADE_RESTRICTIONS: &[(&str, &str)] = &[
    ("ANTI_GET", "Yerden alınamaz"),
    ("ANTI_DROP", "Yere atılamaz"),
    ("ANTI_SELL", "Satılamaz"),
    ("ANTI_GIVE", "Takas edilemez"),
    ("ANTI_PKDROP", "Ölünce düşmez"),
    ("ANTI_STACK", "İstiflenemez"),
    ("ANTI_MYSHOP", "Pazarda satılamaz"),
    ("ANTI_SAFEBOX", "Depoya konamaz"),
    ("ANTI_MALE", "Erkekler kullanamaz"),
    ("ANTI_FEMALE", "Kadınlar kullanamaz"),
    ("ANTI_EMPIRE_A", "Shinsoo kullanamaz"),
    ("ANTI_EMPIRE_B", "Chunjo kullanamaz"),
    ("ANTI_EMPIRE_C", "Jinno kullanamaz"),
];

pub fn item_type_label(identifier: &str) -> String {
    lookup(ITEM_TYPES, identifier).map_or_else(|| tidy_identifier(identifier, &["ITEM_"]), str::to_string)
}

/// Label of an item sub type; numeric or empty sub types have none.
pub fn item_sub_type_label(identifier: &str) -> Option<String> {
    if identifier.is_empty() || identifier.chars().all(|character| character.is_ascii_digit()) {
        return None;
    }
    Some(lookup(ITEM_SUB_TYPES, identifier).map_or_else(
        || tidy_identifier(identifier, &["WEAPON_", "ARMOR_", "COSTUME_", "USE_", "MATERIAL_", "METIN_", "FISH_", "DS_", "PET_", "GROWTHPET_", "UNIQUE_", "SPECIAL_", "SHINING_", "RESOURCE_"]),
        str::to_string,
    ))
}

pub fn apply_label(identifier: &str) -> String {
    lookup(APPLIES, identifier).map_or_else(|| tidy_identifier(identifier, &["APPLY_"]), str::to_string)
}

pub fn mob_rank_label(identifier: &str) -> String {
    lookup(MOB_RANKS, identifier).map_or_else(|| tidy_identifier(identifier, &[]), str::to_string)
}

pub fn mob_type_label(identifier: &str) -> String {
    lookup(MOB_TYPES, identifier).map_or_else(|| tidy_identifier(identifier, &[]), str::to_string)
}

pub fn battle_type_label(identifier: &str) -> String {
    lookup(BATTLE_TYPES, identifier).map_or_else(|| tidy_identifier(identifier, &[]), str::to_string)
}

/// Label of an AI, race or immunity flag of a mob.
pub fn mob_flag_label(identifier: &str) -> String {
    lookup(MOB_FLAGS, identifier).map_or_else(|| tidy_identifier(identifier, &[]), str::to_string)
}

pub fn item_flag_label(identifier: &str) -> String {
    lookup(ITEM_FLAGS, identifier).map_or_else(|| tidy_identifier(identifier, &["ITEM_"]), str::to_string)
}

/// The classes that may use an item with these `ANTI_*` flags, or `None` when every class may.
pub fn usable_classes(anti_flags: &[String]) -> Option<Vec<&'static str>> {
    let usable: Vec<&'static str> = CLASSES.iter().filter(|(flag, _)| !anti_flags.iter().any(|present| present == flag)).map(|(_, label)| *label).collect();
    (usable.len() < CLASSES.len()).then_some(usable)
}

/// The `ANTI_*` flags that are not about classes, as sentences ("Satılamaz").
pub fn trade_restrictions(anti_flags: &[String]) -> Vec<String> {
    anti_flags
        .iter()
        .filter(|flag| !CLASSES.iter().any(|(class_flag, _)| class_flag == flag))
        .map(|flag| lookup(TRADE_RESTRICTIONS, flag).map_or_else(|| tidy_identifier(flag, &["ANTI_"]), str::to_string))
        .collect()
}

/// `1234567` -> `1.234.567` (Turkish digit grouping).
pub fn grouped_number(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut grouped = String::new();
    for (position, digit) in digits.chars().enumerate() {
        if position > 0 && (digits.len() - position).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(digit);
    }
    if value < 0 { format!("-{grouped}") } else { grouped }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_and_unknown_identifiers() {
        assert_eq!(item_type_label("ITEM_WEAPON"), "Silah");
        assert_eq!(item_type_label("ITEM_BRAND_NEW"), "Brand new");
        assert_eq!(item_sub_type_label("WEAPON_SWORD").as_deref(), Some("Kılıç"));
        assert_eq!(item_sub_type_label("DS_SLOT1").as_deref(), Some("Slot1"));
        assert_eq!(item_sub_type_label("0"), None);
        assert_eq!(item_sub_type_label(""), None);
        assert_eq!(apply_label("APPLY_ATT_SPEED"), "Saldırı hızı");
        assert_eq!(apply_label("APPLY_SOMETHING_NEW"), "Something new");
        assert_eq!(mob_rank_label("S_KNIGHT"), "Üst seçkin");
        assert_eq!(mob_flag_label("AGGR"), "Saldırgan");
    }

    #[test]
    fn classes_and_restrictions() {
        let flags = vec!["ANTI_MUDANG".to_string(), "ANTI_WOLFMAN".to_string(), "ANTI_SELL".to_string(), "ANTI_ODD".to_string()];
        assert_eq!(usable_classes(&flags), Some(vec!["Savaşçı", "Ninja", "Sura"]));
        assert_eq!(usable_classes(&[]), None);
        assert_eq!(trade_restrictions(&flags), ["Satılamaz", "Odd"]);
    }

    #[test]
    fn numbers_are_grouped() {
        assert_eq!(grouped_number(0), "0");
        assert_eq!(grouped_number(999), "999");
        assert_eq!(grouped_number(1000), "1.000");
        assert_eq!(grouped_number(-1234567), "-1.234.567");
    }
}
