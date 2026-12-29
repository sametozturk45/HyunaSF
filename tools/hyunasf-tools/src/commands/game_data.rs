//! `game-data`: the relation index ([`crate::game_data`]) from the command line. Sub commands:
//! * `summary` – how much every source holds, what could not be read, whether the database answers;
//! * `item <vnum>` – where an item comes from and what it is used for;
//! * `mob <vnum>` – what a mob drops and where it spawns.
//!
//! Numbers of the files the Rust server does not read yet (crafting, blends, fishing) are printed as file
//! values, without a percent sign.

use std::io::{self, Write};

use anyhow::{Context, Result};
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use serde::Serialize;

use super::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::formats::cube_recipes::CubeRecipe;
use crate::formats::special_item_group::{SpecialItemGroup, SpecialItemGroupTarget};
use crate::game_data::chests::{Chest, ChestChoice, ChestContentKind, ChestRow};
use crate::game_data::database::{DatabaseTables, PossibleBonus, RefineStep, ShopOffer, attribute_set_of};
use crate::game_data::drops::MobDrop;
use crate::game_data::quest_items::{QuestItemReference, QuestTrigger};
use crate::game_data::spawns::MobSpawn;
use crate::game_data::{GameDataIndex, SourceProblem};
use crate::output::{Report, TextTable};

const VNUM_ARGUMENT: &str = "vnum";
const NO_DATABASE_ARGUMENT: &str = "no-database";
/// What is printed instead of the database sections when the database does not answer.
pub const DATABASE_UNREACHABLE_NOTICE: &str = "Veritabanına ulaşılamadı; yükseltme ve efsun bilgisi gösterilemiyor";

pub struct GameDataCommand;

/// The database tables, or why they are missing (`None` twice: not asked for).
fn load_database(arguments: &ArgMatches, context: &ToolContext) -> (Option<DatabaseTables>, Option<String>) {
    if arguments.get_flag(NO_DATABASE_ARGUMENT) {
        return (None, None);
    }
    match DatabaseTables::load(&context.paths) {
        Ok(tables) => (Some(tables), None),
        Err(error) => (None, Some(format!("{DATABASE_UNREACHABLE_NOTICE} ({error:#})"))),
    }
}

fn percent(value: f64) -> String {
    if value >= 10.0 { format!("%{value:.0}") } else if value >= 1.0 { format!("%{value:.1}") } else { format!("%{value:.3}") }
}

fn write_drops(output: &mut dyn Write, drops: &[MobDrop], first_column: &str, first_value: impl Fn(&MobDrop) -> u32) -> io::Result<()> {
    let mut table = TextTable::new([first_column, "adet", "şans", "kural", "koşul"]);
    for drop in drops {
        let condition = match (drop.minimum_killer_level, drop.kills_per_drop) {
            (Some(level), _) => format!("öldüren en az {level}. seviye"),
            (_, Some(kills)) => format!("kill_drop {kills}"),
            _ => String::new(),
        };
        table.add_row([first_value(drop).to_string(), drop.count.to_string(), percent(drop.chance_percent), format!("{:?}", drop.kind).to_lowercase(), condition]);
    }
    table.write_to(output)
}

fn write_chest(output: &mut dyn Write, chest: &Chest) -> io::Result<()> {
    let choice = match chest.choice {
        ChestChoice::OneRow => "biri çıkar",
        ChestChoice::EachRow => "her biri ayrı ayrı çıkabilir",
    };
    writeln!(output, "sandık açılınca ({choice}):")?;
    if !chest.is_opened_by_server {
        writeln!(output, "(anahtarla açılan kutu; sunucu bunu henüz açmıyor)")?;
    }
    let mut table = TextTable::new(["içerik", "adet", "şans", "dosyadaki değer"]);
    for row in &chest.rows {
        let content = match row.kind {
            ChestContentKind::Item => row.vnum.to_string(),
            ChestContentKind::Monster => format!("canavar {}", row.vnum),
        };
        table.add_row([content, row.count.to_string(), percent(row.chance_percent), row.server_value.to_string()]);
    }
    table.write_to(output)
}

/// A group as the file wrote it, for the groups that are no chest.
fn write_group(output: &mut dyn Write, group: &SpecialItemGroup) -> io::Result<()> {
    writeln!(output, "grup {} ({}), tür: {}", group.vnum, group.name, group.group_type.as_deref().unwrap_or("-"))?;
    let mut table = TextTable::new(["#", "içerik", "adet", "dosyadaki değer"]);
    for row in &group.rows {
        let target = match &row.target {
            SpecialItemGroupTarget::Item { vnum } => vnum.to_string(),
            SpecialItemGroupTarget::Named { name } => name.clone(),
            SpecialItemGroupTarget::Number { value } => value.to_string(),
        };
        table.add_row([row.index.to_string(), target, row.count.map(|count| count.to_string()).unwrap_or_default(), row.raw_value.map(|value| value.to_string()).unwrap_or_default()]);
    }
    table.write_to(output)
}

fn write_recipes(output: &mut dyn Write, recipes: &[CubeRecipe]) -> io::Result<()> {
    let list = |items: &[crate::formats::cube_recipes::ItemCount]| items.iter().map(|item| format!("{} x{}", item.vnum, item.count)).collect::<Vec<_>>().join(", ");
    for recipe in recipes {
        writeln!(output, "  npc {:?}: {} -> {} (altın {}, dosyadaki percent {})", recipe.npc_vnums, list(&recipe.materials), list(&recipe.rewards), recipe.gold.unwrap_or(0), recipe.raw_percent.map(|value| value.to_string()).unwrap_or_else(|| "-".to_string()))?;
    }
    Ok(())
}

#[derive(Serialize)]
struct SummaryReport {
    items: usize,
    mobs: usize,
    mobs_with_drops: usize,
    drop_rows: usize,
    unknown_drop_items: usize,
    spawn_maps: usize,
    spawning_mobs: usize,
    special_item_groups: usize,
    cube_recipes: usize,
    blend_entries: usize,
    fishing_rows: usize,
    quest_items: usize,
    load_problems: Vec<SourceProblem>,
    database: Option<String>,
    database_problem: Option<String>,
    refine_recipes: usize,
    attribute_rows: usize,
    rare_attribute_rows: usize,
    shop_offers: usize,
}

impl Report for SummaryReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        writeln!(output, "eşya / canavar        : {} / {}", self.items, self.mobs)?;
        writeln!(output, "düşürme satırı        : {} ({} canavar, {} bilinmeyen eşya adı)", self.drop_rows, self.mobs_with_drops, self.unknown_drop_items)?;
        writeln!(output, "doğma                 : {} harita, {} canavar", self.spawn_maps, self.spawning_mobs)?;
        writeln!(output, "special_item_group    : {} grup", self.special_item_groups)?;
        writeln!(output, "cube / blend / fishing: {} / {} / {}", self.cube_recipes, self.blend_entries, self.fishing_rows)?;
        writeln!(output, "görevlerde geçen eşya : {}", self.quest_items)?;
        for problem in &self.load_problems {
            writeln!(output, "okunamadı: {} ({})", problem.source, problem.message)?;
        }
        match (&self.database, &self.database_problem) {
            (Some(source), _) => writeln!(output, "veritabanı ({source}): {} yükseltme tarifi, {} + {} efsun satırı, {} satış", self.refine_recipes, self.attribute_rows, self.rare_attribute_rows, self.shop_offers),
            (None, Some(problem)) => writeln!(output, "{problem}"),
            (None, None) => Ok(()),
        }
    }
}

/// A chest an item comes out of.
#[derive(Serialize)]
struct ChestSource<'index> {
    chest_vnum: u32,
    choice: ChestChoice,
    is_opened_by_server: bool,
    #[serde(flatten)]
    row: &'index ChestRow,
}

#[derive(Serialize)]
struct ItemReport<'index> {
    vnum: u32,
    dropped_by: Vec<&'index MobDrop>,
    /// What comes out when the item is a chest.
    chest: Option<&'index Chest>,
    in_chests: Vec<ChestSource<'index>>,
    /// The groups of `special_item_group.txt` that name the item, as the file wrote them (chests or not).
    in_groups: Vec<&'index SpecialItemGroup>,
    /// The groups with the number of the item, as the file wrote them (chests or not).
    opens_groups: Vec<&'index SpecialItemGroup>,
    crafted_by: Vec<&'index CubeRecipe>,
    material_of: Vec<&'index CubeRecipe>,
    quests: Vec<&'index QuestItemReference>,
    quest_triggers: Vec<&'index QuestTrigger>,
    sold_by: Vec<ShopOffer>,
    refine_chain: Vec<RefineStep>,
    upgrade_material_of: Vec<u32>,
    attribute_set: Option<&'static str>,
    possible_bonuses: Vec<PossibleBonus>,
    database_problem: Option<String>,
}

impl Report for ItemReport<'_> {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        writeln!(output, "eşya {}", self.vnum)?;
        if !self.dropped_by.is_empty() {
            writeln!(output, "\ndüşüren canavarlar:")?;
            let drops: Vec<MobDrop> = self.dropped_by.iter().map(|drop| (*drop).clone()).collect();
            write_drops(output, &drops, "canavar", |drop| drop.mob_vnum)?;
        }
        if !self.in_chests.is_empty() {
            writeln!(output, "\niçinden çıktığı sandıklar:")?;
            let mut table = TextTable::new(["sandık", "adet", "şans"]);
            for source in &self.in_chests {
                table.add_row([source.chest_vnum.to_string(), source.row.count.to_string(), percent(source.row.chance_percent)]);
            }
            table.write_to(output)?;
        }
        let other_groups: Vec<String> = self.in_groups.iter().filter(|group| !self.in_chests.iter().any(|source| source.chest_vnum == group.vnum)).map(|group| group.vnum.to_string()).collect();
        if !other_groups.is_empty() {
            writeln!(output, "\nadının geçtiği, ama oyunda ondan çıkmadığı gruplar: {}", other_groups.join(", "))?;
        }
        if let Some(chest) = self.chest {
            writeln!(output)?;
            write_chest(output, chest)?;
        } else {
            for group in &self.opens_groups {
                writeln!(output, "\naynı numaralı grup (eşya sandık değil, sayılar dosyadaki gibi):")?;
                write_group(output, group)?;
            }
        }
        if !self.crafted_by.is_empty() {
            writeln!(output, "\nüretildiği tarifler:")?;
            write_recipes(output, &self.crafted_by.iter().map(|recipe| (*recipe).clone()).collect::<Vec<_>>())?;
        }
        if !self.material_of.is_empty() {
            writeln!(output, "\nmalzeme olduğu tarifler:")?;
            write_recipes(output, &self.material_of.iter().map(|recipe| (*recipe).clone()).collect::<Vec<_>>())?;
        }
        for reference in &self.quests {
            writeln!(output, "görev {}: {:?} ({})", reference.quest, reference.role, reference.script_path)?;
        }
        for trigger in &self.quest_triggers {
            writeln!(output, "görev tetikleyici {}: {}", trigger.quest, trigger.event)?;
        }
        for offer in &self.sold_by {
            writeln!(output, "satan NPC {} (dükkan {}), adet {}", offer.npc_vnum, offer.shop_vnum, offer.count)?;
        }
        if !self.refine_chain.is_empty() {
            writeln!(output, "\nyükseltme zinciri:")?;
            for step in &self.refine_chain {
                match &step.recipe {
                    Some(recipe) => writeln!(output, "  {} -> {}: {} Yang, prob {}, malzeme {}", step.from_vnum, step.to_vnum, recipe.cost, recipe.raw_probability, recipe.materials.iter().map(|material| format!("{} x{}", material.vnum, material.count)).collect::<Vec<_>>().join(", "))?,
                    None => writeln!(output, "  {} -> {}: tarif yok", step.from_vnum, step.to_vnum)?,
                }
            }
        }
        if !self.upgrade_material_of.is_empty() {
            writeln!(output, "\nyükseltme malzemesi olduğu eşya sayısı: {}", self.upgrade_material_of.len())?;
        }
        if let Some(set) = self.attribute_set {
            writeln!(output, "\nefsun kümesi {set}: {} olası efsun", self.possible_bonuses.len())?;
            for bonus in &self.possible_bonuses {
                writeln!(output, "  {}{}: {:?} (prob {})", bonus.apply, if bonus.rare { " [nadir]" } else { "" }, bonus.values, bonus.raw_probability)?;
            }
        }
        if let Some(problem) = &self.database_problem {
            writeln!(output, "\n{problem}")?;
        }
        Ok(())
    }
}

#[derive(Serialize)]
struct MobReport<'index> {
    vnum: u32,
    drops: &'index [MobDrop],
    spawns: &'index [MobSpawn],
    quest_triggers: Vec<&'index QuestTrigger>,
    sells: Vec<ShopOffer>,
    database_problem: Option<String>,
}

impl Report for MobReport<'_> {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        writeln!(output, "canavar {}", self.vnum)?;
        if !self.drops.is_empty() {
            writeln!(output, "\ndüşürdükleri (öldürenle aynı seviyede):")?;
            write_drops(output, self.drops, "eşya", |drop| drop.item_vnum)?;
        }
        if !self.spawns.is_empty() {
            writeln!(output, "\ndoğduğu haritalar:")?;
            let mut table = TextTable::new(["harita", "no", "kesin", "olası", "yeniden doğma (sn)"]);
            for spawn in self.spawns {
                table.add_row([spawn.map_name.clone(), spawn.map_index.map(|index| index.to_string()).unwrap_or_default(), spawn.certain_count.to_string(), spawn.possible_count.to_string(), spawn.respawn_seconds.to_string()]);
            }
            table.write_to(output)?;
        }
        for trigger in &self.quest_triggers {
            writeln!(output, "görev {}: {}", trigger.quest, trigger.event)?;
        }
        if !self.sells.is_empty() {
            writeln!(output, "\nsattıkları: {}", self.sells.iter().map(|offer| offer.item_vnum.to_string()).collect::<Vec<_>>().join(", "))?;
        }
        if let Some(problem) = &self.database_problem {
            writeln!(output, "\n{problem}")?;
        }
        Ok(())
    }
}

fn vnum_command(name: &'static str, about: &'static str) -> Command {
    Command::new(name).about(about).arg(Arg::new(VNUM_ARGUMENT).required(true).value_name("VNUM").value_parser(value_parser!(u32)).help("Numara (vnum)"))
}

impl ToolCommand for GameDataCommand {
    fn name(&self) -> &'static str {
        "game-data"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("İlişki dizini: bir eşya nereden gelir, nerede kullanılır; bir canavar ne düşürür, nerede doğar")
            .subcommand_required(true)
            .arg_required_else_help(true)
            .arg(Arg::new(NO_DATABASE_ARGUMENT).long(NO_DATABASE_ARGUMENT).global(true).action(ArgAction::SetTrue).help("Veritabanına bağlanma (yükseltme, efsun ve dükkan bilgisi atlanır)"))
            .subcommand(Command::new("summary").about("Kaynak başına kayıt sayıları, okunamayan dosyalar, veritabanı durumu"))
            .subcommand(vnum_command("item", "Bir eşyanın kaynakları ve kullanım yerleri"))
            .subcommand(vnum_command("mob", "Bir canavarın düşürdükleri ve doğduğu haritalar"))
            .after_help("Örnekler:\n  hyunasf-tools game-data summary\n  hyunasf-tools game-data item 27001\n  hyunasf-tools game-data mob 691 --no-database\n\nŞanslar sunucunun Rust kodundaki kurallarla hesaplanır (drop_tables, treasure_chests). cube, blend ve fishing\ndosyalarını Rust sunucusu henüz okumadığı için o sayılar yorumlanmadan, dosyadaki değer olarak gösterilir.")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let (name, sub_arguments) = arguments.subcommand().expect("clap requires a sub command");
        let index = GameDataIndex::load(&context.paths);
        let (database, database_problem) = load_database(sub_arguments, context);
        match name {
            "summary" => {
                let (special_item_groups, cube_recipes, blend_entries, fishing_rows) = index.file_counts();
                let (refine_recipes, attribute_rows, rare_attribute_rows, shop_offers) = database.as_ref().map(DatabaseTables::counts).unwrap_or_default();
                context.emit(&SummaryReport {
                    items: index.items.len(),
                    mobs: index.mobs.len(),
                    mobs_with_drops: index.drops.mob_count(),
                    drop_rows: index.drops.row_count(),
                    unknown_drop_items: index.drops.unknown_items.len(),
                    spawn_maps: index.spawns.map_count(),
                    spawning_mobs: index.spawns.spawning_mob_count(),
                    special_item_groups,
                    cube_recipes,
                    blend_entries,
                    fishing_rows,
                    quest_items: index.quest_item_vnums().len(),
                    load_problems: index.load_problems().to_vec(),
                    database: database.as_ref().map(|tables| tables.source.clone()),
                    database_problem,
                    refine_recipes,
                    attribute_rows,
                    rare_attribute_rows,
                    shop_offers,
                })?;
            }
            "item" => {
                let vnum = *sub_arguments.get_one::<u32>(VNUM_ARGUMENT).context("vnum gerekli")?;
                let facts = index.items.get(vnum).with_context(|| format!("{vnum} numaralı eşya yok"))?;
                let attribute_set = attribute_set_of(facts);
                context.emit(&ItemReport {
                    vnum,
                    dropped_by: index.drops.of_item(facts.vnum),
                    chest: index.chests.get(vnum),
                    in_chests: index.chests.holding(facts.vnum).into_iter().map(|(chest, row)| ChestSource { chest_vnum: chest.vnum, choice: chest.choice, is_opened_by_server: chest.is_opened_by_server, row }).collect(),
                    in_groups: index.groups_containing(vnum),
                    opens_groups: index.groups_numbered(vnum),
                    crafted_by: index.recipes_rewarding(facts.vnum),
                    material_of: index.recipes_using(facts.vnum),
                    quests: index.quest_items.of_item(facts.vnum),
                    quest_triggers: index.quest_items.triggers_of(facts.vnum),
                    sold_by: database.iter().flat_map(|tables| tables.shops_selling(facts.vnum)).cloned().collect(),
                    refine_chain: database.as_ref().map(|tables| tables.refine_chain(&index.items, facts.vnum)).unwrap_or_default(),
                    upgrade_material_of: database.iter().flat_map(|tables| tables.upgrades_using(&index.items, facts.vnum)).map(|(item, _)| item).collect(),
                    attribute_set,
                    possible_bonuses: database.as_ref().zip(attribute_set).map(|(tables, set)| tables.possible_bonuses(set)).unwrap_or_default(),
                    database_problem,
                })?;
            }
            _ => {
                let vnum = *sub_arguments.get_one::<u32>(VNUM_ARGUMENT).context("vnum gerekli")?;
                anyhow::ensure!(index.mobs.contains(vnum), "{vnum} numaralı canavar yok");
                context.emit(&MobReport {
                    vnum,
                    drops: index.drops.of_mob(vnum),
                    spawns: index.spawns.of_mob(vnum),
                    quest_triggers: index.quest_items.triggers_of(vnum),
                    sells: database.iter().flat_map(|tables| tables.offers_of_npc(vnum)).cloned().collect(),
                    database_problem,
                })?;
            }
        }
        Ok(CommandOutcome::Success)
    }
}
