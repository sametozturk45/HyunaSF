//! The numbers of the dragon soul stones (`dragon_soul_table.txt`; original `CGroupTextParseTreeLoader` and
//! `DragonSoulTable`): which bonuses a stone gets, how strong they are, and what refining and draining a stone does.
//!
//! The file is a tree of named groups. Inside a group a `#--#` line names the columns and every other line is a row
//! whose first word is its key. A stone type that has no group of its own in a table uses the group `Default`.
//!
//! Everything is read and checked at start: a value that is missing stops the service with a message. The original
//! checked most of them too, but looked each one up again (by name) whenever a stone was made.
//!
//! `DragonSoulExtTables` (the chance to take a worn stone out and what is left of a broken one) is not read: the
//! original build rolls that die and then ignores it, a stone always comes out whole.

use std::collections::{BTreeMap, HashMap};

use hyunasf_protocol::generated::constants::{DRAGON_SOUL_GRADE_MAX, DRAGON_SOUL_STEP_MAX, MATERIAL_DS_REFINE_BLESSED, MATERIAL_DS_REFINE_HOLLY, MATERIAL_DS_REFINE_NORMAL};
use thiserror::Error;

use crate::apply_names::apply_type_by_name;

/// The file of the table, in the locale folder (`GROUP_DIR`).
pub const DRAGON_SOUL_TABLE_FILE_NAME: &str = "dragon_soul_table.txt";
/// The classes of a stone (rough .. mythic), the grades of purity within a class, and the levels +0 .. +6 within a
/// purity (original `DRAGON_SOUL_GRADE_MAX`, `DRAGON_SOUL_STEP_MAX`, `DRAGON_SOUL_STRENGTH_MAX`).
pub const GRADE_COUNT: usize = DRAGON_SOUL_GRADE_MAX as usize;
pub const STEP_COUNT: usize = DRAGON_SOUL_STEP_MAX as usize;
pub const STRENGTH_COUNT: usize = 7;

/// Row and column names (original `g_astGradeName`, `g_astStepName`, `g_astMaterialName`; the loader reads all names in
/// lower case).
const GRADE_NAMES: [&str; GRADE_COUNT] = ["grade_normal", "grade_brilliant", "grade_rare", "grade_ancient", "grade_legendary", "grade_myth"];
const STEP_NAMES: [&str; STEP_COUNT] = ["step_lowest", "step_low", "step_mid", "step_high", "step_highest"];
const MATERIAL_NAMES: [(u32, &str); 3] = [(MATERIAL_DS_REFINE_NORMAL, "material_ds_refine_normal"), (MATERIAL_DS_REFINE_BLESSED, "material_ds_refine_blessed"), (MATERIAL_DS_REFINE_HOLLY, "material_ds_refine_holly")];
/// The group a table falls back to.
const DEFAULT_GROUP: &str = "default";
/// The line that names the columns of a group.
const COLUMN_NAMES_MARK: &str = "#--#";
/// Bonuses of one kind a stone has room for (original `DRAGON_SOUL_ADDITIONAL_ATTR_START_IDX`: slots 0 to 2 hold the
/// basic bonuses; the comment of the file asks for at most three of each).
pub const BONUSES_PER_KIND: usize = 3;

/// Why the table cannot be used.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum DragonSoulTableError {
    #[error("{DRAGON_SOUL_TABLE_FILE_NAME}: line {line}: a group needs exactly one name")]
    GroupName { line: usize },
    #[error("{DRAGON_SOUL_TABLE_FILE_NAME}: line {line}: `{key}` appears twice in its group")]
    Duplicate { line: usize, key: String },
    #[error("{DRAGON_SOUL_TABLE_FILE_NAME}: line {line}: `{key}` has no value")]
    EmptyRow { line: usize, key: String },
    #[error("{DRAGON_SOUL_TABLE_FILE_NAME}: a group is not closed")]
    Unclosed,
    #[error("{DRAGON_SOUL_TABLE_FILE_NAME}: line {line}: a group is closed that was never opened")]
    NotOpened { line: usize },
    #[error("{DRAGON_SOUL_TABLE_FILE_NAME}: group {0} is missing")]
    MissingGroup(String),
    #[error("{DRAGON_SOUL_TABLE_FILE_NAME}: group {group}: no usable value for {row} / {column} (stone type {kind})")]
    Value { group: &'static str, row: String, column: String, kind: u8 },
    #[error("{DRAGON_SOUL_TABLE_FILE_NAME}: group {group}: unknown apply type `{name}`")]
    UnknownApplyType { group: &'static str, name: String },
    #[error("{DRAGON_SOUL_TABLE_FILE_NAME}: group {group}: {row} of stone type {kind} can never be drawn from")]
    NothingToDraw { group: &'static str, row: String, kind: u8 },
}

/// A bonus a stone can have at full weight (100 percent).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StoneBonus {
    /// The apply type (`APPLY_*`).
    pub kind: u8,
    pub value: i32,
    /// How likely an additional bonus is next to the others; 0 for a basic one.
    pub weight: f32,
}

/// How many bonuses the stones of a class get.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BonusCounts {
    pub basic: usize,
    pub additional_minimum: usize,
    pub additional_maximum: usize,
}

/// Refining several equal stones into one: how many it takes, what it costs, and how likely every class (or purity) is.
#[derive(Debug, Clone, PartialEq)]
pub struct MergeRefine {
    pub needed: usize,
    pub fee: i64,
    pub weights: Vec<f32>,
}

/// Raising the level of a stone with one kind of refine material: the price and the percent of success from each level.
#[derive(Debug, Clone, PartialEq)]
pub struct StrengthRefine {
    pub fee: i64,
    pub percents: Vec<f32>,
}

/// Everything the table says about one type of stone.
#[derive(Debug, Clone, PartialEq)]
pub struct StoneRules {
    pub basic: Vec<StoneBonus>,
    pub additional: Vec<StoneBonus>,
    pub counts: [BonusCounts; GRADE_COUNT],
    /// The percent of the full value a bonus has, by class, purity and level. 0: there is no such level.
    weights: [[[f32; STRENGTH_COUNT]; STEP_COUNT]; GRADE_COUNT],
    grade_refines: Vec<MergeRefine>,
    step_refines: Vec<MergeRefine>,
    strength_refines: Vec<(u32, StrengthRefine)>,
    /// How full a drained dragon heart is (percent), and how likely each of those is by class.
    pub heart_charges: Vec<f32>,
    pub heart_weights: [Vec<f32>; GRADE_COUNT],
}

impl StoneRules {
    /// The percent of a class, purity and level; `None` when the stone cannot be that strong (original: "a weight of 0
    /// means no further refine is possible").
    pub fn weight(&self, grade: u8, step: u8, strength: u8) -> Option<f32> {
        self.weights.get(usize::from(grade))?.get(usize::from(step))?.get(usize::from(strength)).copied().filter(|weight| *weight > 0.0)
    }

    /// Refining stones of `grade` into a better class; `None` for the best one.
    pub fn grade_refine(&self, grade: u8) -> Option<&MergeRefine> {
        self.grade_refines.get(usize::from(grade))
    }

    /// Refining stones of the purity `step` into a purer one; `None` for the purest.
    pub fn step_refine(&self, step: u8) -> Option<&MergeRefine> {
        self.step_refines.get(usize::from(step))
    }

    /// The price and the percent of success of raising a stone of level `strength` with a material (its item sub type).
    pub fn strength_refine(&self, material_sub_type: u32, strength: u8) -> Option<(i64, f32)> {
        let (_, refine) = self.strength_refines.iter().find(|(material, _)| *material == material_sub_type)?;
        Some((refine.fee, *refine.percents.get(usize::from(strength))?))
    }
}

/// The rules of all stone types by type number (the first two digits of the vnum, 11 to 16).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DragonSoulTable {
    types: BTreeMap<u8, StoneRules>,
}

impl DragonSoulTable {
    /// Reads the file. It is Korean (CP949); the names of the stone types only have to match each other, so the bytes
    /// are taken one character each instead of being decoded.
    pub fn parse(bytes: &[u8]) -> Result<Self, DragonSoulTableError> {
        let text: String = bytes.iter().map(|byte| char::from(*byte)).collect();
        let root = Group::parse_file(&text)?;
        let mapper = root.group("vnummapper")?;
        let mut types = BTreeMap::new();
        for (row, _) in &mapper.rows {
            let missing = |column: &str| DragonSoulTableError::Value { group: "VnumMapper", row: row.clone(), column: column.to_string(), kind: 0 };
            let name = mapper.value(row, Column::Name("dragonsoulname")).ok_or_else(|| missing("DragonSoulName"))?.to_ascii_lowercase();
            let kind = mapper.value(row, Column::Name("type")).and_then(|text| text.parse::<u8>().ok()).ok_or_else(|| missing("Type"))?;
            types.insert(kind, read_rules(&root, &name, kind)?);
        }
        if types.is_empty() {
            return Err(DragonSoulTableError::MissingGroup("VnumMapper".to_string()));
        }
        Ok(Self { types })
    }

    pub fn rules(&self, kind: u8) -> Option<&StoneRules> {
        self.types.get(&kind)
    }

    pub fn type_count(&self) -> usize {
        self.types.len()
    }
}

/// How a value of a row is found: by the name of its column, or by its place (the weight tables; one of them does not
/// name its columns).
#[derive(Clone, Copy)]
enum Column<'a> {
    Name(&'a str),
    Place(usize),
}

impl std::fmt::Display for Column<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Name(name) => formatter.write_str(name),
            Self::Place(place) => write!(formatter, "value {}", place + 1),
        }
    }
}

/// One group of the file.
#[derive(Debug, Default)]
struct Group {
    columns: HashMap<String, usize>,
    /// The rows in file order: key and values.
    rows: Vec<(String, Vec<String>)>,
    groups: HashMap<String, Group>,
}

impl Group {
    fn parse_file(text: &str) -> Result<Self, DragonSoulTableError> {
        let mut root = Self::default();
        let mut lines = text.lines().enumerate().map(|(index, line)| (index + 1, line));
        root.parse_body(&mut lines, true)?;
        Ok(root)
    }

    /// Reads lines up to the brace that closes the group (the end of the file for the root).
    fn parse_body<'a>(&mut self, lines: &mut impl Iterator<Item = (usize, &'a str)>, is_root: bool) -> Result<(), DragonSoulTableError> {
        while let Some((line, content)) = lines.next() {
            let mut words = content.split_ascii_whitespace();
            let Some(first) = words.next() else { continue };
            let key = first.to_ascii_lowercase();
            let values: Vec<String> = words.map(str::to_string).collect();
            if key == COLUMN_NAMES_MARK {
                self.columns = values.iter().enumerate().map(|(place, name)| (name.to_ascii_lowercase(), place)).collect();
            } else if key.starts_with('#') || key.starts_with('{') {
                continue;
            } else if key.starts_with('}') {
                return if is_root { Err(DragonSoulTableError::NotOpened { line }) } else { Ok(()) };
            } else if key == "group" {
                let [name] = values.as_slice() else { return Err(DragonSoulTableError::GroupName { line }) };
                let mut group = Self::default();
                group.parse_body(lines, false)?;
                if self.groups.insert(name.to_ascii_lowercase(), group).is_some() {
                    return Err(DragonSoulTableError::Duplicate { line, key: name.clone() });
                }
            } else if values.is_empty() {
                return Err(DragonSoulTableError::EmptyRow { line, key });
            } else if self.rows.iter().any(|(known, _)| *known == key) {
                return Err(DragonSoulTableError::Duplicate { line, key });
            } else {
                self.rows.push((key, values));
            }
        }
        if is_root { Ok(()) } else { Err(DragonSoulTableError::Unclosed) }
    }

    fn group(&self, name: &str) -> Result<&Self, DragonSoulTableError> {
        self.groups.get(name).ok_or_else(|| DragonSoulTableError::MissingGroup(name.to_string()))
    }

    fn value(&self, row: &str, column: Column) -> Option<&str> {
        let (_, values) = self.rows.iter().find(|(key, _)| key == row)?;
        let place = match column {
            Column::Name(name) => *self.columns.get(name)?,
            Column::Place(place) => place,
        };
        values.get(place).map(String::as_str)
    }

    /// The groups a stone type looks a value up in: its own, then the default one (original `GetGroupValue`).
    fn candidates<'a>(&'a self, stone_name: &'a str) -> impl Iterator<Item = &'a Self> {
        [stone_name, DEFAULT_GROUP].into_iter().filter_map(|name| self.groups.get(name))
    }
}

/// Looks values of one table up for one stone type.
struct TableReader<'a> {
    table: &'a Group,
    table_name: &'static str,
    stone_name: &'a str,
    kind: u8,
}

impl<'a> TableReader<'a> {
    fn new(root: &'a Group, table_name: &'static str, stone_name: &'a str, kind: u8) -> Result<Self, DragonSoulTableError> {
        let table = root.groups.get(&table_name.to_ascii_lowercase()).ok_or_else(|| DragonSoulTableError::MissingGroup(table_name.to_string()))?;
        Ok(Self { table, table_name, stone_name, kind })
    }

    fn invalid(&self, row: &str, column: &str) -> DragonSoulTableError {
        DragonSoulTableError::Value { group: self.table_name, row: row.to_string(), column: column.to_string(), kind: self.kind }
    }

    /// A number that is not negative (nothing in this file may be).
    fn number(&self, row: &str, column: Column) -> Result<f32, DragonSoulTableError> {
        self.table.candidates(self.stone_name).find_map(|group| group.value(row, column)).and_then(|text| text.parse::<f32>().ok()).filter(|number| number.is_finite() && *number >= 0.0).ok_or_else(|| self.invalid(row, &column.to_string()))
    }

    /// A row of weights to draw from.
    fn weights<'b>(&self, row: &str, columns: impl Iterator<Item = Column<'b>>) -> Result<Vec<f32>, DragonSoulTableError> {
        let weights = columns.map(|column| self.number(row, column)).collect::<Result<Vec<f32>, _>>()?;
        if weights.iter().sum::<f32>() <= 0.0 {
            return Err(DragonSoulTableError::NothingToDraw { group: self.table_name, row: row.to_string(), kind: self.kind });
        }
        Ok(weights)
    }

    /// The refines that turn several stones into one, one per name of `names` but the last (nothing is above it).
    fn merge_refines(&self, names: &[&str]) -> Result<Vec<MergeRefine>, DragonSoulTableError> {
        names[..names.len() - 1]
            .iter()
            .map(|row| {
                Ok(MergeRefine {
                    needed: self.number(row, Column::Name("need_count"))? as usize,
                    fee: self.number(row, Column::Name("fee"))? as i64,
                    weights: self.weights(row, names.iter().map(|name| Column::Name(name)))?,
                })
            })
            .collect()
    }

    /// The bonuses of this stone type (they have no default).
    fn bonuses(&self, are_weighted: bool) -> Result<Vec<StoneBonus>, DragonSoulTableError> {
        let group = self.table.groups.get(self.stone_name).ok_or_else(|| DragonSoulTableError::MissingGroup(format!("{} of stone type {}", self.table_name, self.kind)))?;
        group
            .rows
            .iter()
            .map(|(row, _)| {
                let name = group.value(row, Column::Name("apply_type")).ok_or_else(|| self.invalid(row, "Apply_Type"))?;
                let kind = apply_type_by_name(name).ok_or_else(|| DragonSoulTableError::UnknownApplyType { group: self.table_name, name: name.to_string() })?;
                let value = group.value(row, Column::Name("apply_value")).and_then(|text| text.parse::<i32>().ok()).ok_or_else(|| self.invalid(row, "Apply_value"))?;
                let weight = if are_weighted { self.number(row, Column::Name("prob"))? } else { 0.0 };
                Ok(StoneBonus { kind, value, weight })
            })
            .collect()
    }
}

fn read_rules(root: &Group, stone_name: &str, kind: u8) -> Result<StoneRules, DragonSoulTableError> {
    let reader = |table_name| TableReader::new(root, table_name, stone_name, kind);
    let basic = reader("BasicApplys")?.bonuses(false)?;
    let additional = reader("AdditionalApplys")?.bonuses(true)?;

    let count_table = reader("ApplyNumSettings")?;
    let mut counts = [BonusCounts { basic: 0, additional_minimum: 0, additional_maximum: 0 }; GRADE_COUNT];
    for (grade, name) in GRADE_NAMES.iter().enumerate() {
        let count = |row: &str| count_table.number(row, Column::Name(name)).map(|number| number as usize);
        counts[grade] = BonusCounts { basic: count("basis")?, additional_minimum: count("add_min")?, additional_maximum: count("add_max")? };
        // More bonuses than there is room for, or a range the wrong way round.
        if counts[grade].basic > BONUSES_PER_KIND || counts[grade].additional_minimum > counts[grade].additional_maximum || counts[grade].additional_maximum > BONUSES_PER_KIND.min(additional.len()) {
            return Err(count_table.invalid("basis / add_min / add_max", name));
        }
    }

    // The weights are one level deeper: a table per class inside the stone type.
    let weight_table = reader("WeightTables")?;
    let mut weights = [[[0.0; STRENGTH_COUNT]; STEP_COUNT]; GRADE_COUNT];
    for (grade, grade_name) in GRADE_NAMES.iter().enumerate() {
        for (step, step_name) in STEP_NAMES.iter().enumerate() {
            for (strength, weight) in weights[grade][step].iter_mut().enumerate() {
                *weight = weight_table
                    .table
                    .candidates(stone_name)
                    .find_map(|group| group.groups.get(*grade_name)?.value(step_name, Column::Place(strength)))
                    .and_then(|text| text.parse::<f32>().ok())
                    .filter(|weight| weight.is_finite() && *weight >= 0.0)
                    .ok_or_else(|| weight_table.invalid(&format!("{grade_name} {step_name}"), &format!("+{strength}")))?;
            }
            // A stone that was just made is always +0.
            if weights[grade][step][0] <= 0.0 {
                return Err(weight_table.invalid(&format!("{grade_name} {step_name}"), "+0"));
            }
        }
    }

    let strength_table = reader("RefineStrengthTables")?;
    let level_names: Vec<String> = (0..STRENGTH_COUNT - 1).map(|level| level.to_string()).collect();
    let mut strength_refines = Vec::new();
    for (material, row) in MATERIAL_NAMES {
        let percents = level_names.iter().map(|level| strength_table.number(row, Column::Name(level))).collect::<Result<Vec<f32>, _>>()?;
        strength_refines.push((material, StrengthRefine { fee: strength_table.number(row, Column::Name("fee"))? as i64, percents }));
    }

    let heart_table = reader("DragonHeartExtTables")?;
    // The charges stand in the first row; every class has as many chances.
    let charge_count = heart_table.table.candidates(stone_name).find_map(|group| group.rows.iter().find(|(key, _)| key == "charging")).map_or(0, |(_, values)| values.len());
    let heart_charges = heart_table.weights("charging", (0..charge_count).map(Column::Place))?;
    let mut heart_weights: [Vec<f32>; GRADE_COUNT] = Default::default();
    for (grade, name) in GRADE_NAMES.iter().enumerate() {
        heart_weights[grade] = heart_table.weights(name, (0..charge_count).map(Column::Place))?;
    }

    Ok(StoneRules {
        basic,
        additional,
        counts,
        weights,
        grade_refines: reader("RefineGradeTables")?.merge_refines(&GRADE_NAMES)?,
        step_refines: reader("RefineStepTables")?.merge_refines(&STEP_NAMES)?,
        strength_refines,
        heart_charges,
        heart_weights,
    })
}

#[cfg(test)]
#[path = "../../../tests/unit/game/dragon_soul_table.rs"]
mod tests;
