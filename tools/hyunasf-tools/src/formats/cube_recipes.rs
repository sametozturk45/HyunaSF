//! Reader for `cube.txt` (crafting recipes of the cube NPCs).
//!
//! The Rust server has no counterpart yet (see `docs/progress/tools-requests.md`): the structure is read from the
//! data, the numbers stay as written (`raw_percent` is the file's `percent` value, not a computed chance).
//!
//! ```text
//! section
//! npc      <npc vnum>
//! item     <material vnum>  <count>      one line per material
//! reward   <item vnum>      <count>
//! gold     <amount>
//! category <word>
//! percent  <number>
//! end
//! ```

use serde::Serialize;

use super::group_text::FormatProblem;
use super::section_text::{Section, parse_section_text};

/// An item vnum with how many of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ItemCount {
    pub vnum: u32,
    pub count: u32,
}

/// A line of a recipe with a key this reader does not know.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CubeExtraValue {
    pub key: String,
    pub fields: Vec<String>,
}

/// One `section` of the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CubeRecipe {
    /// Position in the file, starting at 0.
    pub index: usize,
    /// 1-based line number of the `section` line.
    pub line: usize,
    pub npc_vnums: Vec<u32>,
    pub materials: Vec<ItemCount>,
    pub rewards: Vec<ItemCount>,
    pub gold: Option<i64>,
    /// File value of the `percent` line. Not interpreted.
    pub raw_percent: Option<i64>,
    pub category: Option<String>,
    /// Lines with other keys, as written.
    pub other_values: Vec<CubeExtraValue>,
}

/// The recipes in file order and what could not be read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CubeRecipeFile {
    pub recipes: Vec<CubeRecipe>,
    pub problems: Vec<FormatProblem>,
}

fn parse_recipe(index: usize, section: &Section, problems: &mut Vec<FormatProblem>) -> CubeRecipe {
    let mut recipe = CubeRecipe { index, line: section.line, npc_vnums: Vec::new(), materials: Vec::new(), rewards: Vec::new(), gold: None, raw_percent: None, category: None, other_values: Vec::new() };
    for line in &section.lines {
        let number = |position: usize| line.fields.get(position).and_then(|field| field.parse::<i64>().ok());
        let item_count = || Some(ItemCount { vnum: u32::try_from(number(0)?).ok()?, count: u32::try_from(number(1)?).ok()? });
        let mut unreadable = || problems.push(FormatProblem { line: line.line, message: format!("'{}' satırı okunamadı", line.key) });
        match line.key.as_str() {
            "npc" => match number(0).and_then(|vnum| u32::try_from(vnum).ok()) {
                Some(vnum) => recipe.npc_vnums.push(vnum),
                None => unreadable(),
            },
            "item" => match item_count() {
                Some(material) => recipe.materials.push(material),
                None => unreadable(),
            },
            "reward" => match item_count() {
                Some(reward) => recipe.rewards.push(reward),
                None => unreadable(),
            },
            "gold" => recipe.gold = number(0).or_else(|| {
                unreadable();
                None
            }),
            "percent" => recipe.raw_percent = number(0).or_else(|| {
                unreadable();
                None
            }),
            "category" => recipe.category = line.fields.first().cloned(),
            _ => recipe.other_values.push(CubeExtraValue { key: line.key.clone(), fields: line.fields.clone() }),
        }
    }
    recipe
}

/// Reads the file.
pub fn parse_cube_recipes(text: &str) -> CubeRecipeFile {
    let parsed = parse_section_text(text);
    let mut problems = parsed.problems;
    let recipes = parsed.sections.iter().enumerate().map(|(index, section)| parse_recipe(index, section, &mut problems)).collect();
    CubeRecipeFile { recipes, problems }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recipe_keeps_materials_rewards_and_raw_numbers() {
        let text = "\r\nsection\t\t\r\nnpc\t9475\r\nitem\t30016\t5\r\nitem\t30086\t5\r\nreward\t30930\t1\r\ngold\t500000\t\r\ncategory\tETC\r\npercent\t70\t\r\nallow_copy\t1\r\nend\r\n";
        let file = parse_cube_recipes(text);
        assert!(file.problems.is_empty());
        let recipe = &file.recipes[0];
        assert_eq!((recipe.index, recipe.line), (0, 2));
        assert_eq!(recipe.npc_vnums, [9475]);
        assert_eq!(recipe.materials, [ItemCount { vnum: 30016, count: 5 }, ItemCount { vnum: 30086, count: 5 }]);
        assert_eq!(recipe.rewards, [ItemCount { vnum: 30930, count: 1 }]);
        assert_eq!((recipe.gold, recipe.raw_percent, recipe.category.as_deref()), (Some(500_000), Some(70), Some("ETC")));
        assert_eq!(recipe.other_values, [CubeExtraValue { key: "allow_copy".into(), fields: vec!["1".into()] }]);
    }

    #[test]
    fn unreadable_lines_are_problems_and_the_recipe_survives() {
        let file = parse_cube_recipes("section\nnpc x\nitem 5\nreward 7 1\npercent many\nend\n");
        assert_eq!(file.recipes.len(), 1);
        assert_eq!(file.recipes[0].rewards, [ItemCount { vnum: 7, count: 1 }]);
        assert_eq!(file.problems.iter().map(|problem| problem.line).collect::<Vec<_>>(), [2, 3, 5]);
    }
}
