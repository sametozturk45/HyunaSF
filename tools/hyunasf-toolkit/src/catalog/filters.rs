//! The filter model of the gallery pages: what the filter panel edits (plain, serializable state that is remembered
//! between runs) and the predicates that decide whether a record passes. Pure; the panel in `ui/filter_panel.rs`
//! only draws this state.
//!
//! Facts about relations ("a mob drops it", "it comes out of a chest", "it spawns on this map") come from
//! [`RelationSets`], a few vnum sets built once from `hyunasf_tools::game_data`. While they are not loaded the
//! relation filters let everything pass.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::labels::{item_sub_type_label, mob_flag_label, mob_rank_label, mob_type_label};
use super::records::{ItemRecord, MobRecord};
use super::relations::is_boss_rank;

/// A yes / no property that may also be left open.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriState {
    #[default]
    Any,
    Yes,
    No,
}

impl TriState {
    pub const ALL: [Self; 3] = [Self::Any, Self::Yes, Self::No];

    pub fn label(self) -> &'static str {
        match self {
            Self::Any => "Hepsi",
            Self::Yes => "Evet",
            Self::No => "Hayır",
        }
    }

    pub fn accepts(self, value: bool) -> bool {
        match self {
            Self::Any => true,
            Self::Yes => value,
            Self::No => !value,
        }
    }

    pub fn is_set(self) -> bool {
        self != Self::Any
    }
}

/// An inclusive number range; `None` in a filter means "not restricted".
pub type NumberRange = (i64, i64);

fn in_range(range: Option<NumberRange>, value: i64) -> bool {
    range.is_none_or(|(low, high)| (low..=high).contains(&value))
}

/// The playable classes, with the `ANTI_*` flag that locks an item for them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CharacterClass {
    Warrior,
    Ninja,
    Sura,
    Shaman,
    Lycan,
}

impl CharacterClass {
    pub const ALL: [Self; 5] = [Self::Warrior, Self::Ninja, Self::Sura, Self::Shaman, Self::Lycan];

    pub fn label(self) -> &'static str {
        match self {
            Self::Warrior => "Savaşçı",
            Self::Ninja => "Ninja",
            Self::Sura => "Sura",
            Self::Shaman => "Şaman",
            Self::Lycan => "Lycan",
        }
    }

    fn anti_flag(self) -> &'static str {
        match self {
            Self::Warrior => "ANTI_MUSA",
            Self::Ninja => "ANTI_ASSASSIN",
            Self::Sura => "ANTI_SURA",
            Self::Shaman => "ANTI_MUDANG",
            Self::Lycan => "ANTI_WOLFMAN",
        }
    }

    pub fn can_use(self, item: &ItemRecord) -> bool {
        !item.anti_flags.iter().any(|flag| flag == self.anti_flag())
    }
}

/// What kind of thing an item is, as a player would sort it (derived from type, sub type and wear flags).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemCategory {
    Weapon,
    Armor,
    Helmet,
    Shield,
    Shoes,
    Bracelet,
    Necklace,
    Earring,
    Belt,
    Talisman,
    Glove,
    Costume,
    Consumable,
    SkillBook,
    Chest,
    Material,
    SpiritStone,
    DragonStone,
    Pet,
    Fishing,
    QuestItem,
    Special,
    Other,
}

impl ItemCategory {
    pub const ALL: [Self; 23] = [
        Self::Weapon,
        Self::Armor,
        Self::Helmet,
        Self::Shield,
        Self::Shoes,
        Self::Bracelet,
        Self::Necklace,
        Self::Earring,
        Self::Belt,
        Self::Talisman,
        Self::Glove,
        Self::Costume,
        Self::Consumable,
        Self::SkillBook,
        Self::Chest,
        Self::Material,
        Self::SpiritStone,
        Self::DragonStone,
        Self::Pet,
        Self::Fishing,
        Self::QuestItem,
        Self::Special,
        Self::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Weapon => "Silah",
            Self::Armor => "Zırh",
            Self::Helmet => "Kask",
            Self::Shield => "Kalkan",
            Self::Shoes => "Ayakkabı",
            Self::Bracelet => "Bilezik",
            Self::Necklace => "Kolye",
            Self::Earring => "Küpe",
            Self::Belt => "Kuşak",
            Self::Talisman => "Tılsım",
            Self::Glove => "Eldiven",
            Self::Costume => "Kostüm",
            Self::Consumable => "Tüketilebilir",
            Self::SkillBook => "Beceri kitabı",
            Self::Chest => "Sandık",
            Self::Material => "Malzeme",
            Self::SpiritStone => "Ruh taşı",
            Self::DragonStone => "Simya taşı",
            Self::Pet => "Evcil hayvan",
            Self::Fishing => "Balıkçılık",
            Self::QuestItem => "Görev eşyası",
            Self::Special => "Özel ve eşsiz",
            Self::Other => "Diğer",
        }
    }

    /// The category of an item.
    pub fn of(item: &ItemRecord) -> Self {
        let wears = |flag: &str| item.wear_flags.iter().any(|present| present == flag);
        match item.item_type.as_str() {
            "ITEM_WEAPON" => Self::Weapon,
            "ITEM_ARMOR" => match item.sub_type.as_str() {
                "ARMOR_BODY" => Self::Armor,
                "ARMOR_HEAD" => Self::Helmet,
                "ARMOR_SHIELD" => Self::Shield,
                "ARMOR_FOOTS" => Self::Shoes,
                "ARMOR_WRIST" => Self::Bracelet,
                "ARMOR_NECK" => Self::Necklace,
                "ARMOR_EAR" => Self::Earring,
                "ARMOR_PENDANT" => Self::Talisman,
                "ARMOR_GLOVE" => Self::Glove,
                _ if wears("WEAR_HEAD") => Self::Helmet,
                _ if wears("WEAR_SHIELD") => Self::Shield,
                _ if wears("WEAR_FOOTS") => Self::Shoes,
                _ if wears("WEAR_WRIST") => Self::Bracelet,
                _ if wears("WEAR_NECK") => Self::Necklace,
                _ if wears("WEAR_EAR") => Self::Earring,
                _ => Self::Armor,
            },
            "ITEM_BELT" => Self::Belt,
            "ITEM_COSTUME" | "ITEM_SHINING" | "ITEM_HAIR" => Self::Costume,
            "ITEM_USE" | "ITEM_AUTOUSE" | "ITEM_BLEND" | "ITEM_POLYMORPH" | "ITEM_SKILLFORGET" => Self::Consumable,
            "ITEM_SKILLBOOK" => Self::SkillBook,
            "ITEM_TREASURE_BOX" | "ITEM_TREASURE_KEY" | "ITEM_GIFTBOX" | "ITEM_GACHA" => Self::Chest,
            "ITEM_MATERIAL" | "ITEM_RESOURCE" => Self::Material,
            "ITEM_METIN" => Self::SpiritStone,
            "ITEM_DS" | "ITEM_SPECIAL_DS" | "ITEM_EXTRACT" => Self::DragonStone,
            "ITEM_PET" | "ITEM_GROWTHPET" => Self::Pet,
            "ITEM_FISH" | "ITEM_ROD" => Self::Fishing,
            "ITEM_QUEST" => Self::QuestItem,
            "ITEM_UNIQUE" | "ITEM_SPECIAL" | "ITEM_RING" => Self::Special,
            _ => Self::Other,
        }
    }

    /// Whether the panel offers the sub types of this category (only where they tell a player something).
    pub fn has_sub_categories(self) -> bool {
        matches!(self, Self::Weapon | Self::Costume | Self::Consumable | Self::Material | Self::Pet | Self::SpiritStone | Self::Special)
    }
}

/// Vnum sets taken from the relation index, for the filters about relations.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RelationSets {
    pub droppable_items: BTreeSet<u32>,
    pub chest_content_items: BTreeSet<u32>,
    pub craftable_items: BTreeSet<u32>,
    pub quest_items: BTreeSet<u32>,
    /// Map folder name -> the mobs that spawn there.
    pub mobs_by_map: BTreeMap<String, BTreeSet<u32>>,
}

impl RelationSets {
    /// Takes the sets out of the relation index.
    pub fn from_index(index: &hyunasf_tools::game_data::GameDataIndex) -> Self {
        Self {
            droppable_items: index.droppable_item_vnums(),
            chest_content_items: index.chest_content_item_vnums(),
            craftable_items: index.craftable_item_vnums(),
            quest_items: index.quest_item_vnums(),
            mobs_by_map: index.spawns.maps().map(|(name, mobs)| (name.to_string(), mobs.clone())).collect(),
        }
    }
}

/// What the item filter panel holds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ItemFilters {
    /// Usable by at least one of these classes (empty: no class filter). Only equipment is class bound, so with a
    /// class chosen only equipment is listed.
    pub classes: BTreeSet<CharacterClass>,
    /// Whole categories.
    pub categories: BTreeSet<ItemCategory>,
    /// Single sub types (`WEAPON_SWORD`) chosen without their whole category.
    pub sub_categories: BTreeSet<String>,
    pub level: Option<NumberRange>,
    /// What an NPC shop charges (the `GOLD` column).
    pub shop_price: Option<NumberRange>,
    /// What an NPC pays for it.
    pub sell_price: Option<NumberRange>,
    pub quest_item: TriState,
    pub droppable: TriState,
    pub from_chest: TriState,
    pub craftable: TriState,
    pub sellable: TriState,
    pub tradable: TriState,
    pub upgradable: TriState,
}

/// What an NPC pays for one of the item: a fifth of the `SHOP_BUY_PRICE` column
/// (`hyunasf_game_service::shop::sell`).
pub fn npc_sell_price(item: &ItemRecord) -> i64 {
    item.shop_buy_price / 5
}

fn has_flag(flags: &[String], wanted: &str) -> bool {
    flags.iter().any(|flag| flag == wanted)
}

/// Equipment is what classes are locked out of: things that are worn.
pub fn is_equipment(item: &ItemRecord) -> bool {
    !item.wear_flags.is_empty() || matches!(item.item_type.as_str(), "ITEM_WEAPON" | "ITEM_ARMOR" | "ITEM_COSTUME" | "ITEM_BELT")
}

impl ItemFilters {
    /// How many filters are set (for the "Filtreler (3)" button).
    pub fn active_count(&self) -> usize {
        usize::from(!self.classes.is_empty())
            + usize::from(!self.categories.is_empty() || !self.sub_categories.is_empty())
            + [self.level, self.shop_price, self.sell_price].iter().filter(|range| range.is_some()).count()
            + [self.quest_item, self.droppable, self.from_chest, self.craftable, self.sellable, self.tradable, self.upgradable].iter().filter(|state| state.is_set()).count()
    }

    /// The active filters as one plain sentence part each ("Sınıf: Ninja", "Seviye 30–60").
    pub fn summary(&self) -> Vec<String> {
        let mut parts = Vec::new();
        if !self.classes.is_empty() {
            parts.push(format!("Sınıf: {}", self.classes.iter().map(|class| class.label()).collect::<Vec<_>>().join(", ")));
        }
        let mut kinds: Vec<String> = self.categories.iter().map(|category| category.label().to_string()).collect();
        kinds.extend(self.sub_categories.iter().map(|sub_type| item_sub_type_label(sub_type).unwrap_or_else(|| sub_type.clone())));
        if !kinds.is_empty() {
            parts.push(format!("Tür: {}", kinds.join(", ")));
        }
        for (label, range) in [("Seviye", self.level), ("Dükkan fiyatı", self.shop_price), ("Satış değeri", self.sell_price)] {
            if let Some((low, high)) = range {
                parts.push(format!("{label} {}–{}", super::labels::grouped_number(low), super::labels::grouped_number(high)));
            }
        }
        for (label, state) in [("Görev eşyası", self.quest_item), ("Düşebilir", self.droppable), ("Sandıktan çıkar", self.from_chest), ("Üretilebilir", self.craftable), ("Satılabilir", self.sellable), ("Takas edilebilir", self.tradable), ("Yükseltilebilir", self.upgradable)] {
            if state.is_set() {
                parts.push(format!("{label}: {}", state.label().to_lowercase()));
            }
        }
        parts
    }

    pub fn matches(&self, item: &ItemRecord, relations: Option<&RelationSets>) -> bool {
        if !self.classes.is_empty() && !(is_equipment(item) && self.classes.iter().any(|class| class.can_use(item))) {
            return false;
        }
        if (!self.categories.is_empty() || !self.sub_categories.is_empty()) && !(self.categories.contains(&ItemCategory::of(item)) || self.sub_categories.contains(&item.sub_type)) {
            return false;
        }
        if !in_range(self.level, item.level_limit.unwrap_or(0)) || !in_range(self.shop_price, item.gold) || !in_range(self.sell_price, npc_sell_price(item)) {
            return false;
        }
        if !self.sellable.accepts(!has_flag(&item.anti_flags, "ANTI_SELL")) || !self.tradable.accepts(!has_flag(&item.anti_flags, "ANTI_GIVE")) || !self.upgradable.accepts(item.refined_vnum != 0) {
            return false;
        }
        match relations {
            Some(sets) => {
                let is_quest_item = item.item_type == "ITEM_QUEST" || sets.quest_items.contains(&item.vnum);
                self.quest_item.accepts(is_quest_item) && self.droppable.accepts(sets.droppable_items.contains(&item.vnum)) && self.from_chest.accepts(sets.chest_content_items.contains(&item.vnum)) && self.craftable.accepts(sets.craftable_items.contains(&item.vnum))
            }
            None => self.quest_item.accepts(item.item_type == "ITEM_QUEST") || !self.quest_item.is_set(),
        }
    }
}

/// The strength groups of the mob filter, weakest first.
pub const MOB_RANKS: [&str; 6] = ["PAWN", "S_PAWN", "KNIGHT", "S_KNIGHT", "BOSS", "KING"];

/// What the mob filter panel holds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MobFilters {
    pub level: Option<NumberRange>,
    pub health: Option<NumberRange>,
    pub experience: Option<NumberRange>,
    /// `RANK` values (`PAWN`, `BOSS`, ...).
    pub ranks: BTreeSet<String>,
    /// `TYPE` values (`MONSTER`, `NPC`, ...).
    pub types: BTreeSet<String>,
    pub aggressive: TriState,
    pub boss: TriState,
    /// Race flags (`ANIMAL`, `UNDEAD`, ...); a mob passes with at least one of them.
    pub races: BTreeSet<String>,
    /// Map folder names; a mob passes when it spawns on at least one of them.
    pub maps: BTreeSet<String>,
}

impl MobFilters {
    pub fn active_count(&self) -> usize {
        [self.level, self.health, self.experience].iter().filter(|range| range.is_some()).count()
            + [!self.ranks.is_empty(), !self.types.is_empty(), !self.races.is_empty(), !self.maps.is_empty(), self.aggressive.is_set(), self.boss.is_set()].iter().filter(|set| **set).count()
    }

    pub fn summary(&self) -> Vec<String> {
        let mut parts = Vec::new();
        for (label, range) in [("Seviye", self.level), ("Can", self.health), ("Tecrübe", self.experience)] {
            if let Some((low, high)) = range {
                parts.push(format!("{label} {}–{}", super::labels::grouped_number(low), super::labels::grouped_number(high)));
            }
        }
        if !self.ranks.is_empty() {
            parts.push(format!("Güç: {}", self.ranks.iter().map(|rank| mob_rank_label(rank)).collect::<Vec<_>>().join(", ")));
        }
        if !self.types.is_empty() {
            parts.push(format!("Tür: {}", self.types.iter().map(|mob_type| mob_type_label(mob_type)).collect::<Vec<_>>().join(", ")));
        }
        if !self.races.is_empty() {
            parts.push(format!("Irk: {}", self.races.iter().map(|race| mob_flag_label(race)).collect::<Vec<_>>().join(", ")));
        }
        if !self.maps.is_empty() {
            parts.push(format!("Harita: {}", self.maps.iter().map(|map| super::relations::map_label(map)).collect::<Vec<_>>().join(", ")));
        }
        for (label, state) in [("Saldırgan", self.aggressive), ("Boss", self.boss)] {
            if state.is_set() {
                parts.push(format!("{label}: {}", state.label().to_lowercase()));
            }
        }
        parts
    }

    pub fn matches(&self, mob: &MobRecord, relations: Option<&RelationSets>) -> bool {
        if !in_range(self.level, mob.level) || !in_range(self.health, mob.max_hp) || !in_range(self.experience, mob.experience) {
            return false;
        }
        if (!self.ranks.is_empty() && !self.ranks.contains(&mob.rank)) || (!self.types.is_empty() && !self.types.contains(&mob.mob_type)) {
            return false;
        }
        if !self.aggressive.accepts(has_flag(&mob.ai_flags, "AGGR")) || !self.boss.accepts(is_boss_rank(&mob.rank) && mob.mob_type == "MONSTER") {
            return false;
        }
        if !self.races.is_empty() && !mob.race_flags.iter().any(|flag| self.races.contains(flag)) {
            return false;
        }
        if !self.maps.is_empty() {
            // Without the relation index nothing is known about maps: let the mob pass.
            if let Some(sets) = relations {
                return self.maps.iter().any(|map| sets.mobs_by_map.get(map).is_some_and(|mobs| mobs.contains(&mob.vnum)));
            }
        }
        true
    }
}

/// A checkbox option with how many records carry it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterOption<Value> {
    pub value: Value,
    pub label: String,
    pub count: usize,
}

/// One category of the item tree with its sub types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryOption {
    pub category: ItemCategory,
    pub count: usize,
    /// Sub types present in the data (empty when the category does not offer them).
    pub sub_categories: Vec<FilterOption<String>>,
}

/// The options and slider bounds of the item panel, computed once per catalog.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemFacets {
    pub categories: Vec<CategoryOption>,
    pub class_counts: Vec<(CharacterClass, usize)>,
    pub highest_level: i64,
    pub highest_shop_price: i64,
    pub highest_sell_price: i64,
}

impl ItemFacets {
    pub fn build(items: &[ItemRecord]) -> Self {
        let mut category_counts: BTreeMap<ItemCategory, (usize, BTreeMap<&str, usize>)> = BTreeMap::new();
        let mut facets = Self::default();
        let mut class_counts = [0usize; 5];
        for item in items {
            let entry = category_counts.entry(ItemCategory::of(item)).or_default();
            entry.0 += 1;
            if !item.sub_type.is_empty() && item_sub_type_label(&item.sub_type).is_some() {
                *entry.1.entry(item.sub_type.as_str()).or_default() += 1;
            }
            if is_equipment(item) {
                for (position, class) in CharacterClass::ALL.into_iter().enumerate() {
                    class_counts[position] += usize::from(class.can_use(item));
                }
            }
            facets.highest_level = facets.highest_level.max(item.level_limit.unwrap_or(0));
            facets.highest_shop_price = facets.highest_shop_price.max(item.gold);
            facets.highest_sell_price = facets.highest_sell_price.max(npc_sell_price(item));
        }
        facets.class_counts = CharacterClass::ALL.into_iter().zip(class_counts).collect();
        facets.categories = ItemCategory::ALL
            .into_iter()
            .filter_map(|category| {
                let (count, sub_types) = category_counts.get(&category)?;
                let mut sub_categories: Vec<FilterOption<String>> = if category.has_sub_categories() {
                    sub_types.iter().map(|(sub_type, count)| FilterOption { value: (*sub_type).to_string(), label: item_sub_type_label(sub_type).unwrap_or_else(|| (*sub_type).to_string()), count: *count }).collect()
                } else {
                    Vec::new()
                };
                sub_categories.sort_by(|left, right| right.count.cmp(&left.count).then_with(|| left.label.cmp(&right.label)));
                if sub_categories.len() < 2 {
                    sub_categories.clear();
                }
                Some(CategoryOption { category, count: *count, sub_categories })
            })
            .collect();
        facets
    }
}

/// The options and slider bounds of the mob panel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MobFacets {
    pub ranks: Vec<FilterOption<String>>,
    pub types: Vec<FilterOption<String>>,
    pub races: Vec<FilterOption<String>>,
    pub highest_level: i64,
    pub highest_health: i64,
    pub highest_experience: i64,
}

impl MobFacets {
    pub fn build(mobs: &[MobRecord]) -> Self {
        let mut facets = Self::default();
        let mut ranks: BTreeMap<&str, usize> = BTreeMap::new();
        let mut types: BTreeMap<&str, usize> = BTreeMap::new();
        let mut races: BTreeMap<&str, usize> = BTreeMap::new();
        for mob in mobs {
            *ranks.entry(mob.rank.as_str()).or_default() += 1;
            *types.entry(mob.mob_type.as_str()).or_default() += 1;
            for race in &mob.race_flags {
                *races.entry(race.as_str()).or_default() += 1;
            }
            facets.highest_level = facets.highest_level.max(mob.level);
            facets.highest_health = facets.highest_health.max(mob.max_hp);
            facets.highest_experience = facets.highest_experience.max(mob.experience);
        }
        facets.ranks = MOB_RANKS.iter().filter_map(|rank| Some(FilterOption { value: (*rank).to_string(), label: mob_rank_label(rank), count: *ranks.get(rank)? })).collect();
        let by_count = |counts: BTreeMap<&str, usize>, label: fn(&str) -> String| {
            let mut options: Vec<FilterOption<String>> = counts.into_iter().filter(|(value, _)| !value.is_empty()).map(|(value, count)| FilterOption { value: value.to_string(), label: label(value), count }).collect();
            options.sort_by(|left, right| right.count.cmp(&left.count).then_with(|| left.label.cmp(&right.label)));
            options
        };
        facets.types = by_count(types, mob_type_label);
        facets.races = by_count(races, mob_flag_label);
        facets
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(vnum: u32, item_type: &str, sub_type: &str) -> ItemRecord {
        ItemRecord { vnum, vnum_end: vnum, item_type: item_type.to_string(), sub_type: sub_type.to_string(), ..ItemRecord::default() }
    }

    fn flags(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_string()).collect()
    }

    #[test]
    fn categories_follow_type_sub_type_and_wear() {
        assert_eq!(ItemCategory::of(&item(1, "ITEM_WEAPON", "WEAPON_SWORD")), ItemCategory::Weapon);
        assert_eq!(ItemCategory::of(&item(1, "ITEM_ARMOR", "ARMOR_FOOTS")), ItemCategory::Shoes);
        assert_eq!(ItemCategory::of(&ItemRecord { wear_flags: flags(&["WEAR_EAR"]), ..item(1, "ITEM_ARMOR", "") }), ItemCategory::Earring);
        assert_eq!(ItemCategory::of(&item(1, "ITEM_BELT", "")), ItemCategory::Belt);
        assert_eq!(ItemCategory::of(&item(1, "ITEM_GIFTBOX", "")), ItemCategory::Chest);
        assert_eq!(ItemCategory::of(&item(1, "ITEM_SOMETHING", "")), ItemCategory::Other);
        for category in ItemCategory::ALL {
            assert!(!category.label().is_empty());
        }
    }

    #[test]
    fn class_filter_lists_equipment_a_chosen_class_can_use() {
        let sword = ItemRecord { anti_flags: flags(&["ANTI_MUDANG", "ANTI_WOLFMAN"]), wear_flags: flags(&["WEAR_WEAPON"]), ..item(10, "ITEM_WEAPON", "WEAPON_SWORD") };
        let potion = item(27001, "ITEM_USE", "USE_POTION");
        let shaman = ItemFilters { classes: BTreeSet::from([CharacterClass::Shaman]), ..ItemFilters::default() };
        assert!(!shaman.matches(&sword, None));
        assert!(!shaman.matches(&potion, None), "not equipment");
        let either = ItemFilters { classes: BTreeSet::from([CharacterClass::Shaman, CharacterClass::Ninja]), ..ItemFilters::default() };
        assert!(either.matches(&sword, None));
        assert!(ItemFilters::default().matches(&potion, None));
    }

    #[test]
    fn ranges_categories_and_properties_combine() {
        let sword = ItemRecord { level_limit: Some(30), gold: 5_000, shop_buy_price: 1_000, refined_vnum: 11, anti_flags: flags(&["ANTI_GIVE"]), ..item(10, "ITEM_WEAPON", "WEAPON_SWORD") };
        let filters = ItemFilters { level: Some((20, 40)), shop_price: Some((0, 5_000)), sell_price: Some((200, 200)), categories: BTreeSet::from([ItemCategory::Armor]), sub_categories: BTreeSet::from(["WEAPON_SWORD".to_string()]), upgradable: TriState::Yes, tradable: TriState::No, sellable: TriState::Yes, ..ItemFilters::default() };
        assert!(filters.matches(&sword, None));
        assert_eq!(filters.active_count(), 7);
        assert!(!ItemFilters { level: Some((31, 40)), ..ItemFilters::default() }.matches(&sword, None));
        assert!(!ItemFilters { categories: BTreeSet::from([ItemCategory::Armor]), ..ItemFilters::default() }.matches(&sword, None));
        assert!(!ItemFilters { tradable: TriState::Yes, ..ItemFilters::default() }.matches(&sword, None));
        assert_eq!(filters.summary().len(), 7);
    }

    #[test]
    fn relation_filters_need_the_sets_and_pass_everything_without_them() {
        let sword = item(10, "ITEM_WEAPON", "WEAPON_SWORD");
        let sets = RelationSets { droppable_items: BTreeSet::from([10]), quest_items: BTreeSet::from([10]), ..RelationSets::default() };
        let droppable = ItemFilters { droppable: TriState::Yes, ..ItemFilters::default() };
        assert!(droppable.matches(&sword, Some(&sets)));
        assert!(droppable.matches(&sword, None));
        assert!(!ItemFilters { droppable: TriState::No, ..ItemFilters::default() }.matches(&sword, Some(&sets)));
        assert!(!ItemFilters { from_chest: TriState::Yes, ..ItemFilters::default() }.matches(&sword, Some(&sets)));
        assert!(ItemFilters { quest_item: TriState::Yes, ..ItemFilters::default() }.matches(&sword, Some(&sets)));
    }

    #[test]
    fn mob_filters() {
        let orc = MobRecord { vnum: 691, level: 50, max_hp: 24_618, rank: "BOSS".to_string(), mob_type: "MONSTER".to_string(), ai_flags: flags(&["AGGR"]), race_flags: flags(&["ORC"]), ..MobRecord::default() };
        let sets = RelationSets { mobs_by_map: BTreeMap::from([("map_a".to_string(), BTreeSet::from([691]))]), ..RelationSets::default() };
        let filters = MobFilters { level: Some((40, 60)), ranks: BTreeSet::from(["BOSS".to_string()]), aggressive: TriState::Yes, boss: TriState::Yes, races: BTreeSet::from(["ORC".to_string()]), maps: BTreeSet::from(["map_a".to_string()]), ..MobFilters::default() };
        assert!(filters.matches(&orc, Some(&sets)));
        assert_eq!(filters.active_count(), 6);
        assert!(!MobFilters { maps: BTreeSet::from(["map_b".to_string()]), ..MobFilters::default() }.matches(&orc, Some(&sets)));
        assert!(!MobFilters { aggressive: TriState::No, ..MobFilters::default() }.matches(&orc, None));
        assert!(!MobFilters { health: Some((0, 100)), ..MobFilters::default() }.matches(&orc, None));
        assert!(!filters.summary().is_empty());
    }

    #[test]
    fn facets_count_options_and_find_the_slider_bounds() {
        let items = vec![
            ItemRecord { level_limit: Some(30), gold: 100, ..item(10, "ITEM_WEAPON", "WEAPON_SWORD") },
            ItemRecord { gold: 900, shop_buy_price: 50, ..item(11, "ITEM_WEAPON", "WEAPON_DAGGER") },
            item(12, "ITEM_WEAPON", "WEAPON_SWORD"),
            item(13, "ITEM_ARMOR", "ARMOR_BODY"),
        ];
        let facets = ItemFacets::build(&items);
        assert_eq!((facets.highest_level, facets.highest_shop_price, facets.highest_sell_price), (30, 900, 10));
        assert_eq!((facets.categories[0].category, facets.categories[0].count), (ItemCategory::Weapon, 3));
        assert_eq!(facets.categories[0].sub_categories[0].count, 2);
        assert!(facets.categories[1].sub_categories.is_empty());
        assert_eq!(facets.class_counts[0], (CharacterClass::Warrior, 4));

        let mobs = vec![MobRecord { rank: "BOSS".to_string(), mob_type: "MONSTER".to_string(), level: 50, ..MobRecord::default() }, MobRecord { rank: "PAWN".to_string(), mob_type: "NPC".to_string(), ..MobRecord::default() }];
        let facets = MobFacets::build(&mobs);
        assert_eq!(facets.ranks.iter().map(|option| option.value.as_str()).collect::<Vec<_>>(), ["PAWN", "BOSS"]);
        assert_eq!((facets.types.len(), facets.highest_level), (2, 50));
    }
}
