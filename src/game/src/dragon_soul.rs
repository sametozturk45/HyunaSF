//! Dragon soul stones: the rules of the alchemy (original `DragonSoul.cpp`, `DSManager`, and the time functions of
//! `item.cpp`). Pure: no inventory, no packets, no clock. What a character does with its stones is in
//! [`crate::dragon_soul_actions`], the numbers come from [`crate::dragon_soul_table`].
//!
//! The vnum of a stone says everything about it: `type (11 .. 16) * 10000 + class * 1000 + purity * 100 + level * 10`.

use hyunasf_protocol::generated::client_to_game::DragonSoulRefine as ClientDragonSoulRefine;
use hyunasf_protocol::generated::constants::*;
use hyunasf_protocol::generated::game_to_client::DragonSoulRefine as ServerDragonSoulRefine;
use hyunasf_protocol::generated::headers::game_to_client;
use hyunasf_protocol::generated::tables::{ItemPos, ItemTable, PlayerItem, PlayerItemAttribute};
use hyunasf_protocol::wire::WireCodec;

use crate::dragon_soul_table::{BONUSES_PER_KIND, DragonSoulTable, GRADE_COUNT, StoneBonus, StoneRules};
use crate::inventory::{self, Slot, WINDOW_INVENTORY};

/// Affects of the alchemy (original `AFFECT_DRAGON_SOUL_QUALIFIED`, `_DECK_0`, `_DECK_1`). The client knows which deck
/// runs from these and from nothing else.
pub const AFFECT_QUALIFIED: u32 = 540;
pub const DECK_AFFECTS: [u32; DECK_COUNT] = [541, 542];
/// Two sets of six stones, one per type, can be worn; one set works at a time.
pub const DECK_COUNT: usize = DRAGON_SOUL_DECK_MAX_NUM as usize;
pub const STONES_PER_DECK: u16 = DS_SLOT_MAX as u16;
/// The first wear cell of the stones (original `WEAR_MAX_NUM`; the client's cell 1112).
pub const FIRST_WEAR_CELL: u16 = DRAGON_SOUL_EQUIP_SLOT_START as u16 - inventory::INVENTORY_CELL_COUNT;
/// Cells one type and class of stone has in the stone inventory.
const BOX_SIZE: u16 = DRAGON_SOUL_BOX_SIZE as u16;
/// The socket with the seconds a stone still works (original `ITEM_SOCKET_REMAIN_SEC`), and the one that says it works
/// right now.
pub const SOCKET_REMAINING_SECONDS: usize = 0;
pub const SOCKET_ACTIVE: usize = ITEM_SOCKET_DRAGON_SOUL_ACTIVE_IDX as usize;
/// The socket of a dragon heart with its charge in percent.
pub const SOCKET_CHARGE: usize = ITEM_SOCKET_CHARGING_AMOUNT_IDX as usize;
/// The item a stone's remaining time is drained into (original `DRAGON_HEART_VNUM`).
pub const DRAGON_HEART_VNUM: u32 = 100_000;
/// The last grain taken off before a bonus is rounded up (original `ceil(value * weight - 0.01)`).
const ROUNDING_SLACK: f32 = 0.01;

/// "The item cannot be moved while the refine window is open."
pub const REFINE_WINDOW_OPEN_LINE: &str = "[LS;1069]";
/// "You already wear such a dragon stone."
pub const DECK_CELL_TAKEN_LINE: &str = "[LS;1092]";
pub const TAKEN_OUT_LINE: &str = "[LS;1068]";
pub const NO_ROOM_LINE: &str = "[LS;1130]";
/// Draining a stone into a dragon heart: a worn stone is refused, and the two outcomes.
pub const WORN_STONE_NOT_DRAINED_LINE: &str = "[LS;1091]";
pub const DRAINED_LINE: &str = "[LS;1072]";
pub const DRAIN_FAILED_LINE: &str = "[LS;1073]";
/// "This dragon stone cannot be charged again." The original says it in Korean only; this is the line the client has
/// for it (as for the success: `[LS;1093;seconds]`).
pub const NOT_CHARGED_LINE: &str = "[LS;1066]";
// The change scroll: the original's lines are plain Spanish texts, these are the ones the client has for them.
/// "There is no bonus you could change."
pub const NOTHING_TO_CHANGE_LINE: &str = "[LS;397]";
/// "The bonus of your dragon stone was changed."
pub const CHANGED_LINE: &str = "[LS;1420]";
/// "Take the worn dragon stone off before you use this item."
pub const TAKE_IT_OFF_FIRST_LINE: &str = "[LS;1404]";

const NOT_ENOUGH_MONEY_LINE: &str = "[LS;67]";

/// What the vnum of a stone says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoneIdentity {
    pub kind: u8,
    /// The class (original grade), the purity within it (step) and the level within that (strength).
    pub grade: u8,
    pub step: u8,
    pub strength: u8,
}

impl StoneIdentity {
    /// Original `GetDragonSoulInfo`; only meaningful for a stone.
    pub fn of_vnum(vnum: u32) -> Self {
        let digit = |divisor: u32| (vnum / divisor % 10) as u8;
        Self { kind: u8::try_from(vnum / 10_000).unwrap_or(0), grade: digit(1000), step: digit(100), strength: digit(10) }
    }

    /// Original `MakeDragonSoulVnum`.
    pub fn vnum(self) -> u32 {
        u32::from(self.kind) * 10_000 + u32::from(self.grade) * 1000 + u32::from(self.step) * 100 + u32::from(self.strength) * 10
    }
}

pub fn is_stone(proto: &ItemTable) -> bool {
    u32::from(proto.kind) == ITEM_DS
}

/// The cells of the stone inventory a stone may lie in: the box of its type and class (original `GetBasePosition`).
/// `None` for an item that is no stone, or one of a class or type there is no box for.
pub fn box_cells(proto: &ItemTable, vnum: u32) -> Option<std::ops::Range<u16>> {
    let grade = usize::from(StoneIdentity::of_vnum(vnum).grade);
    if !is_stone(proto) || grade >= GRADE_COUNT || u16::from(proto.sub_type) >= STONES_PER_DECK {
        return None;
    }
    let first = (u16::from(proto.sub_type) * GRADE_COUNT as u16 + grade as u16) * BOX_SIZE;
    Some(first..first + BOX_SIZE)
}

/// The wear cell of a stone of this item sub type in a deck.
pub fn wear_cell(deck: usize, sub_type: u8) -> u16 {
    FIRST_WEAR_CELL + deck as u16 * STONES_PER_DECK + u16::from(sub_type)
}

/// The wear cells of a deck.
pub fn deck_cells(deck: usize) -> std::ops::Range<u16> {
    wear_cell(deck, 0)..wear_cell(deck + 1, 0)
}

/// The deck a wear cell belongs to; `None` for the cells of ordinary equipment.
pub fn deck_of_wear_cell(cell: u16) -> Option<usize> {
    (0..DECK_COUNT).find(|deck| deck_cells(*deck).contains(&cell))
}

/// The seconds a full stone works (original `CItem::GetDuration`: a real time limit first, then the wearing time);
/// `None` for a stone without a limit.
pub fn duration(proto: &ItemTable) -> Option<i32> {
    [LIMIT_REAL_TIME, LIMIT_TIMER_BASED_ON_WEAR].into_iter().find_map(|wanted| proto.limits.iter().find(|limit| u32::from(limit.kind) == wanted)).map(|limit| limit.value).filter(|seconds| *seconds > 0)
}

/// Whether the stone loses its time by being worn (a stone without that limit works forever).
pub fn wears_down(proto: &ItemTable) -> bool {
    proto.limits.iter().any(|limit| u32::from(limit.kind) == LIMIT_TIMER_BASED_ON_WEAR)
}

pub fn has_time_left(item: &PlayerItem, proto: &ItemTable) -> bool {
    !wears_down(proto) || item.sockets[SOCKET_REMAINING_SECONDS] > 0
}

pub fn is_active(item: &PlayerItem) -> bool {
    item.sockets[SOCKET_ACTIVE] != 0
}

/// Original `DragonSoulItemInitialize`: a stone that was just made gets its bonuses and its full time.
pub fn initialize(item: &mut PlayerItem, proto: &ItemTable, table: &DragonSoulTable, random: &mut fastrand::Rng) {
    item.sockets[SOCKET_REMAINING_SECONDS] = duration(proto).unwrap_or(0);
    let identity = StoneIdentity::of_vnum(item.vnum);
    let Some((rules, weight)) = rules_and_weight(table, identity) else {
        tracing::warn!(vnum = item.vnum, "the dragon soul table does not know this stone, it gets no bonuses");
        return;
    };
    let drawn = draw_additional(rules, identity.grade, random);
    write_basic(&mut item.attr, rules, identity.grade, weight);
    for (place, bonus) in drawn.into_iter().enumerate() {
        item.attr[BONUSES_PER_KIND + place] = scaled(bonus, weight);
    }
}

/// Original `RefreshItemAttributes`: the bonuses of a stone that became another level: the same kinds, the values of
/// the new vnum (counted from the table, not from the old values, so nothing is lost to rounding).
pub fn refreshed_bonuses(attributes: &[PlayerItemAttribute; 7], vnum: u32, table: &DragonSoulTable) -> [PlayerItemAttribute; 7] {
    let mut attributes = attributes.clone();
    let identity = StoneIdentity::of_vnum(vnum);
    let Some((rules, weight)) = rules_and_weight(table, identity) else { return attributes };
    write_basic(&mut attributes, rules, identity.grade, weight);
    for attribute in attributes.iter_mut().skip(BONUSES_PER_KIND).filter(|attribute| attribute.kind != 0) {
        // A kind the table does not have any more keeps its line with nothing in it (original).
        let full = rules.additional.iter().find(|bonus| bonus.kind == attribute.kind).copied().unwrap_or(StoneBonus { kind: attribute.kind, value: 0, weight: 0.0 });
        *attribute = scaled(&full, weight);
    }
    attributes
}

/// Original `ChangeAttributes` (the change scroll 71097): the additional bonuses are drawn anew, every kind equally
/// likely here (the weights of the table count for a new stone only). `None` when stones of this class have none.
pub fn changed_bonuses(vnum: u32, table: &DragonSoulTable, random: &mut fastrand::Rng) -> Option<[PlayerItemAttribute; 7]> {
    let identity = StoneIdentity::of_vnum(vnum);
    let (rules, weight) = rules_and_weight(table, identity)?;
    let counts = rules.counts[usize::from(identity.grade)];
    if counts.additional_maximum < 1 {
        return None;
    }
    let mut attributes: [PlayerItemAttribute; 7] = Default::default();
    write_basic(&mut attributes, rules, identity.grade, weight);
    let mut kinds: Vec<&StoneBonus> = rules.additional.iter().collect();
    random.shuffle(&mut kinds);
    let count = random.usize(counts.additional_minimum..=counts.additional_maximum);
    for (place, bonus) in kinds.into_iter().take(count).enumerate() {
        attributes[BONUSES_PER_KIND + place] = scaled(bonus, weight);
    }
    Some(attributes)
}

fn rules_and_weight(table: &DragonSoulTable, identity: StoneIdentity) -> Option<(&StoneRules, f32)> {
    let rules = table.rules(identity.kind)?;
    // A level the table gives no weight to cannot be made by refining, only by a game master: its bonuses are zero.
    (usize::from(identity.grade) < GRADE_COUNT).then(|| (rules, rules.weight(identity.grade, identity.step, identity.strength).unwrap_or(0.0)))
}

fn scaled(bonus: &StoneBonus, weight_percent: f32) -> PlayerItemAttribute {
    PlayerItemAttribute { kind: bonus.kind, value: (bonus.value as f32 * (weight_percent / 100.0) - ROUNDING_SLACK).ceil() as i16 }
}

fn write_basic(attributes: &mut [PlayerItemAttribute; 7], rules: &StoneRules, grade: u8, weight: f32) {
    for (attribute, bonus) in attributes.iter_mut().zip(rules.basic.iter().take(rules.counts[usize::from(grade)].basic)) {
        *attribute = scaled(bonus, weight);
    }
}

/// The additional bonuses of a new stone: different ones, drawn by weight (original `MakeDistinctRandomNumberSet`).
fn draw_additional<'a>(rules: &'a StoneRules, grade: u8, random: &mut fastrand::Rng) -> Vec<&'a StoneBonus> {
    let counts = rules.counts[usize::from(grade)];
    let mut left: Vec<&StoneBonus> = rules.additional.iter().collect();
    let count = random.usize(counts.additional_minimum..=counts.additional_maximum);
    let mut drawn = Vec::new();
    for _ in 0..count {
        let weights: Vec<f32> = left.iter().map(|bonus| bonus.weight).collect();
        let Some(place) = gamble(&weights, random) else { break };
        drawn.push(left.remove(place));
    }
    drawn
}

/// Draws a place by weight (original `Gamble`). A place without weight is never drawn (the original could draw the
/// first one when the die showed exactly zero). `None` when nothing has a weight.
fn gamble(weights: &[f32], random: &mut fastrand::Rng) -> Option<usize> {
    let die = random.f32() * weights.iter().sum::<f32>();
    let mut sum = 0.0;
    let mut last = None;
    for (place, weight) in weights.iter().enumerate().filter(|(_, weight)| **weight > 0.0) {
        sum += weight;
        last = Some(place);
        if die < sum {
            break;
        }
    }
    last
}

/// Original `ExtractDragonHeart`: the charge (percent) of the dragon heart a stone is drained into; `None` when the
/// draining fails. `extractor_bonus` percent more comes out with a better extractor.
pub fn drained_charge(vnum: u32, extractor_bonus: i32, table: &DragonSoulTable, random: &mut fastrand::Rng) -> Option<i32> {
    let identity = StoneIdentity::of_vnum(vnum);
    let rules = table.rules(identity.kind)?;
    let place = gamble(rules.heart_weights.get(usize::from(identity.grade))?, random)?;
    let charge = (rules.heart_charges[place] * (100 + extractor_bonus) as f32 / 100.0).clamp(0.0, 100.0);
    (charge >= f32::EPSILON).then_some((charge + 0.5) as i32)
}

/// What fills a stone up again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeCharge {
    /// A share of the full time (`USE_TIME_CHARGE_PER`).
    Percent(i32),
    /// So many seconds (`USE_TIME_CHARGE_FIX`).
    Seconds(i32),
}

/// The charge an item holds; `None` when it is no charger.
pub fn time_charge(item: &PlayerItem, proto: &ItemTable) -> Option<TimeCharge> {
    if u32::from(proto.kind) != ITEM_USE {
        return None;
    }
    match u32::from(proto.sub_type) {
        // A drained heart carries its own charge; the ones from the shop have it in the item table.
        USE_TIME_CHARGE_PER if item.vnum == DRAGON_HEART_VNUM => Some(TimeCharge::Percent(item.sockets[SOCKET_CHARGE])),
        USE_TIME_CHARGE_PER => Some(TimeCharge::Percent(proto.values[ITEM_VALUE_CHARGING_AMOUNT_IDX as usize])),
        USE_TIME_CHARGE_FIX => Some(TimeCharge::Seconds(proto.values[ITEM_VALUE_CHARGING_AMOUNT_IDX as usize])),
        _ => None,
    }
}

/// Original `GiveMoreTime_Per` / `_Fix`: the seconds a stone gains, never beyond its full time. `None` when it gains
/// nothing (it is full, or the charge is empty).
pub fn seconds_gained(remaining: i32, stone: &ItemTable, charge: TimeCharge) -> Option<i32> {
    let full = duration(stone)?;
    let offered = match charge {
        TimeCharge::Percent(percent) => (i64::from(percent) * i64::from(full) / 100) as i32,
        TimeCharge::Seconds(seconds) => seconds,
    };
    Some(offered.min(full - remaining)).filter(|gained| *gained > 0)
}

/// The kinds of refining the alchemist does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefineKind {
    /// Stones of a class and type into one of a better class.
    Grade,
    /// Stones of a purity into a purer one.
    Step,
    /// One stone and one refine material: a level more.
    Strength,
}

/// A thing the player put into the refine window.
#[derive(Debug, Clone, Copy)]
pub struct RefineOffering<'a> {
    pub item: &'a PlayerItem,
    pub proto: &'a ItemTable,
}

impl RefineOffering<'_> {
    fn slot(&self) -> Slot {
        (self.item.window, self.item.pos)
    }

    fn identity(&self) -> StoneIdentity {
        StoneIdentity::of_vnum(self.item.vnum)
    }

    fn is_worn(&self) -> bool {
        self.item.window == inventory::WINDOW_EQUIPMENT
    }
}

/// Why nothing is refined: nothing is used up, the window stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefineRefusal {
    pub line: Option<&'static str>,
    /// The sub header of the answer (`DS_SUB_HEADER_REFINE_FAIL_*`).
    pub answer: u32,
    /// The item that is in the way.
    pub item: Option<Slot>,
}

impl RefineRefusal {
    fn new(answer: u32, item: Option<Slot>, line: Option<&'static str>) -> Self {
        Self { line, answer, item }
    }
}

/// What refining does: the price is paid, one of each item in `used` is gone and `result` comes out.
#[derive(Debug, Clone, PartialEq)]
pub struct RefineOutcome {
    pub fee: i64,
    pub used: Vec<Slot>,
    pub result: Option<RefineResult>,
    pub has_succeeded: bool,
    pub line: &'static str,
}

/// The stone that comes out of a refine.
#[derive(Debug, Clone, PartialEq)]
pub struct RefineResult {
    pub vnum: u32,
    /// The bonuses it keeps from the stone that went in; `None` for a new stone with new ones.
    pub bonuses: Option<[PlayerItemAttribute; 7]>,
}

/// Original `DoRefineGrade`, `DoRefineStep` and `DoRefineStrength`. `offerings` are the items in the window, each once,
/// in the order of its places.
///
/// Differences from the original: a worn item, and an empty window in a level refine, get an answer (the original left
/// the client waiting for one), and a single worn stone is refused in a purity refine as well (the original looked at
/// the second stone and the next ones only).
pub fn refine(kind: RefineKind, offerings: &[RefineOffering], gold: i64, table: &DragonSoulTable, random: &mut fastrand::Rng) -> Result<RefineOutcome, RefineRefusal> {
    if offerings.is_empty() {
        return Err(RefineRefusal::new(DS_SUB_HEADER_REFINE_FAIL_NOT_ENOUGH_MATERIAL, None, None));
    }
    if let Some(worn) = offerings.iter().find(|offering| offering.is_worn()) {
        return Err(RefineRefusal::new(DS_SUB_HEADER_REFINE_FAIL_INVALID_MATERIAL, Some(worn.slot()), None));
    }
    match kind {
        RefineKind::Grade | RefineKind::Step => merge(kind, offerings, gold, table, random),
        RefineKind::Strength => strengthen(offerings, gold, table, random),
    }
}

/// The lines of the two merging refines.
struct MergeLines {
    no_recipe: &'static str,
    wrong_item: &'static str,
    succeeded: &'static str,
    failed: &'static str,
}

const GRADE_LINES: MergeLines = MergeLines { no_recipe: "[LS;1077]", wrong_item: "[LS;1076]", succeeded: "[LS;1082]", failed: "[LS;1079]" };
const STEP_LINES: MergeLines = MergeLines { no_recipe: "[LS;1080]", wrong_item: "[LS;1084]", succeeded: "[LS;1078]", failed: "[LS;1083]" };

/// Several equal stones become one: of a better class or purity, or (failed) of the same.
fn merge(kind: RefineKind, offerings: &[RefineOffering], gold: i64, table: &DragonSoulTable, random: &mut fastrand::Rng) -> Result<RefineOutcome, RefineRefusal> {
    let lines = if kind == RefineKind::Grade { GRADE_LINES } else { STEP_LINES };
    let invalid = |offering: &RefineOffering, line| RefineRefusal::new(DS_SUB_HEADER_REFINE_FAIL_INVALID_MATERIAL, Some(offering.slot()), Some(line));
    if let Some(other) = offerings.iter().find(|offering| !is_stone(offering.proto)) {
        return Err(invalid(other, lines.wrong_item));
    }
    let first = offerings[0].identity();
    let rules = table.rules(first.kind);
    let recipe = match kind {
        RefineKind::Grade => rules.and_then(|rules| rules.grade_refine(first.grade)),
        _ => rules.and_then(|rules| rules.step_refine(first.step)),
    };
    let recipe = recipe.ok_or_else(|| invalid(&offerings[0], lines.no_recipe))?;
    // What has to be alike: type and class, for a purity refine the purity too. The level does not matter.
    let alike = |identity: StoneIdentity| (identity.kind, identity.grade, if kind == RefineKind::Step { identity.step } else { 0 });
    if let Some(other) = offerings.iter().find(|offering| alike(offering.identity()) != alike(first)) {
        return Err(invalid(other, lines.wrong_item));
    }
    if offerings.len() != recipe.needed {
        let answer = if offerings.len() < recipe.needed { DS_SUB_HEADER_REFINE_FAIL_NOT_ENOUGH_MATERIAL } else { DS_SUB_HEADER_REFINE_FAIL_TOO_MUCH_MATERIAL };
        return Err(RefineRefusal::new(answer, None, None));
    }
    if gold < recipe.fee {
        return Err(RefineRefusal::new(DS_SUB_HEADER_REFINE_FAIL_NOT_ENOUGH_MONEY, None, Some(NOT_ENOUGH_MONEY_LINE)));
    }
    // The table is checked at start: something can always be drawn.
    let drawn = gamble(&recipe.weights, random).ok_or_else(|| invalid(&offerings[0], lines.no_recipe))? as u8;
    let (result, before) = match kind {
        RefineKind::Grade => (StoneIdentity { grade: drawn, step: 0, strength: 0, ..first }, first.grade),
        _ => (StoneIdentity { step: drawn, strength: 0, ..first }, first.step),
    };
    let has_succeeded = drawn > before;
    Ok(RefineOutcome {
        fee: recipe.fee,
        used: offerings.iter().map(RefineOffering::slot).collect(),
        result: Some(RefineResult { vnum: result.vnum(), bonuses: None }),
        has_succeeded,
        line: if has_succeeded { lines.succeeded } else { lines.failed },
    })
}

const LEVEL_NOT_POSSIBLE_LINE: &str = "[LS;1085]";
const LEVEL_WRONG_ITEM_LINE: &str = "[LS;1076]";
const LEVEL_RAISED_LINE: &str = "[LS;1087]";
const LEVEL_FAILED_LINE: &str = "[LS;1088]";

/// Original `IsDragonSoulRefineMaterial`.
fn is_refine_material(proto: &ItemTable) -> bool {
    u32::from(proto.kind) == ITEM_MATERIAL && matches!(u32::from(proto.sub_type), MATERIAL_DS_REFINE_NORMAL | MATERIAL_DS_REFINE_BLESSED | MATERIAL_DS_REFINE_HOLLY)
}

/// One stone and one material: the stone is a level higher afterwards, or (failed) a level lower; a stone of level 0
/// that fails is gone.
fn strengthen(offerings: &[RefineOffering], gold: i64, table: &DragonSoulTable, random: &mut fastrand::Rng) -> Result<RefineOutcome, RefineRefusal> {
    let (mut stone, mut material) = (None, None);
    for offering in offerings {
        let place = if is_stone(offering.proto) {
            &mut stone
        } else if is_refine_material(offering.proto) {
            &mut material
        } else {
            return Err(RefineRefusal::new(DS_SUB_HEADER_REFINE_FAIL_INVALID_MATERIAL, Some(offering.slot()), Some(LEVEL_WRONG_ITEM_LINE)));
        };
        if place.replace(*offering).is_some() {
            return Err(RefineRefusal::new(DS_SUB_HEADER_REFINE_FAIL_TOO_MUCH_MATERIAL, Some(offering.slot()), None));
        }
    }
    let (Some(stone), Some(material)) = (stone, material) else { return Err(RefineRefusal::new(DS_SUB_HEADER_REFINE_FAIL_NOT_ENOUGH_MATERIAL, None, None)) };
    let before = stone.identity();
    let raised = StoneIdentity { strength: before.strength + 1, ..before };
    let rules = table.rules(before.kind).filter(|rules| rules.weight(raised.grade, raised.step, raised.strength).is_some());
    let rules = rules.ok_or(RefineRefusal::new(DS_SUB_HEADER_REFINE_FAIL_MAX_REFINE, Some(stone.slot()), Some(LEVEL_NOT_POSSIBLE_LINE)))?;
    let (fee, percent) = rules
        .strength_refine(u32::from(material.proto.sub_type), before.strength)
        .ok_or(RefineRefusal::new(DS_SUB_HEADER_REFINE_FAIL_INVALID_MATERIAL, Some(stone.slot()), Some(LEVEL_NOT_POSSIBLE_LINE)))?;
    if gold < fee {
        return Err(RefineRefusal::new(DS_SUB_HEADER_REFINE_FAIL_NOT_ENOUGH_MONEY, None, Some(NOT_ENOUGH_MONEY_LINE)));
    }
    let has_succeeded = random.f32() * 100.0 < percent;
    let after = if has_succeeded { Some(raised) } else { before.strength.checked_sub(1).map(|strength| StoneIdentity { strength, ..before }) };
    let result = after.map(|identity| RefineResult { vnum: identity.vnum(), bonuses: Some(refreshed_bonuses(&stone.item.attr, identity.vnum(), table)) });
    Ok(RefineOutcome { fee, used: vec![stone.slot(), material.slot()], result, has_succeeded, line: if has_succeeded { LEVEL_RAISED_LINE } else { LEVEL_FAILED_LINE } })
}

/// What the client asks of the refine window (`CG_DRAGON_SOUL_REFINE`).
#[derive(Debug, Clone, PartialEq)]
pub enum RefineWindowRequest {
    Close,
    /// The places of the window that hold something, each item once.
    Refine(RefineKind, Vec<Slot>),
}

/// Reads a request; `None` for a sub type that is none (the original ignores those).
pub fn window_request(packet: &ClientDragonSoulRefine) -> Option<RefineWindowRequest> {
    let kind = match u32::from(packet.sub_type) {
        DS_SUB_HEADER_CLOSE => return Some(RefineWindowRequest::Close),
        DS_SUB_HEADER_DO_REFINE_GRADE => RefineKind::Grade,
        DS_SUB_HEADER_DO_REFINE_STEP => RefineKind::Step,
        DS_SUB_HEADER_DO_REFINE_STRENGTH => RefineKind::Strength,
        _ => return None,
    };
    let mut slots: Vec<Slot> = Vec::new();
    // The cell number of an empty place would read as a wear cell.
    for slot in packet.item_grid.iter().filter(|place| place.cell != u16::MAX).filter_map(inventory::slot_of_client_cell) {
        // The same item in two places counts once (original `std::set`).
        if !slots.contains(&slot) {
            slots.push(slot);
        }
    }
    Some(RefineWindowRequest::Refine(kind, slots))
}

/// `GC_DRAGON_SOUL_REFINE`: the window opens, or the answer to a refine with the item it is about.
pub fn window_packet(sub_header: u32, item: Option<Slot>) -> Vec<u8> {
    // No item: the place no item can be in (original `NPOS`).
    let pos = item.map_or(ItemPos { window_type: WINDOW_INVENTORY, cell: u16::MAX }, inventory::client_cell);
    ServerDragonSoulRefine { header: game_to_client::DRAGON_SOUL_REFINE, sub_type: sub_header as u8, pos }.to_wire_bytes()
}

/// Whether an answer for the refine window ([`window_packet`]) says that the refine worked.
pub fn is_success_answer(packet: &[u8]) -> bool {
    ServerDragonSoulRefine::decode(&mut &packet[..]).is_ok_and(|answer| answer.header == game_to_client::DRAGON_SOUL_REFINE && u32::from(answer.sub_type) == DS_SUB_HEADER_REFINE_SUCCEED)
}

#[cfg(test)]
#[path = "../../../tests/unit/game/dragon_soul.rs"]
mod tests;
