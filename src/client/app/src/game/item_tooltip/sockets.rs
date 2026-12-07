//! The sockets of an item and what is set into them (`__AppendMetinSlotInfo`, `__AppendAccessoryMetinSlotInfo`).
//!
//! A socket is one tooltip entry: the stone's picture, its name as the headline and what it gives as details. A
//! socket's number says what it holds: 0 nothing (no socket), 1 an empty socket, 2 an empty socket for the better
//! stones, anything else the vnum of the stone in it.

use hyunasf_assets::formats::character::item_catalog::ItemEntry;
use hyunasf_protocol::generated::constants::{ARMOR_EAR, ARMOR_NECK, ARMOR_WRIST, ITEM_APPLY_MAX_NUM, ITEM_STONES_MAX_NUM, METIN_GOLD, METIN_NORMAL, USE_PUT_INTO_ACCESSORY_SOCKET, USE_PUT_INTO_BELT_SOCKET, USE_PUT_INTO_RING_SOCKET};
use hyunasf_ui::TooltipLine;

use super::{TooltipWriter, line_class};

/// `player.METIN_SOCKET_TYPE_SILVER` / `GOLD`: an empty socket.
const EMPTY_SOCKET: i64 = 1;
const EMPTY_GOLD_SOCKET: i64 = 2;
/// What is left of a stone that broke while it was set (`constInfo.ERROR_METIN_STONE`); it gives nothing.
const BROKEN_STONE_VNUM: u32 = 28960;
/// How many jewels an accessory holds at most.
const ACCESSORY_SOCKET_COUNT: i64 = 3;
/// The sockets of an accessory: how many jewels are set, how many places it has, how long the last jewel lasts.
const ACCESSORY_SET_COUNT_SOCKET: usize = 0;
const ACCESSORY_PLACE_COUNT_SOCKET: usize = 1;
const ACCESSORY_REST_TIME_SOCKET: usize = 2;
/// How much of an accessory's bonus its jewels add, in percent, and the least they add: with one, two and three
/// jewels set.
const JEWEL_BONUS_STEPS: [(i64, i64); 3] = [(10, 1), (20, 2), (40, 3)];
const BONUS_COUNT: usize = ITEM_APPLY_MAX_NUM as usize;

/// The jewels of the accessories, in the order of the accessories' vnums (`ACCESSORY_MATERIAL_LIST`).
const ACCESSORY_MATERIAL_VNUMS: [u32; 17] = [50623, 50624, 50625, 50626, 50627, 50628, 50629, 50630, 50631, 50632, 50633, 50634, 50635, 50636, 50637, 50638, 50639];
/// Accessories that do not follow that order: (jewel, bracelet, necklace, earring), the accessories by the vnum
/// of their unrefined form (`JewelAccessoryInfos`).
const JEWELS_OF_LATER_ACCESSORIES: [(u32, u32, u32, u32); 6] = [(50634, 14420, 16220, 17220), (50635, 14500, 16500, 17500), (50636, 14520, 16520, 17520), (50637, 14540, 16540, 17540), (50638, 14560, 16560, 17560), (50639, 14570, 16570, 17570)];
/// A necklace that takes the third jewel though its vnum says otherwise.
const NECKLACE_WITH_THIRD_JEWEL_VNUMS: std::ops::RangeInclusive<u32> = 16210..=16219;
const THIRD_JEWEL_VNUM: u32 = 50625;
/// Where the vnums of the accessories begin, and how they are spaced.
const BRACELET_VNUM_BASE: i64 = 14000;
const NECKLACE_VNUM_BASE: i64 = 16000;
const EARRING_VNUM_BASE: i64 = 17000;
const ACCESSORY_VNUM_SPACING: i64 = 20;
const LATER_ACCESSORY_VNUM_SHIFT: i64 = 170;
/// Refine levels share the vnum's last digit.
const REFINE_LEVELS_PER_ITEM: u32 = 10;

/// `constInfo.GET_ACCESSORY_MATERIAL_VNUM`: the jewel that is set into the accessory `vnum` (a bracelet, necklace
/// or earring, by `sub_type`); 0 when the client knows none.
pub(super) fn accessory_material_vnum(vnum: u32, sub_type: u32) -> u32 {
    let unrefined_vnum = vnum / REFINE_LEVELS_PER_ITEM * REFINE_LEVELS_PER_ITEM;
    let later_jewel = JEWELS_OF_LATER_ACCESSORIES.iter().find(|(_, bracelet, necklace, earring)| match sub_type {
        ARMOR_WRIST => *bracelet == unrefined_vnum,
        ARMOR_NECK => *necklace == unrefined_vnum,
        ARMOR_EAR => *earring == unrefined_vnum,
        _ => false,
    });
    if let Some((jewel, ..)) = later_jewel {
        return *jewel;
    }
    if NECKLACE_WITH_THIRD_JEWEL_VNUMS.contains(&vnum) {
        return THIRD_JEWEL_VNUM;
    }
    let number = i64::from(vnum)
        - match sub_type {
            ARMOR_WRIST => BRACELET_VNUM_BASE,
            ARMOR_NECK => NECKLACE_VNUM_BASE,
            ARMOR_EAR => EARRING_VNUM_BASE,
            _ => 0,
        };
    let jewel_at = |position: i64| usize::try_from(position).ok().and_then(|position| ACCESSORY_MATERIAL_VNUMS.get(position)).copied();
    jewel_at(number.div_euclid(ACCESSORY_VNUM_SPACING)).or_else(|| jewel_at((number - LATER_ACCESSORY_VNUM_SHIFT).div_euclid(ACCESSORY_VNUM_SPACING))).unwrap_or(0)
}

/// What a socket holds.
#[derive(Clone, Copy)]
struct SocketContent<'catalog> {
    /// [`line_class::SOCKET`] or [`line_class::GOLD_SOCKET`].
    class: &'static str,
    /// `None` for an empty socket.
    stone: Option<&'catalog ItemEntry>,
}

impl<'subject> TooltipWriter<'subject> {
    /// `GetMetinSocketType` and `GetMetinItemIndex`: what the socket number `content` stands for; `None` when it
    /// is no socket, or holds something that cannot be in one.
    fn socket_content(&self, content: i64) -> Option<SocketContent<'subject>> {
        match content {
            0 => None,
            EMPTY_SOCKET => Some(SocketContent { class: line_class::SOCKET, stone: None }),
            EMPTY_GOLD_SOCKET => Some(SocketContent { class: line_class::GOLD_SOCKET, stone: None }),
            vnum => {
                let stone = self.catalog.item(u32::try_from(vnum).ok()?)?;
                // The old client looks at the sub type alone, whatever the item is.
                let class = match u32::from(stone.details.sub_type) {
                    METIN_NORMAL | USE_PUT_INTO_ACCESSORY_SOCKET | USE_PUT_INTO_RING_SOCKET | USE_PUT_INTO_BELT_SOCKET => line_class::SOCKET,
                    METIN_GOLD => line_class::GOLD_SOCKET,
                    _ => return None,
                };
                Some(SocketContent { class, stone: Some(stone) })
            }
        }
    }

    /// `__AppendMetinSlotInfo_AppendMetinSocketData`: one socket. A stone tells its own bonuses unless
    /// `bonus_texts` says what it gives in this item (a jewel's share of the accessory's bonuses);
    /// `rest_seconds` is how long the stone still lasts, 0 for ever.
    fn socket_entry(&mut self, content: SocketContent<'_>, bonus_texts: [Option<String>; BONUS_COUNT], rest_seconds: i64) {
        self.gap();
        let Some(stone) = content.stone else {
            let text = self.text("TOOLTIP_SOCKET_EMPTY", &[]);
            self.lines.push(TooltipLine::entry(text, content.class, None, Vec::new()));
            return;
        };
        let is_broken = stone.vnum == BROKEN_STONE_VNUM;
        let mut details = Vec::new();
        for (index, given_text) in bonus_texts.into_iter().enumerate() {
            let own_text = || (!is_broken).then(|| self.bonus_text(stone.details.applies[index].kind, i64::from(stone.details.applies[index].value))).flatten();
            let no_effect_text = || (is_broken && index == 0).then(|| self.text("TOOLTIP_APPLY_NOAFFECT", &[]));
            if let Some(text) = given_text.or_else(own_text).or_else(no_effect_text) {
                details.push(TooltipLine::classed(text, line_class::POSITIVE));
            }
        }
        if rest_seconds != 0 {
            details.push(TooltipLine::classed(format!("{} : {}", self.text("LEFT_TIME", &[]), self.duration_text(rest_seconds)), line_class::POSITIVE));
        }
        self.lines.push(TooltipLine::entry(stone.name.clone(), content.class, stone.icon_path.clone(), details));
    }

    /// `__AppendMetinSlotInfo`: the sockets of a weapon or an armor; nothing while no stone is set.
    pub(super) fn stone_sockets(&mut self) {
        let contents: Vec<Option<SocketContent<'subject>>> = (0..ITEM_STONES_MAX_NUM as usize).map(|index| self.socket_content(self.socket(index))).collect();
        if !contents.iter().flatten().any(|content| content.stone.is_some()) {
            return;
        }
        for content in contents.into_iter().flatten() {
            self.socket_entry(content, [const { None }; BONUS_COUNT], 0);
        }
    }

    /// `__AppendAccessoryMetinSlotInfo`: the places of an accessory or a belt, the set jewels first. Every jewel
    /// adds a share of each of the item's own bonuses, the later ones more.
    pub(super) fn jewel_sockets(&mut self, material_vnum: u32) {
        let place_count = self.socket(ACCESSORY_PLACE_COUNT_SOCKET).clamp(0, ACCESSORY_SOCKET_COUNT);
        let set_count = self.socket(ACCESSORY_SET_COUNT_SOCKET).clamp(0, ACCESSORY_SOCKET_COUNT);
        let rest_seconds = self.socket(ACCESSORY_REST_TIME_SOCKET);
        let applies = self.entry.details.applies;
        // What the item's bonus `value` has grown by with `jewel_count` jewels set.
        let grown = |value: i64, jewel_count: usize| jewel_count.checked_sub(1).map_or(0, |step| (value * JEWEL_BONUS_STEPS[step].0).div_euclid(100).max(JEWEL_BONUS_STEPS[step].1));
        for position in 0..set_count.max(place_count) {
            let is_set = position < set_count;
            let content = if is_set { self.socket_content(i64::from(material_vnum)) } else { self.socket_content(EMPTY_SOCKET) };
            let Some(content) = content else { continue };
            let jewel_count = position as usize + 1;
            let bonus_texts = std::array::from_fn(|index| self.bonus_text(applies[index].kind, grown(i64::from(applies[index].value), jewel_count) - grown(i64::from(applies[index].value), jewel_count - 1)));
            self.socket_entry(content, bonus_texts, if set_count == position + 1 { rest_seconds } else { 0 });
        }
    }
}
