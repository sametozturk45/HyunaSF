//! What the tooltip of an item says, line by line (the old client's `ItemToolTip.AddItemData`, `uitooltip.py`).
//!
//! The lines carry a class each ([`line_class`]) and no look: the theme's item tooltip gives every class its
//! color. Texts come from the translation table (`locale_game.txt`); a key the table lacks is shown as it is, so
//! that the gap is seen.
//!
//! | Part | Where |
//! |---|---|
//! | title, description, level limit, bonuses, wearers, the look of another item; which kind shows what | here |
//! | what only a game master sees: the item's vnum, kind and socket values | here |
//! | attack and defence, potions, tools, stones as items, dragon soul stones | [`values`] |
//! | the stones in the sockets, the jewels of an accessory | [`sockets`] |
//! | remaining time | [`durations`] |
//!
//! Not ported: skill books (they name a skill), the gold bar's worth in its title, the refine potions' and the
//! buff scroll's own texts, growth pets, the place a warp scroll remembers, soul binding, the hair preview
//! picture, and the hints of other systems (item split keys, wiki, render target).

mod durations;
mod sockets;
mod values;

use hyunasf_assets::formats::character::item_catalog::{ItemEntry, item_type};
use hyunasf_assets::formats::client_proto::ItemTypedValue;
use hyunasf_assets::formats::interface_texts::{InterfaceTexts, TextArgument};
use hyunasf_assets::formats::motion::player_motion_table::{PlayerJob, PlayerRace};
use hyunasf_client::events::{ItemAttribute, ItemProperties};
use hyunasf_protocol::apply_types::APPLY_RANDOM;
use hyunasf_protocol::generated::constants::{
    ACCE_ABSORBED_SOCKET, ACCE_ABSORPTION_SOCKET, APPLY_ACCEDRAIN_RATE, APPLY_MOUNT, ARMOR_EAR, ARMOR_NECK, ARMOR_WRIST, COSTUME_ACCE, ITEM_ANTIFLAG_ASSASSIN, ITEM_ANTIFLAG_FEMALE, ITEM_ANTIFLAG_MALE, ITEM_ANTIFLAG_SHAMAN, ITEM_ANTIFLAG_SURA, ITEM_ANTIFLAG_WARRIOR,
    ITEM_ANTIFLAG_WOLFMAN, ITEM_ARMOR, ITEM_BELT, ITEM_BLEND, ITEM_COSTUME, ITEM_DS, ITEM_FISH, ITEM_LOTTERY, ITEM_METIN, ITEM_PICK, ITEM_QUEST, ITEM_RING, ITEM_ROD, ITEM_UNIQUE, ITEM_USE, ITEM_WEAPON, LIMIT_LEVEL, WEAPON_QUIVER,
};
use hyunasf_ui::TooltipLine;

use super::item_bonus_texts::bonus_text_key;
pub use values::is_switched_on;

/// The kinds of lines an item tooltip has; a theme styles them as `#item-tooltip .<class>`.
pub mod line_class {
    /// The item's name.
    pub const TITLE: &str = "title";
    /// The name of an item that carries added bonuses.
    pub const SPECIAL_TITLE: &str = "special-title";
    pub const DESCRIPTION: &str = "description";
    /// What the item is for (the summary under the description).
    pub const CONDITION: &str = "condition";
    pub const NORMAL: &str = "normal";
    /// A value that helps (attack power, a bonus every item of this kind has).
    pub const POSITIVE: &str = "positive";
    /// A bonus added to this one item.
    pub const BONUS: &str = "bonus";
    /// One of the two rare bonuses (the sixth and seventh).
    pub const RARE_BONUS: &str = "rare-bonus";
    /// A random base bonus, rolled for this one item when it was made (`APPLY_RANDOM`; Owsap's
    /// `APPLY_RANDOM_TEXT_COLOR`, `0xff7AF6D4`, whatever the sign of the amount).
    pub const RANDOM_BONUS: &str = "random-bonus";
    pub const NEGATIVE: &str = "negative";
    /// A requirement the character does not meet; every line of an item the character cannot wear.
    pub const DISABLED: &str = "disabled";
    /// The heading over the name of the item this one looks like.
    pub const LOOK_TITLE: &str = "look-title";
    /// The name of the item this one looks like.
    pub const LOOK_NAME: &str = "look-name";
    /// A socket, empty or with a stone in it: an entry with the stone's picture, its name as the headline and
    /// what it gives under it.
    pub const SOCKET: &str = "socket";
    /// A socket for the better stones.
    pub const GOLD_SOCKET: &str = "gold-socket";
    /// What only a game master sees under the tooltip (`AdditionalTips`): the item's vnum, its kind and the
    /// raw values of its sockets. The old client colors them `0xFFf863ff`, `0xFF00cfb6` and `0xFF00b6d6`.
    pub const GAME_MASTER_VNUM: &str = "game-master-vnum";
    pub const GAME_MASTER_KIND: &str = "game-master-kind";
    pub const GAME_MASTER_SOCKETS: &str = "game-master-sockets";
}

/// Longest line of a description in characters (`DESC_WESTERN_MAX_COLS`).
const DESCRIPTION_LINE_LENGTH: usize = 35;
/// Forces a new line inside a description.
const DESCRIPTION_LINE_BREAK: char = '|';
/// The types the client's table numbers differently from the server's `ITEM_*` ([`item_type`]).
const PET_ITEM_TYPE: u32 = item_type::PET as u32;
const SHINING_ITEM_TYPE: u32 = item_type::SHINING as u32;
/// The first of the rare bonuses among an item's added bonuses (`ATTRIBUTE_SLOT_RARE_START`).
const FIRST_RARE_BONUS_INDEX: usize = 5;
/// The classes that can wear items, as the tooltip names them: (job, flag that forbids it, key of its name).
const WEARING_CLASSES: [(PlayerJob, u32, &str); 5] = [
    (PlayerJob::Warrior, ITEM_ANTIFLAG_WARRIOR, "TOOLTIP_WARRIOR"),
    (PlayerJob::Assassin, ITEM_ANTIFLAG_ASSASSIN, "TOOLTIP_ASSASSIN"),
    (PlayerJob::Sura, ITEM_ANTIFLAG_SURA, "TOOLTIP_SURA"),
    (PlayerJob::Shaman, ITEM_ANTIFLAG_SHAMAN, "TOOLTIP_SHAMAN"),
    (PlayerJob::Wolfman, ITEM_ANTIFLAG_WOLFMAN, "TOOLTIP_WOLFMAN"),
];
/// Whether an item with these `ITEM_ANTIFLAG_*` is not forbidden to the sex of this race; its class is not looked at
/// (`is_for_sex_of` on the server).
pub fn is_for_sex_of(anti_flags: u32, race: PlayerRace) -> bool {
    let sex_flag = if race.is_male() { ITEM_ANTIFLAG_MALE } else { ITEM_ANTIFLAG_FEMALE };
    anti_flags & sex_flag == 0
}

/// Whether a character of this race may wear an item with these `ITEM_ANTIFLAG_*`: neither its class nor its sex is
/// forbidden to.
pub fn may_race_wear(anti_flags: u32, race: PlayerRace) -> bool {
    let job_forbidden = WEARING_CLASSES.iter().any(|(job, flag, _)| *job == race.job() && anti_flags & flag != 0);
    !job_forbidden && is_for_sex_of(anti_flags, race)
}

/// The marbles that turn the character into a monster; their first socket holds the monster
/// (`__IsPolymorphItem`).
const POLYMORPH_MARBLE_VNUMS: std::ops::RangeInclusive<u32> = 70103..=70107;
/// The belt's jewel (`GET_BELT_MATERIAL_VNUM`).
const BELT_MATERIAL_VNUM: u32 = 18900;

/// Breaks a description into lines the way the old client does (`SplitDescription`): words are collected until
/// the line would be longer than `limit`, and a `|` inside a word ends the line there.
pub fn split_description(description: &str, limit: usize) -> Vec<String> {
    let (mut lines, mut words, mut letters) = (Vec::new(), Vec::<&str>::new(), 0);
    for word in description.split_whitespace() {
        if let Some((before, after)) = word.split_once(DESCRIPTION_LINE_BREAK) {
            words.push(before);
            lines.push(words.join(" "));
            (words, letters) = (vec![after], after.chars().count());
        } else {
            letters += word.chars().count();
            // The spaces between the words count too: one per word already on the line.
            if words.len() + letters > limit {
                lines.push(words.join(" "));
                (words, letters) = (vec![word], word.chars().count());
            } else {
                words.push(word);
            }
        }
    }
    if !words.is_empty() {
        lines.push(words.join(" "));
    }
    lines
}

/// The other things of the client's tables a tooltip names: the stone in a socket, the item a sash absorbed or
/// another item lends its look, the monster of a polymorph marble.
pub trait TooltipCatalog {
    fn item(&self, vnum: u32) -> Option<&ItemEntry>;
    fn monster_name(&self, vnum: u32) -> Option<&str>;
}

/// Who looks at the item, and when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooltipViewer {
    pub level: i64,
    /// `None` while the played character is not known; such a viewer can wear nothing.
    pub race: Option<PlayerRace>,
    /// The time, in seconds since 1970 (`app.GetGlobalTimeStamp`); remaining times are counted from it.
    pub now_seconds: i64,
    /// Whether the played character is a game master (`chr.IsGameMaster(0)`: the `AFFECT_YMIR` bit of the main
    /// character); such a viewer sees the item's numbers under the tooltip.
    pub game_master: bool,
}

/// Writes the lines of one item's tooltip.
struct TooltipWriter<'subject> {
    entry: &'subject ItemEntry,
    properties: &'subject ItemProperties,
    viewer: TooltipViewer,
    catalog: &'subject dyn TooltipCatalog,
    texts: &'subject InterfaceTexts,
    /// The class of every line when the viewer cannot wear the item (`bCannotUseItemForceSetDisableColor`).
    forced_class: Option<&'static str>,
    lines: Vec<TooltipLine>,
}

impl<'subject> TooltipWriter<'subject> {
    fn text(&self, key: &str, arguments: &[TextArgument<'_>]) -> String {
        self.texts.format(key, arguments).unwrap_or_else(|| key.to_owned())
    }

    fn line(&mut self, text: String, class: &'static str) {
        self.lines.push(TooltipLine::classed(text, self.forced_class.unwrap_or(class)));
    }

    fn gap(&mut self) {
        self.lines.push(TooltipLine::gap());
    }

    fn socket(&self, index: usize) -> i64 {
        i64::from(self.properties.sockets[index])
    }

    /// `GetChangeTextLineColor`: what helps is positive, what hurts negative.
    fn class_of_amount(amount: i64) -> &'static str {
        match amount {
            1.. => line_class::POSITIVE,
            0 => line_class::NORMAL,
            _ => line_class::NEGATIVE,
        }
    }

    fn is_forbidden(item: &ItemEntry, flag: u32) -> bool {
        item.details.anti_flags & flag != 0
    }

    /// `CanEquip`: whether the viewer can wear the item; true for everything that is not worn as equipment.
    fn viewer_can_wear(entry: &ItemEntry, viewer: TooltipViewer) -> bool {
        if !matches!(u32::from(entry.details.item_type), ITEM_WEAPON | ITEM_ARMOR) {
            return true;
        }
        let Some(race) = viewer.race else { return false };
        let level_reached = entry.details.limits.iter().filter(|limit| u32::from(limit.kind) == LIMIT_LEVEL).all(|limit| viewer.level >= i64::from(limit.value));
        may_race_wear(entry.details.anti_flags, race) && level_reached
    }

    /// `__SetItemTitle`: an item that carries added bonuses has its name in another color, a polymorph marble
    /// is named after its monster.
    fn title(&mut self) {
        let entry = self.entry;
        let name = if entry.name.is_empty() { format!("eşya {}", entry.vnum) } else { entry.name.clone() };
        if POLYMORPH_MARBLE_VNUMS.contains(&entry.vnum) {
            let monster_name = u32::try_from(self.socket(0)).ok().and_then(|vnum| self.catalog.monster_name(vnum)).unwrap_or_default();
            self.line(format!("{monster_name} {name}"), line_class::TITLE);
            return;
        }
        let has_added_bonuses = self.properties.attributes.iter().any(|attribute| attribute.kind != 0);
        self.line(name, if has_added_bonuses { line_class::SPECIAL_TITLE } else { line_class::TITLE });
    }

    /// `AppendDescription`: a gap, then the text broken into lines; nothing for an empty text.
    fn description(&mut self, description: &str, class: &'static str) {
        let lines = split_description(description, DESCRIPTION_LINE_LENGTH);
        if !lines.is_empty() {
            self.gap();
        }
        for line in lines {
            self.line(line, class);
        }
    }

    /// `__AppendLimitInformation`: only the level is shown; a level the character has not reached is disabled.
    fn limits(&mut self) {
        let limits: Vec<ItemTypedValue> = self.entry.details.limits.into_iter().filter(|limit| limit.value > 0).collect();
        if !limits.is_empty() {
            self.gap();
        }
        for limit in limits.into_iter().filter(|limit| u32::from(limit.kind) == LIMIT_LEVEL) {
            let class = if self.viewer.level < i64::from(limit.value) { line_class::DISABLED } else { line_class::NORMAL };
            let text = self.text("TOOLTIP_ITEM_LIMIT_LEVEL", &[TextArgument::Integer(i64::from(limit.value))]);
            self.line(text, class);
        }
    }

    /// `__GetAffectString`: the bonus in words; a bonus the old client has no text for says so.
    fn bonus_text(&self, kind: u8, amount: i64) -> Option<String> {
        if kind == 0 || amount == 0 {
            return None;
        }
        Some(match bonus_text_key(u32::from(kind)) {
            Some(key) => self.text(key, &[TextArgument::Integer(amount)]),
            None => format!("UNKNOWN_TYPE[{kind}] {amount}"),
        })
    }

    /// `__AppendAffectInformation`: the bonuses every item of this kind has. What a sash drains and the mount a
    /// costume calls are told elsewhere.
    /// A row whose bonus is `APPLY_RANDOM` gives nothing by itself (its value is the number of a group of random
    /// bonuses); what was rolled for it follows the own bonuses ([`Self::random_bonuses`]).
    fn own_bonuses(&mut self) {
        for apply in self.entry.details.applies {
            if matches!(u32::from(apply.kind), APPLY_ACCEDRAIN_RATE | APPLY_MOUNT | APPLY_RANDOM) {
                continue;
            }
            if let Some(text) = self.bonus_text(apply.kind, i64::from(apply.value)) {
                self.line(text, Self::class_of_amount(i64::from(apply.value)));
            }
        }
        self.random_bonuses();
    }

    /// `__AppendDefaultItemApplyInformation` (Owsap's apply random system): the base bonuses the server rolled for
    /// this one item, in the order of the table's rows, right before the added bonuses.
    fn random_bonuses(&mut self) {
        for ItemAttribute { kind, value } in self.properties.random_bonuses {
            if let Some(text) = self.bonus_text(kind, i64::from(value)) {
                self.line(text, line_class::RANDOM_BONUS);
            }
        }
    }

    /// `__AppendAttributeInformation`: the bonuses added to this one item; the rare ones stand out. A sash gives
    /// only the share it absorbs (`absorption_percent`; 0 for everything).
    ///
    /// A gap sets them apart from the lines before them, which every item of the kind has (the user's wish,
    /// 2026-12-27; the old client writes the two without one).
    fn added_bonuses(&mut self, absorption_percent: i64) {
        let mut is_first = true;
        for (index, ItemAttribute { kind, value }) in self.properties.attributes.into_iter().enumerate() {
            if value == 0 {
                continue;
            }
            let amount = values::absorbed_share(i64::from(value), absorption_percent);
            let Some(text) = self.bonus_text(kind, amount) else { continue };
            if std::mem::take(&mut is_first) {
                self.gap();
            }
            let class = match (amount > 0, index >= FIRST_RARE_BONUS_INDEX) {
                (true, true) => line_class::RARE_BONUS,
                (true, false) => line_class::BONUS,
                (false, _) => line_class::NEGATIVE,
            };
            self.line(text, class);
        }
    }

    /// `__AppendLookInformation`: the item this one was made to look like.
    fn look(&mut self) {
        let Some(look) = Some(self.properties.look).filter(|look| *look != 0).and_then(|look| self.catalog.item(look)) else { return };
        let wearer_key = if Self::is_forbidden(look, ITEM_ANTIFLAG_MALE) {
            Some("FOR_FEMALE")
        } else if Self::is_forbidden(look, ITEM_ANTIFLAG_FEMALE) {
            Some("FOR_MALE")
        } else {
            None
        };
        let name = wearer_key.map_or_else(|| look.name.clone(), |key| format!("{} ({})", look.name, self.text(key, &[])));
        self.gap();
        let heading = format!("[ {} ]", self.text("CHANGE_LOOK_TITLE", &[]));
        self.line(heading, line_class::LOOK_TITLE);
        self.line(name, line_class::LOOK_NAME);
        self.gap();
    }

    /// `AppendWearableInformation`: the classes that can wear the item, and the sex it is for when it is for one.
    fn wearers(&mut self) {
        let entry = self.entry;
        let class_names: Vec<String> = WEARING_CLASSES.iter().filter(|(_, flag, _)| !Self::is_forbidden(entry, *flag)).map(|(_, _, key)| self.text(key, &[])).collect();
        let sexes: Vec<String> = [(ITEM_ANTIFLAG_MALE, "FOR_FEMALE"), (ITEM_ANTIFLAG_FEMALE, "FOR_MALE")].iter().filter(|(flag, _)| Self::is_forbidden(entry, *flag)).map(|(_, key)| self.text(key, &[])).collect();
        self.gap();
        let heading = self.text("TOOLTIP_ITEM_WEARABLE_JOB", &[]);
        self.line(heading, line_class::NORMAL);
        self.line(class_names.join(" "), line_class::NORMAL);
        for sex in sexes {
            self.line(sex, line_class::NORMAL);
        }
    }

    /// What a sash shows of the item it absorbed: that item's power and bonuses, and its own added bonuses, all
    /// at the share the sash absorbs. A sash that absorbed nothing shows its added bonuses as they are.
    fn sash(&mut self) {
        let absorbed = u32::try_from(self.socket(ACCE_ABSORBED_SOCKET as usize)).ok().filter(|vnum| *vnum != 0).and_then(|vnum| self.catalog.item(vnum));
        let Some(absorbed) = absorbed else {
            self.added_bonuses(0);
            return;
        };
        let absorption_percent = self.socket(ACCE_ABSORPTION_SOCKET as usize);
        match u32::from(absorbed.details.item_type) {
            ITEM_WEAPON => self.attack_powers(absorbed, absorption_percent),
            ITEM_ARMOR => self.defence(absorbed, absorption_percent),
            _ => {}
        }
        for apply in absorbed.details.applies {
            let amount = values::absorbed_share(i64::from(apply.value), absorption_percent);
            if let Some(text) = self.bonus_text(apply.kind, amount) {
                self.line(text, Self::class_of_amount(amount));
            }
        }
        self.added_bonuses(absorption_percent);
    }

    /// The lines after the description; every kind of item shows its own.
    fn kind_lines(&mut self) {
        let entry = self.entry;
        let (item_type, sub_type) = (u32::from(entry.details.item_type), u32::from(entry.details.sub_type));
        match item_type {
            ITEM_WEAPON => {
                self.limits();
                self.gap();
                self.attack_powers(entry, 0);
                self.own_bonuses();
                self.added_bonuses(0);
                self.look();
                self.wearers();
                if sub_type == WEAPON_QUIVER {
                    self.remaining_real_time();
                } else {
                    self.stone_sockets();
                }
            }
            ITEM_ARMOR => {
                self.limits();
                self.defence(entry, 0);
                self.own_bonuses();
                self.added_bonuses(0);
                self.look();
                self.wearers();
                if matches!(sub_type, ARMOR_WRIST | ARMOR_NECK | ARMOR_EAR) {
                    self.jewel_sockets(sockets::accessory_material_vnum(entry.vnum, sub_type));
                } else {
                    self.stone_sockets();
                }
            }
            ITEM_RING | ITEM_BELT => {
                self.limits();
                self.own_bonuses();
                self.added_bonuses(0);
                if item_type == ITEM_BELT {
                    self.jewel_sockets(BELT_MATERIAL_VNUM);
                }
            }
            PET_ITEM_TYPE | ITEM_COSTUME => {
                self.limits();
                self.own_bonuses();
                if item_type == ITEM_COSTUME && sub_type == COSTUME_ACCE {
                    self.sash();
                } else {
                    self.added_bonuses(0);
                }
                self.look();
                self.wearers();
                self.remaining_real_time();
            }
            ITEM_ROD => {
                self.limits();
                self.tool_progress("TOOLTIP_FISHINGROD");
            }
            ITEM_PICK => {
                self.limits();
                self.tool_progress("TOOLTIP_PICK");
            }
            ITEM_LOTTERY => self.lottery_ticket(),
            ITEM_METIN => self.stone_as_item(),
            ITEM_FISH => self.fish_length(),
            ITEM_BLEND => {
                self.limits();
                self.blend_potion();
            }
            ITEM_UNIQUE => self.remaining_time_of_unique_item(),
            ITEM_USE => {
                self.limits();
                self.usable_item();
            }
            ITEM_QUEST => {
                self.remaining_real_time();
            }
            ITEM_DS => {
                self.dragon_soul_stone();
                self.added_bonuses(0);
            }
            SHINING_ITEM_TYPE => {
                self.added_bonuses(0);
                self.look();
            }
            _ => self.limits(),
        }
    }

    fn write(mut self) -> Vec<TooltipLine> {
        let (description, summary) = (self.entry.description.clone(), self.entry.summary.clone());
        self.title();
        self.description(&description, line_class::DESCRIPTION);
        self.description(&summary, line_class::CONDITION);
        self.kind_lines();
        self.time_limits();
        self.game_master_lines();
        self.lines
    }

    /// `AdditionalTips`: a game master sees the item's vnum, type and sub type, and the values of its sockets.
    /// The old client writes the socket line whenever it has the item's sockets, which it has for every item in
    /// hand, so the line is there even when every socket is 0. Its gaps are 5 and 3 points high; here both are the
    /// theme's gap. The old client's item split hint before these lines is not ported (see the module comment).
    fn game_master_lines(&mut self) {
        if !self.viewer.game_master {
            return;
        }
        let (vnum, item_type, sub_type) = (self.entry.vnum, self.entry.details.item_type, self.entry.details.sub_type);
        self.gap();
        self.line(format!("VNUM: {vnum}"), line_class::GAME_MASTER_VNUM);
        self.gap();
        self.line(format!("TYPE: {item_type} SUBTYPE {sub_type}"), line_class::GAME_MASTER_KIND);
        self.gap();
        let sockets: Vec<String> = self.properties.sockets.iter().map(i32::to_string).collect();
        self.line(format!("SOCKET: {}", sockets.join(",")), line_class::GAME_MASTER_SOCKETS);
    }
}

/// The tooltip of the item `entry` with the `properties` of the one in hand, as `viewer` sees it.
pub fn item_tooltip_lines(entry: &ItemEntry, properties: &ItemProperties, viewer: TooltipViewer, catalog: &dyn TooltipCatalog, texts: &InterfaceTexts) -> Vec<TooltipLine> {
    let forced_class = (!TooltipWriter::viewer_can_wear(entry, viewer)).then_some(line_class::DISABLED);
    TooltipWriter { entry, properties, viewer, catalog, texts, forced_class, lines: Vec::new() }.write()
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/item_tooltip.rs"]
mod tests;
