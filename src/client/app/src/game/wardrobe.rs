//! The wardrobe: the looks a character keeps for good. A costume that is broken is gone and its look stays in the wardrobe
//! ever after (it goes with the character, and when the character changes its sex); a look that is chosen there is what everybody sees, whatever is worn underneath, and gives no bonuses.
//! Whole outfits are kept as presets and put on at once.
//!
//! The old client has nothing like it: the system is HyunaSF's own (the user's wish, 2026-12-31;
//! `docs/plans/wardrobe-system.md`). Client and server talk about it in command lines, as about the storages:
//!
//! | The client says | Meaning |
//! |---|---|
//! | `/wardrobe_break <cell> <vnum>` | break the costume `vnum` that lies in this cell of the inventory window |
//! | `/wardrobe_wear <vnum>` | show this look of the wardrobe |
//! | `/wardrobe_take_off <slot>` | show what is really worn in this slot again; `all` for every slot |
//! | `/wardrobe_preset_save <name>` | keep the looks shown now under this name, in place of a preset with the same name |
//! | `/wardrobe_preset_wear <number>` `/wardrobe_preset_delete <number>` | show the looks of a preset; forget it |
//!
//! | The server says | Meaning |
//! |---|---|
//! | `WardrobeClear` | everything known about the wardrobe is forgotten; what is in it follows |
//! | `WardrobeItems <vnum> ...` | these looks are in the wardrobe too (as many lines as it takes) |
//! | `WardrobeAdded <vnum>` | a costume was just broken: its look is in the wardrobe now |
//! | `WardrobeLook <looks>` | the looks shown now, all of them |
//! | `WardrobePreset <number> <looks> <name>` | there is a preset like this now |
//! | `WardrobePresetRemoved <number>` | there is no preset with this number any more |
//! | `WardrobeRefused <reason>` | what was asked for last is not done ([`refusal_text`]) |
//!
//! `<looks>` is `slot=vnum,slot=vnum`, or `-` for none. The slots are the words of [`LookSlot::word`].
//!
//! The server keeps the wardrobe and decides; nothing here changes before it says so. Knows nothing of windows and
//! packets.

use std::collections::BTreeMap;

use hyunasf_assets::formats::character::item_catalog::{ItemEntry, item_type};
use hyunasf_assets::formats::motion::player_motion_table::PlayerRace;
use hyunasf_protocol::generated::constants::{COSTUME_ACCE, COSTUME_BODY, COSTUME_HAIR, COSTUME_MOUNT, COSTUME_WEAPON, ITEM_COSTUME, PET_PAY, WEAPON_BELL, WEAPON_BOW, WEAPON_CLAW, WEAPON_DAGGER, WEAPON_FAN, WEAPON_SWORD, WEAPON_TWO_HANDED};

use super::item_tooltip::{is_for_sex_of, may_race_wear};

/// Columns and rows of the part that shows the looks of a category, one page of them.
pub const COLUMN_COUNT: usize = 10;
pub const PAGE_ROW_COUNT: usize = 6;
/// The longest name of a preset.
pub const MAXIMUM_PRESET_NAME_LENGTH: usize = 16;

/// What the player is told before a costume is broken (the user's words).
const BREAK_QUESTION: &str = "Bu kostümü kırmak istiyor musun?\nKalıcı olarak yok edilecektir.";
/// Why nothing is asked of the server.
pub const NOT_A_COSTUME_TEXT: &str = "Bu eşya bir kostüm değil, kırılamaz.";
pub const WORN_COSTUME_TEXT: &str = "Kuşandığın bir kostüm kırılamaz; önce çıkar.";
pub const ALREADY_COLLECTED_TEXT: &str = "Bu kostüm zaten gardırobunda; kırılamaz.";
/// Costumes of another class can be broken, those of the other sex cannot (the user's decision, 2026-12-31).
pub const OTHER_SEX_TEXT: &str = "Başka cinsiyetin kostümü kırılamaz.";
pub const WRONG_WEARER_TEXT: &str = "Karakterin bu görünümü kullanamaz.";
pub const NAMELESS_PRESET_TEXT: &str = "Şablona bir ad ver.";
/// The server did not tell yet what is in the wardrobe; until then nothing is asked of it.
pub const UNKNOWN_WARDROBE_TEXT: &str = "Gardırop bilgisi sunucudan bekleniyor.";
/// What the player is told when the pointer becomes the pincers.
pub const BREAKING_HINT_TEXT: &str = "Kırmak istediğin kostüme tıkla. Vazgeçmek için sağ tık ya da Esc.";

/// How the lines write that no look is shown.
const NO_LOOKS: &str = "-";

/// The kinds of weapon a look can be for, with their words: a look is shown over a weapon of its own kind only, so each
/// kind keeps a look of its own (an assassin changes between dagger and bow without choosing anew).
const WEAPON_KINDS: [(u32, &str); 7] = [(WEAPON_SWORD, "sword"), (WEAPON_DAGGER, "dagger"), (WEAPON_BOW, "bow"), (WEAPON_TWO_HANDED, "two-handed"), (WEAPON_BELL, "bell"), (WEAPON_FAN, "fan"), (WEAPON_CLAW, "claw")];

/// The groups the wardrobe is looked through by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WardrobeCategory {
    #[default]
    Body,
    Hair,
    Weapon,
    Sash,
    Mount,
    Pet,
}

impl WardrobeCategory {
    pub const ALL: [Self; 6] = [Self::Body, Self::Hair, Self::Weapon, Self::Sash, Self::Mount, Self::Pet];
}

/// The type of a pet's item in the client's table, which is not the server's `ITEM_PET`.
const PET_ITEM_TYPE: u32 = item_type::PET as u32;

/// What a look takes the place of. One look at a time is shown in each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LookSlot {
    Body,
    Hair,
    /// A weapon of this kind (`WEAPON_*`).
    Weapon(u32),
    Sash,
    Mount,
    Pet,
}

impl LookSlot {
    /// The slot the item is a look for; `None` for an item that cannot be broken.
    fn of_item(entry: &ItemEntry) -> Option<Self> {
        let (item_type, sub_type) = (u32::from(entry.details.item_type), u32::from(entry.details.sub_type));
        Some(match (item_type, sub_type) {
            (ITEM_COSTUME, COSTUME_BODY) => Self::Body,
            (ITEM_COSTUME, COSTUME_HAIR) => Self::Hair,
            (ITEM_COSTUME, COSTUME_ACCE) => Self::Sash,
            (ITEM_COSTUME, COSTUME_MOUNT) => Self::Mount,
            (ITEM_COSTUME, COSTUME_WEAPON) => {
                let kind = u32::try_from(entry.look_value()).ok()?;
                WEAPON_KINDS.iter().find(|(known, _)| *known == kind).map(|_| Self::Weapon(kind))?
            }
            (PET_ITEM_TYPE, PET_PAY) => Self::Pet,
            _ => return None,
        })
    }

    pub fn category(self) -> WardrobeCategory {
        match self {
            Self::Body => WardrobeCategory::Body,
            Self::Hair => WardrobeCategory::Hair,
            Self::Weapon(_) => WardrobeCategory::Weapon,
            Self::Sash => WardrobeCategory::Sash,
            Self::Mount => WardrobeCategory::Mount,
            Self::Pet => WardrobeCategory::Pet,
        }
    }

    /// How the lines name the slot; `None` for a kind of weapon that has no looks.
    fn word(self) -> Option<&'static str> {
        Some(match self {
            Self::Body => "body",
            Self::Hair => "hair",
            Self::Weapon(kind) => WEAPON_KINDS.iter().find(|(known, _)| *known == kind)?.1,
            Self::Sash => "sash",
            Self::Mount => "mount",
            Self::Pet => "pet",
        })
    }

    fn from_word(word: &str) -> Option<Self> {
        let of_weapon = || WEAPON_KINDS.iter().find(|(_, known)| *known == word).map(|(kind, _)| Self::Weapon(*kind));
        [Self::Body, Self::Hair, Self::Sash, Self::Mount, Self::Pet].into_iter().find(|slot| slot.word() == Some(word)).or_else(of_weapon)
    }
}

/// The looks that are shown, by what they take the place of.
pub type Looks = BTreeMap<LookSlot, u32>;

fn read_looks(text: &str) -> Option<Looks> {
    if text == NO_LOOKS {
        return Some(Looks::new());
    }
    text.split(',').map(|look| look.split_once('=').and_then(|(slot, vnum)| Some((LookSlot::from_word(slot)?, vnum.parse().ok()?)))).collect()
}

/// What the client's tables say about a costume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostumeTraits {
    pub slot: LookSlot,
    pub name: String,
    pub icon_path: String,
    pub height_cells: usize,
    /// Who cannot wear it (`ITEM_ANTIFLAG_*`).
    pub anti_flags: u32,
}

impl CostumeTraits {
    /// `None` for an item that is no costume, and for one the tables have no picture for.
    pub fn of_item(entry: &ItemEntry) -> Option<Self> {
        Some(Self { slot: LookSlot::of_item(entry)?, name: entry.name.clone(), icon_path: entry.icon_path.clone()?, height_cells: usize::from(entry.details.size).clamp(1, PAGE_ROW_COUNT), anti_flags: entry.details.anti_flags })
    }

    /// Whether a character of this race can show the look. An unknown race (the character is not there yet) can.
    pub fn suits(&self, race: Option<PlayerRace>) -> bool {
        race.is_none_or(|race| may_race_wear(self.anti_flags, race))
    }

    /// Whether the costume is made for the sex of this race, whatever its class. An unknown race is not held against it:
    /// the server decides.
    fn is_for_sex_of(&self, race: Option<PlayerRace>) -> bool {
        race.is_none_or(|race| is_for_sex_of(self.anti_flags, race))
    }
}

/// Looks kept together under a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preset {
    pub number: u32,
    pub name: String,
    pub looks: Looks,
}

/// Something the server says about the wardrobe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WardrobeNotice {
    Cleared,
    Collected(Vec<u32>),
    Added(u32),
    LooksShown(Looks),
    PresetKept(Preset),
    PresetRemoved(u32),
    Refused(String),
    /// A line about the wardrobe this client cannot read.
    Unreadable(String),
}

impl WardrobeNotice {
    /// Reads a command line of the server; `None` for one that is not about the wardrobe.
    pub fn parse(line: &str) -> Option<Self> {
        let (command, rest) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
        let rest = rest.trim();
        let notice = match command {
            "WardrobeClear" => Some(Self::Cleared),
            "WardrobeItems" => rest.split_whitespace().map(|vnum| vnum.parse().ok()).collect::<Option<_>>().map(Self::Collected),
            "WardrobeAdded" => rest.parse().ok().map(Self::Added),
            "WardrobeLook" => read_looks(rest).map(Self::LooksShown),
            "WardrobePreset" => Self::read_preset(rest).map(Self::PresetKept),
            "WardrobePresetRemoved" => rest.parse().ok().map(Self::PresetRemoved),
            "WardrobeRefused" => Some(Self::Refused(rest.to_owned())),
            _ => return None,
        };
        Some(notice.unwrap_or_else(|| Self::Unreadable(line.trim().to_owned())))
    }

    fn read_preset(text: &str) -> Option<Preset> {
        let mut words = text.splitn(3, ' ');
        let (number, looks, name) = (words.next()?.parse().ok()?, read_looks(words.next()?)?, words.next()?.trim());
        (!name.is_empty()).then(|| Preset { number, name: name.to_owned(), looks })
    }
}

/// What the player is told about a refusal of the server.
pub fn refusal_text(reason: &str) -> String {
    let text = match reason {
        "owned" => ALREADY_COLLECTED_TEXT,
        "not-a-costume" => NOT_A_COSTUME_TEXT,
        "worn" => WORN_COSTUME_TEXT,
        "wrong-wearer" => WRONG_WEARER_TEXT,
        "preset-name" => NAMELESS_PRESET_TEXT,
        "in-use" => "Bu eşya şu anda kullanılıyor; önce onu bırak.",
        "gone" => "Eşya artık orada değil.",
        "not-owned" => "Bu görünüm gardırobunda yok.",
        "preset-limit" => "Daha fazla şablon kaydedilemez; önce birini sil.",
        "busy" => "Şu anda yapılamaz.",
        other => return format!("Gardırop isteği reddedildi ({other})."),
    };
    text.to_owned()
}

/// What the player wants of the wardrobe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WardrobeWish {
    Break { cell: u16, vnum: u32 },
    Wear { vnum: u32 },
    /// `None`: every look.
    TakeOff { slot: Option<LookSlot> },
    /// The name is one of [`preset_name`].
    SavePreset { name: String },
    WearPreset { number: u32 },
    DeletePreset { number: u32 },
}

impl WardrobeWish {
    /// The line that asks the server for it; `None` for a slot the lines have no word for.
    pub fn line(&self) -> Option<String> {
        Some(match self {
            Self::Break { cell, vnum } => format!("/wardrobe_break {cell} {vnum}"),
            Self::Wear { vnum } => format!("/wardrobe_wear {vnum}"),
            Self::TakeOff { slot: None } => "/wardrobe_take_off all".to_owned(),
            Self::TakeOff { slot: Some(slot) } => format!("/wardrobe_take_off {}", slot.word()?),
            Self::SavePreset { name } => format!("/wardrobe_preset_save {name}"),
            Self::WearPreset { number } => format!("/wardrobe_preset_wear {number}"),
            Self::DeletePreset { number } => format!("/wardrobe_preset_delete {number}"),
        })
    }
}

/// `typed` as the name of a preset: the server reads it word by word, so blanks are single ones. `None` without a letter.
pub fn preset_name(typed: &str) -> Option<String> {
    let name: String = typed.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAXIMUM_PRESET_NAME_LENGTH).collect();
    let name = name.trim_end();
    (!name.is_empty()).then(|| name.to_owned())
}

/// The question before the costume called `name` is broken.
pub fn break_question(name: &str) -> String {
    format!("{name}\n{BREAK_QUESTION}")
}

/// A look of the wardrobe in its place on a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlacedLook<'wardrobe> {
    /// The cell of the page its top lies in, counted row by row.
    pub cell: usize,
    pub vnum: u32,
    pub traits: &'wardrobe CostumeTraits,
}

/// What the client knows of the wardrobe.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Wardrobe {
    /// Whether the server said anything yet.
    is_known: bool,
    collected: BTreeMap<u32, CostumeTraits>,
    looks: Looks,
    /// By their numbers.
    presets: BTreeMap<u32, Preset>,
}

impl Wardrobe {
    /// Takes in what the server said. `traits_of` looks a costume up in the client's tables; the numbers of those they do
    /// not know come back: such a look is in the wardrobe, but cannot be shown.
    pub fn apply(&mut self, notice: &WardrobeNotice, traits_of: impl Fn(u32) -> Option<CostumeTraits>) -> Vec<u32> {
        let mut unknown = Vec::new();
        match notice {
            WardrobeNotice::Refused(_) | WardrobeNotice::Unreadable(_) => return unknown,
            WardrobeNotice::Cleared => *self = Self::default(),
            WardrobeNotice::Collected(vnums) => vnums.iter().for_each(|vnum| self.collect(*vnum, &traits_of, &mut unknown)),
            WardrobeNotice::Added(vnum) => self.collect(*vnum, &traits_of, &mut unknown),
            WardrobeNotice::LooksShown(looks) => self.looks = looks.clone(),
            WardrobeNotice::PresetKept(preset) => {
                self.presets.insert(preset.number, preset.clone());
            }
            WardrobeNotice::PresetRemoved(number) => {
                self.presets.remove(number);
            }
        }
        self.is_known = true;
        unknown
    }

    fn collect(&mut self, vnum: u32, traits_of: &impl Fn(u32) -> Option<CostumeTraits>, unknown: &mut Vec<u32>) {
        match traits_of(vnum) {
            Some(traits) => {
                self.collected.insert(vnum, traits);
            }
            None => unknown.push(vnum),
        }
    }

    pub fn is_known(&self) -> bool {
        self.is_known
    }

    pub fn is_collected(&self, vnum: u32) -> bool {
        self.collected.contains_key(&vnum)
    }

    /// Why a character of this race cannot break the item `vnum`, in words for the player; `None` when it can. `traits` is
    /// what the tables say of the item as a costume. The server has the same rules and the last word.
    pub fn reason_not_to_break(&self, vnum: u32, traits: Option<&CostumeTraits>, is_worn: bool, race: Option<PlayerRace>) -> Option<&'static str> {
        let Some(traits) = traits else { return Some(NOT_A_COSTUME_TEXT) };
        if self.is_collected(vnum) {
            Some(ALREADY_COLLECTED_TEXT)
        } else if is_worn {
            Some(WORN_COSTUME_TEXT)
        } else if !traits.is_for_sex_of(race) {
            Some(OTHER_SEX_TEXT)
        } else if !self.is_known {
            // Without the server's word nobody knows whether it is collected already.
            Some(UNKNOWN_WARDROBE_TEXT)
        } else {
            None
        }
    }

    pub fn collected_count(&self) -> usize {
        self.collected.len()
    }

    pub fn traits(&self, vnum: u32) -> Option<&CostumeTraits> {
        self.collected.get(&vnum)
    }

    pub fn looks(&self) -> &Looks {
        &self.looks
    }

    pub fn is_shown(&self, vnum: u32) -> bool {
        self.looks.values().any(|shown| *shown == vnum)
    }

    /// The slot of `category` a character that holds a weapon of the kind `held_weapon` shows a look in, and that look. Of
    /// the weapons it is the held kind's; without a weapon in hand the first one that has a look.
    pub fn look_of(&self, category: WardrobeCategory, held_weapon: Option<u32>) -> Option<(LookSlot, u32)> {
        let is_wanted = |slot: LookSlot| slot.category() == category && match slot {
            LookSlot::Weapon(kind) => held_weapon.is_none_or(|held| held == kind),
            _ => true,
        };
        self.looks.iter().map(|(slot, vnum)| (*slot, *vnum)).find(|(slot, _)| is_wanted(*slot))
    }

    pub fn presets(&self) -> impl Iterator<Item = &Preset> {
        self.presets.values()
    }

    /// Whether the looks shown now are those of the preset.
    pub fn is_preset_shown(&self, preset: &Preset) -> bool {
        preset.looks == self.looks
    }

    /// How high the looks of `category` are laid out: every row of a page has room for the highest.
    fn row_height(&self, category: WardrobeCategory) -> usize {
        self.of_category(category).map(|(_, traits)| traits.height_cells).max().unwrap_or(1)
    }

    fn of_category(&self, category: WardrobeCategory) -> impl Iterator<Item = (u32, &CostumeTraits)> {
        self.collected.iter().map(|(vnum, traits)| (*vnum, traits)).filter(move |(_, traits)| traits.slot.category() == category)
    }

    fn page_capacity(&self, category: WardrobeCategory) -> usize {
        PAGE_ROW_COUNT / self.row_height(category) * COLUMN_COUNT
    }

    /// How many pages the looks of `category` fill; one when there are none.
    pub fn page_count(&self, category: WardrobeCategory) -> usize {
        self.of_category(category).count().div_ceil(self.page_capacity(category)).max(1)
    }

    /// The looks of `category` on the page `page`, in the order of their numbers.
    pub fn page(&self, category: WardrobeCategory, page: usize) -> Vec<PlacedLook<'_>> {
        let (row_height, capacity) = (self.row_height(category), self.page_capacity(category));
        let on_page = self.of_category(category).skip(page * capacity).take(capacity).enumerate();
        on_page.map(|(index, (vnum, traits))| PlacedLook { cell: index / COLUMN_COUNT * row_height * COLUMN_COUNT + index % COLUMN_COUNT, vnum, traits }).collect()
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/wardrobe.rs"]
mod tests;
