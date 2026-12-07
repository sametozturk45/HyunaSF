//! The lines that tell what an item is worth by its numbers: attack and defence, what a potion gives, how far
//! a tool has come, a stone's bonuses, a dragon soul stone's grade.

use hyunasf_assets::formats::character::item_catalog::ItemEntry;
use hyunasf_assets::formats::interface_texts::TextArgument;
use hyunasf_client::events::ItemProperties;
use hyunasf_protocol::generated::constants::{
    APPLY_ATT_SPEED, APPLY_MOV_SPEED, USE_ABILITY_UP, USE_POTION, USE_POTION_NODELAY, USE_SPECIAL, USE_TIME_CHARGE_FIX, USE_TIME_CHARGE_PER, WEAPON_FAN, WEARABLE_ARROW, WEARABLE_BODY, WEARABLE_EAR, WEARABLE_FOOTS, WEARABLE_HEAD, WEARABLE_NECK, WEARABLE_SHIELD,
    WEARABLE_UNIQUE, WEARABLE_WEAPON, WEARABLE_WRIST,
};

use super::{TooltipWriter, line_class};

/// Where a weapon's and an armor's numbers are among the item's values (`item.GetValue(n)`).
const MAGIC_ATTACK_VALUE_INDICES: (usize, usize) = (1, 2);
const ATTACK_VALUE_INDICES: (usize, usize) = (3, 4);
const ADDED_POWER_VALUE_INDEX: usize = 5;
const MAGIC_DEFENCE_VALUE_INDEX: usize = 0;
const DEFENCE_VALUE_INDEX: usize = 1;
/// A tool's level is a tenth of its first value; its last experience point is its third value.
const TOOL_LEVEL_VALUE_INDEX: usize = 0;
const TOOL_LEVEL_DIVISOR: i64 = 10;
const TOOL_GOAL_VALUE_INDEX: usize = 2;
/// The value that says a timed item counts real time (`1 == item.GetValue(2)`), and what a time charger loads.
pub(super) const REAL_TIME_VALUE_INDEX: usize = 2;
const TIME_CHARGE_VALUE_INDEX: usize = 0;
const TIME_CHARGE_SOCKET_INDEX: usize = 2;
/// What can be worn where, as a stone's tooltip names the places (`WEAR_NAMES`).
const WEAR_PLACES: [(u32, &str); 10] = [
    (WEARABLE_BODY, "TOOLTIP_ARMOR"),
    (WEARABLE_HEAD, "TOOLTIP_HELMET"),
    (WEARABLE_FOOTS, "TOOLTIP_SHOES"),
    (WEARABLE_WRIST, "TOOLTIP_WRISTLET"),
    (WEARABLE_WEAPON, "TOOLTIP_WEAPON"),
    (WEARABLE_NECK, "TOOLTIP_NECK"),
    (WEARABLE_EAR, "TOOLTIP_EAR"),
    (WEARABLE_UNIQUE, "TOOLTIP_UNIQUE"),
    (WEARABLE_SHIELD, "TOOLTIP_SHIELD"),
    (WEARABLE_ARROW, "TOOLTIP_ARROW"),
];
/// Items that can be used a number of times; their first socket counts the uses: (vnum, uses).
const COUNTED_USE_ITEMS: [(u32, i64); 3] = [(27989, 6), (76006, 6), (50004, 10)];
/// The potions that refill by themselves (`IS_AUTO_POTION`).
const AUTO_POTION_VNUMS: [std::ops::RangeInclusive<u32>; 6] = [72723..=72726, 76021..=76022, 79012..=79012, 72727..=72730, 76004..=76005, 79013..=79013];
/// The grades of a dragon soul stone, by the hundreds digit of its vnum.
const DRAGON_SOUL_GRADE_KEYS: [&str; 5] = ["DRAGON_SOUL_STEP_LEVEL1", "DRAGON_SOUL_STEP_LEVEL2", "DRAGON_SOUL_STEP_LEVEL3", "DRAGON_SOUL_STEP_LEVEL4", "DRAGON_SOUL_STEP_LEVEL5"];

/// `CalcAcceValue`: what a sash that absorbs `absorption_percent` gives of `value`: rounded to the
/// nearest whole (a half upwards), and at least 1 of anything positive. A percent of zero means the value is not absorbed but the item's own.
pub(super) fn absorbed_share(value: i64, absorption_percent: i64) -> i64 {
    if absorption_percent == 0 || value == 0 {
        return value;
    }
    let share = (value * absorption_percent) as f64 / 100.0 - 0.5;
    let rounded = if share > 0.0 { share.trunc() as i64 + 1 } else { share.trunc() as i64 };
    if rounded <= 0 && value > 0 { 1 } else { rounded }
}

/// Whether the item `vnum` with these properties is working right now: a potion that refills by itself keeps
/// that in its first socket.
pub fn is_switched_on(vnum: u32, properties: &ItemProperties) -> bool {
    AUTO_POTION_VNUMS.iter().any(|vnums| vnums.contains(&vnum)) && properties.sockets[0] != 0
}

fn value_of(item: &ItemEntry, index: usize) -> i64 {
    i64::from(item.details.values[index])
}

impl TooltipWriter<'_> {
    pub(super) fn value(&self, index: usize) -> i64 {
        value_of(self.entry, index)
    }

    /// A range of power, or one number when the weapon always hits the same; `needs_power` leaves out a weapon
    /// that has none of this power.
    fn power_range(&mut self, item: &ItemEntry, indices: (usize, usize), range_key: &str, single_key: &str, absorption_percent: i64, needs_power: bool) {
        let share = |index: usize| absorbed_share(value_of(item, index), absorption_percent);
        let (minimum, maximum, added) = (share(indices.0), share(indices.1), share(ADDED_POWER_VALUE_INDEX));
        if needs_power && minimum <= 0 && maximum <= 0 {
            return;
        }
        let text = if maximum > minimum { self.text(range_key, &[TextArgument::Integer(minimum + added), TextArgument::Integer(maximum + added)]) } else { self.text(single_key, &[TextArgument::Integer(minimum + added)]) };
        self.line(text, line_class::POSITIVE);
    }

    /// `__AppendAttackPowerInfo` and `__AppendMagicAttackInfo` of the weapon `item`; a fan is a magic weapon
    /// first.
    pub(super) fn attack_powers(&mut self, item: &ItemEntry, absorption_percent: i64) {
        let attack = |writer: &mut Self| writer.power_range(item, ATTACK_VALUE_INDICES, "TOOLTIP_ITEM_ATT_POWER", "TOOLTIP_ITEM_ATT_POWER_ONE_ARG", absorption_percent, false);
        let magic_attack = |writer: &mut Self| writer.power_range(item, MAGIC_ATTACK_VALUE_INDICES, "TOOLTIP_ITEM_MAGIC_ATT_POWER", "TOOLTIP_ITEM_MAGIC_ATT_POWER_ONE_ARG", absorption_percent, true);
        if u32::from(item.details.sub_type) == WEAPON_FAN {
            magic_attack(self);
            attack(self);
        } else {
            attack(self);
            magic_attack(self);
        }
    }

    /// The defence of the armor `item` (its refine bonus counts twice) and its magic defence; nothing for values
    /// of zero.
    pub(super) fn defence(&mut self, item: &ItemEntry, absorption_percent: i64) {
        let defence = absorbed_share(value_of(item, DEFENCE_VALUE_INDEX), absorption_percent);
        let added = absorbed_share(value_of(item, ADDED_POWER_VALUE_INDEX) * 2, absorption_percent);
        if defence > 0 {
            self.gap();
            let text = self.text("TOOLTIP_ITEM_DEF_GRADE", &[TextArgument::Integer(defence + added)]);
            self.line(text, Self::class_of_amount(defence));
        }
        let magic_defence = absorbed_share(value_of(item, MAGIC_DEFENCE_VALUE_INDEX), absorption_percent);
        if magic_defence > 0 {
            let text = self.text("TOOLTIP_ITEM_MAGIC_DEF_POWER", &[TextArgument::Integer(magic_defence)]);
            self.line(text, Self::class_of_amount(magic_defence));
        }
    }

    /// `__AppendRodInformation` / `__AppendPickInformation`: the tool's level and points, and where to take it
    /// when it has all its points. `key_prefix` is `TOOLTIP_FISHINGROD` or `TOOLTIP_PICK`.
    pub(super) fn tool_progress(&mut self, key_prefix: &str) {
        let (level, points, goal) = (self.value(TOOL_LEVEL_VALUE_INDEX) / TOOL_LEVEL_DIVISOR, self.socket(0), self.value(TOOL_GOAL_VALUE_INDEX));
        self.gap();
        let level_text = self.text(&format!("{key_prefix}_LEVEL"), &[TextArgument::Integer(level)]);
        self.line(level_text, line_class::NORMAL);
        let points_text = self.text(&format!("{key_prefix}_EXP"), &[TextArgument::Integer(points), TextArgument::Integer(goal)]);
        self.line(points_text, line_class::NORMAL);
        if points == goal {
            self.gap();
            for step in 1..=3 {
                let advice = self.text(&format!("{key_prefix}_UPGRADE{step}"), &[]);
                self.line(advice, line_class::NORMAL);
            }
        }
    }

    pub(super) fn lottery_ticket(&mut self) {
        let (ticket_number, step_number) = (self.socket(0), self.socket(1));
        self.gap();
        let step_text = self.text("TOOLTIP_LOTTERY_STEP_NUMBER", &[TextArgument::Integer(step_number)]);
        self.line(step_text, line_class::NORMAL);
        let ticket_text = self.text("TOOLTIP_LOTTO_NUMBER", &[TextArgument::Integer(ticket_number)]);
        self.line(ticket_text, line_class::NORMAL);
    }

    /// `AppendMetinInformation` and `AppendMetinWearInformation`: what a stone gives, and into what it can be
    /// set.
    pub(super) fn stone_as_item(&mut self) {
        for apply in self.entry.details.applies {
            if let Some(text) = self.bonus_text(apply.kind, i64::from(apply.value)) {
                self.gap();
                self.line(text, Self::class_of_amount(i64::from(apply.value)));
            }
        }
        self.gap();
        let heading = self.text("TOOLTIP_SOCKET_REFINABLE_ITEM", &[]);
        self.line(heading, line_class::NORMAL);
        let wear_flags = self.entry.details.wear_flags;
        let places: Vec<String> = WEAR_PLACES.iter().filter(|(flag, _)| wear_flags & flag != 0).map(|(_, key)| self.text(key, &[])).collect();
        self.line(places.join("  "), line_class::NORMAL);
    }

    /// `__AppendFishInfo`: the fish's length; the first socket holds it in hundredths of a centimetre.
    pub(super) fn fish_length(&mut self) {
        let length = self.socket(0);
        if length > 0 {
            self.gap();
            let text = self.text("TOOLTIP_FISH_LEN", &[TextArgument::Decimal(length as f64 / 100.0)]);
            self.line(text, line_class::NORMAL);
        }
    }

    /// A blended potion: its sockets hold the bonus, its amount and how long it lasts.
    pub(super) fn blend_potion(&mut self) {
        let (kind, amount, seconds) = (self.socket(0), self.socket(1), self.socket(2));
        self.gap();
        if let Some(text) = u8::try_from(kind).ok().and_then(|kind| self.bonus_text(kind, amount)) {
            self.line(text, line_class::NORMAL);
        }
        let duration = if seconds > 0 { self.potion_duration_text(seconds) } else { self.text("BLEND_POTION_NO_TIME", &[]) };
        self.line(duration, line_class::NORMAL);
    }

    /// `__AppendPotionInformation`: what a potion heals.
    fn potion(&mut self) {
        self.gap();
        let amounts = [("TOOLTIP_POTION_PLUS_HP_POINT", self.value(0)), ("TOOLTIP_POTION_PLUS_SP_POINT", self.value(1))];
        let percents = [("TOOLTIP_POTION_PLUS_HP_PERCENT", self.value(3)), ("TOOLTIP_POTION_PLUS_SP_PERCENT", self.value(4))];
        let cures = self.value(2) != 0;
        let healing = |writer: &mut Self, lines: [(&str, i64); 2]| {
            for (key, amount) in lines.into_iter().filter(|(_, amount)| *amount > 0) {
                let text = writer.text(key, &[TextArgument::Integer(amount)]);
                writer.line(text, Self::class_of_amount(amount));
            }
        };
        healing(self, amounts);
        if cures {
            let text = self.text("TOOLTIP_POTION_CURE", &[]);
            self.line(text, line_class::NORMAL);
        }
        healing(self, percents);
    }

    /// `__AppendAbilityPotionInformation`: the speed a potion gives, and for how long.
    fn ability_potion(&mut self) {
        let (ability, seconds, amount) = (self.value(0), self.value(1), self.value(2));
        self.gap();
        let key = match u32::try_from(ability) {
            Ok(APPLY_ATT_SPEED) => Some("TOOLTIP_POTION_PLUS_ATTACK_SPEED"),
            Ok(APPLY_MOV_SPEED) => Some("TOOLTIP_POTION_PLUS_MOVING_SPEED"),
            _ => None,
        };
        if let Some(key) = key {
            let text = self.text(key, &[TextArgument::Integer(amount)]);
            self.line(text, Self::class_of_amount(amount));
        }
        if seconds > 0 {
            let duration = self.potion_duration_text(seconds);
            self.line(duration, line_class::NORMAL);
        }
    }

    /// A potion that refills by itself: whether it is switched on, and how much is left of it.
    fn auto_potion(&mut self) {
        let (is_active, used, total) = (self.socket(0) != 0, self.socket(1) as f64, self.socket(2));
        let total = if total == 0 { 1.0 } else { total as f64 };
        self.gap();
        if is_active {
            let text = format!("({})", self.text("TOOLTIP_AUTO_POTION_USING", &[]));
            self.line(text, line_class::BONUS);
            self.gap();
        }
        let rest = self.text("TOOLTIP_AUTO_POTION_REST", &[TextArgument::Decimal(100.0 - used / total * 100.0)]);
        self.line(rest, line_class::POSITIVE);
    }

    /// What a time charger loads: the amount in its socket, or the one of its kind.
    fn time_charge(&mut self, key: &str) {
        let loaded = Some(self.socket(TIME_CHARGE_SOCKET_INDEX)).filter(|loaded| *loaded != 0).unwrap_or_else(|| self.value(TIME_CHARGE_VALUE_INDEX));
        let text = self.text(key, &[TextArgument::Integer(loaded)]);
        self.line(text, line_class::NORMAL);
        self.remaining_real_time();
    }

    /// The lines of an item that is used up (`ITEM_TYPE_USE`).
    pub(super) fn usable_item(&mut self) {
        let (vnum, sub_type) = (self.entry.vnum, u32::from(self.entry.details.sub_type));
        match sub_type {
            USE_POTION | USE_POTION_NODELAY => self.potion(),
            USE_ABILITY_UP => self.ability_potion(),
            _ => {}
        }
        if let Some((_, uses)) = COUNTED_USE_ITEMS.iter().find(|(counted_vnum, _)| *counted_vnum == vnum) {
            self.gap();
            let text = self.text("TOOLTIP_REST_USABLE_COUNT", &[TextArgument::Integer(uses - self.socket(0))]);
            self.line(text, line_class::NORMAL);
        } else if AUTO_POTION_VNUMS.iter().any(|vnums| vnums.contains(&vnum)) {
            self.auto_potion();
        }
        match sub_type {
            USE_SPECIAL => self.remaining_time_of_special_item(),
            USE_TIME_CHARGE_PER => self.time_charge("TOOLTIP_TIME_CHARGER_PER"),
            USE_TIME_CHARGE_FIX => self.time_charge("TOOLTIP_TIME_CHARGER_FIX"),
            _ => {}
        }
    }

    /// `__DragonSoulInfoString`: grade and strength, read from the stone's vnum.
    pub(super) fn dragon_soul_stone(&mut self) {
        let (grade, strength) = ((self.entry.vnum / 100 % 10) as usize, self.entry.vnum / 10 % 10);
        if let Some(grade_key) = DRAGON_SOUL_GRADE_KEYS.get(grade) {
            let text = format!("{} {}", self.text(grade_key, &[]), self.text("DRAGON_SOUL_STRENGTH", &[TextArgument::Integer(i64::from(strength))]));
            self.line(text, line_class::NORMAL);
        }
    }
}
