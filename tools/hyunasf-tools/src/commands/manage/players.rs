//! `manage players`, `manage player` and `manage online`.

use std::collections::BTreeMap;
use std::io::{self, Write};

use anyhow::Result;
use hyunasf_management::session::ToolKind;
use clap::{Arg, ArgAction, ArgMatches, Command};
use serde::Serialize;

use super::changes::progress_text;
use super::{address, character_argument, character_of};
use crate::commands::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::management::channel::{Channel, ChannelSettings};
use crate::management::clock::unix_now;
use crate::management::database::{game_text, with_database};
use crate::management::items::OwnedItem;
use crate::management::players::{CharacterDetail, CharacterSummary, find_character, list_characters, load_character, load_map_names, race_label};
use crate::management::presence::{Presence, presence_text};
use crate::management::stack::StackSnapshot;
use crate::output::{Report, TextTable};
use crate::proto::browse::DisplayNames;
use crate::proto::kind::ProtoKind;
use crate::proto::loader::read_proto_files;
use crate::formats::proto_text::ProtoTextTable;

const SEARCH_ARGUMENT: &str = "search";
const ONLINE_ARGUMENT: &str = "online";

/// The names of the items the server's name file has.
pub(super) fn item_names(context: &ToolContext) -> Result<DisplayNames> {
    let files = read_proto_files(&context.paths.conf_directory(), ProtoKind::Item)?;
    Ok(DisplayNames::from_table(&ProtoTextTable::parse(ProtoKind::Item.names_file_name(), &files.names)))
}

pub(super) fn bonus_text(item: &OwnedItem) -> String {
    let bonuses = item.bonuses.iter().map(|bonus| format!("{} {:+}", bonus.apply.trim_start_matches("APPLY_"), bonus.value));
    let random = item.random_bonuses.iter().map(|bonus| format!("[{} {:+}]", bonus.apply.trim_start_matches("APPLY_"), bonus.value));
    bonuses.chain(random).collect::<Vec<_>>().join(", ")
}

/// "metin2_map_a1 (1)".
fn map_text(maps: &BTreeMap<i64, String>, index: i64) -> String {
    maps.get(&index).map_or_else(|| index.to_string(), |name| format!("{name} ({index})"))
}

#[derive(Serialize)]
struct CharacterListReport {
    characters: Vec<CharacterSummary>,
}

impl Report for CharacterListReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        let mut table = TextTable::new(["no", "ad", "sınıf", "seviye", "yang", "won", "lonca", "yetki", "hesap", "durum"]);
        let now = unix_now();
        for character in &self.characters {
            let account = if character.is_blocked() { format!("{} ({})", character.login, character.account_status) } else { character.login.clone() };
            table.add_row([character.id.to_string(), character.name.clone(), race_label(character.race).to_string(), character.level.to_string(), character.gold.to_string(), character.cheque.to_string(), character.guild.clone(), character.authority.clone(), account, presence_text(character.presence, now)]);
        }
        table.write_to(output)?;
        writeln!(output, "{} karakter", self.characters.len())
    }
}

pub struct PlayersCommand;

impl ToolCommand for PlayersCommand {
    fn name(&self) -> &'static str {
        "players"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Karakterleri listeler")
            .arg(Arg::new(SEARCH_ARGUMENT).value_name("METİN").help("Yalnız adında, hesabında ya da loncasında bu metin geçenler"))
            .arg(Arg::new(ONLINE_ARGUMENT).long(ONLINE_ARGUMENT).action(ArgAction::SetTrue).help("Yalnız hesabı şu an oyunda olanlar"))
            .after_help("Örnekler:\n  hyunasf-tools manage players\n  hyunasf-tools manage players anna --online")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let stack = StackSnapshot::take();
        let mut characters = with_database(&address(context)?, async |database| list_characters(database, &stack).await)?;
        if let Some(search) = arguments.get_one::<String>(SEARCH_ARGUMENT) {
            let search = search.to_lowercase();
            characters.retain(|character| [&character.name, &character.login, &character.guild].iter().any(|text| text.to_lowercase().contains(&search)));
        }
        if arguments.get_flag(ONLINE_ARGUMENT) {
            characters.retain(|character| matches!(character.presence, Presence::Online { .. }));
        }
        context.emit(&CharacterListReport { characters })?;
        Ok(CommandOutcome::Success)
    }
}

/// An item with its name.
#[derive(Serialize)]
pub(super) struct NamedItem {
    pub name: String,
    #[serde(flatten)]
    pub item: OwnedItem,
}

impl NamedItem {
    pub fn new(item: OwnedItem, names: &DisplayNames) -> Self {
        Self { name: item_name(names, item.vnum), item }
    }
}

pub(super) fn item_name(names: &DisplayNames, vnum: u32) -> String {
    // The name file is in the Turkish code page, which `DisplayNames` reads as latin1.
    let bytes: Vec<u8> = names.get(vnum).unwrap_or_default().chars().filter_map(|character| u8::try_from(u32::from(character)).ok()).collect();
    game_text(&bytes)
}

pub(super) fn write_items(output: &mut dyn Write, items: &[NamedItem]) -> io::Result<()> {
    let mut table = TextTable::new(["no", "vnum", "ad", "adet", "yer", "göz", "efsunlar", "yuvalar"]);
    for NamedItem { name, item } in items {
        let sockets = if item.sockets.iter().all(|socket| *socket == 0) { String::new() } else { item.sockets.iter().map(i32::to_string).collect::<Vec<_>>().join("/") };
        table.add_row([item.id.to_string(), item.vnum.to_string(), name.clone(), item.count.to_string(), item.place.label().to_string(), item.cell.to_string(), bonus_text(item), sockets]);
    }
    table.write_to(output)
}

#[derive(Serialize)]
struct CharacterReport {
    map: String,
    #[serde(flatten)]
    character: CharacterDetail,
    named_items: Vec<NamedItem>,
}

impl Report for CharacterReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        let (detail, summary) = (&self.character, &self.character.summary);
        writeln!(output, "{} (no {})", summary.name, summary.id)?;
        writeln!(output, "durum    : {}", presence_text(summary.presence, unix_now()))?;
        writeln!(output, "sınıf    : {}, seviye {}, deneyim {}", race_label(summary.race), summary.level, detail.experience)?;
        writeln!(output, "para     : {} Yang, {} Won", summary.gold, summary.cheque)?;
        writeln!(output, "EP       : {}", detail.cash)?;
        writeln!(output, "biyolog  : {}", progress_text(detail.biologist, &detail.biologist_missions))?;
        writeln!(output, "statü    : güç {}, canlılık {}, çeviklik {}, zeka {} (boşta {} statü, {} beceri puanı)", detail.strength, detail.vitality, detail.dexterity, detail.intelligence, detail.stat_points, detail.skill_points)?;
        writeln!(output, "yer      : {} ({}, {})", self.map, detail.x, detail.y)?;
        writeln!(output, "süre     : {} saat, son oyun {}", summary.playtime_minutes / 60, summary.last_play)?;
        writeln!(output, "lonca    : {}", if summary.guild.is_empty() { "-" } else { &summary.guild })?;
        writeln!(output, "yetki    : {}", if summary.authority.is_empty() { "oyuncu" } else { &summary.authority })?;
        writeln!(output, "hesap    : {} (no {}, durum {}, açılış {})", summary.login, summary.account_id, summary.account_status, detail.account_created)?;
        if !detail.other_characters.is_empty() {
            writeln!(output, "diğerleri: {}", detail.other_characters.join(", "))?;
        }
        writeln!(output, "\n{} eşya:", self.named_items.len())?;
        write_items(output, &self.named_items)
    }
}

pub struct PlayerCommand;

impl ToolCommand for PlayerCommand {
    fn name(&self) -> &'static str {
        "player"
    }

    fn definition(&self) -> Command {
        Command::new(self.name()).about("Bir karakter: özellikleri, hesabı, üzerindeki, envanterindeki ve deposundaki eşyalar").arg(character_argument()).after_help("Örnek:\n  hyunasf-tools manage player Anna")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let stack = StackSnapshot::take();
        let mut character = with_database(&address(context)?, async |database| {
            let id = find_character(database, character_of(arguments)).await?;
            load_character(database, &stack, id).await
        })?;
        let names = item_names(context)?;
        let named_items = std::mem::take(&mut character.items).into_iter().map(|item| NamedItem::new(item, &names)).collect();
        let map = map_text(&load_map_names(&context.paths)?, character.summary.map_index);
        context.emit(&CharacterReport { map, character, named_items })?;
        Ok(CommandOutcome::Success)
    }
}

/// A character that is in the game right now, as the running server says.
#[derive(Serialize)]
struct CharacterInGame {
    id: u32,
    name: String,
    level: u8,
    login: String,
    channel: u8,
    core: String,
    map_index: i32,
    map: String,
}

#[derive(Serialize)]
struct OnlineReport {
    characters: Vec<CharacterInGame>,
}

impl Report for OnlineReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        let mut table = TextTable::new(["no", "ad", "seviye", "hesap", "kanal", "çekirdek", "harita"]);
        for character in &self.characters {
            table.add_row([character.id.to_string(), character.name.clone(), character.level.to_string(), character.login.clone(), character.channel.to_string(), character.core.clone(), character.map.clone()]);
        }
        table.write_to(output)?;
        writeln!(output, "{} karakter oyunda", self.characters.len())
    }
}

pub struct OnlineCommand;

impl ToolCommand for OnlineCommand {
    fn name(&self) -> &'static str {
        "online"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Şu an oyundaki karakterler, kanalları ve haritalarıyla (çalışan sunucudan; yönetim kanalı açık olmalı)")
            .after_help("Örnek:\n  hyunasf-tools manage online\n\nKanal kapalıysa 'manage players --online' hesabı bağlı olanları gösterir.")
    }

    fn run(&self, _arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let maps = load_map_names(&context.paths)?;
        let characters = Channel::open(&ChannelSettings::of_stack(&context.paths, ToolKind::Tools)?)?.characters()?;
        let characters = characters
            .into_iter()
            .map(|character| CharacterInGame {
                id: character.player_id,
                name: character.character_name,
                level: character.level,
                login: character.account_name,
                channel: character.channel,
                core: character.core_name,
                map: map_text(&maps, i64::from(character.map_index)),
                map_index: character.map_index,
            })
            .collect();
        context.emit(&OnlineReport { characters })?;
        Ok(CommandOutcome::Success)
    }
}
