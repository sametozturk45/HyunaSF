//! Accounts and characters as the database has them. Reads only; [`super::changes`] changes them.
//!
//! What the server last stored is shown: of a character in the game the values may be a few minutes old.

use std::collections::BTreeMap;

use anyhow::{Context, Result, bail};
use hyunasf_db_service::repository::boot::BootRepository;
use hyunasf_db_service::repository::item::ItemRepository;
use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_game_service::dragon_soul_table::DragonSoulTable;
use hyunasf_game_service::item_apply_random::ItemApplyRandomTable;
use hyunasf_proto::item_proto::{ItemProtoSources, load_item_proto};
use serde::Serialize;
use sqlx::mysql::MySqlRow;

use super::biologist::{BiologistMission, BiologistProgress};
use super::clock::unix_now;
use super::database::{ManagementDatabase, game_bytes, number, text};
use super::items::OwnedItem;
use super::placement::item_tables;
use super::presence::Presence;
use super::stack::StackSnapshot;
use crate::context::DataPaths;
use crate::formats::latin1::decode_latin1;
use crate::game_data::spawns::parse_map_index;

/// `account.status` of an account that may log in; every other text is shown to the player as the refusal.
pub const STATUS_OPEN: &str = "OK";
/// What the tools write to close an account (the client knows this refusal: "BLOCK").
pub const STATUS_BLOCKED: &str = "BLOCK";

/// Races in the order of `player.job`: the four classes twice (men and women alternating) and the wolfman.
const RACE_NAMES: [&str; 9] = ["Savaşçı (erkek)", "Ninja (kadın)", "Sura (erkek)", "Şaman (kadın)", "Savaşçı (kadın)", "Ninja (erkek)", "Sura (kadın)", "Şaman (erkek)", "Lycan"];

pub fn race_label(race: u8) -> &'static str {
    RACE_NAMES.get(usize::from(race)).copied().unwrap_or("Bilinmeyen")
}

/// One character as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CharacterSummary {
    pub id: u32,
    pub name: String,
    pub race: u8,
    pub level: u32,
    pub gold: i64,
    pub cheque: i64,
    pub playtime_minutes: i64,
    pub map_index: i64,
    /// The server's clock, `2026-12-24 16:55:19`.
    pub last_play: String,
    pub guild: String,
    pub account_id: u32,
    pub login: String,
    pub account_status: String,
    /// The game master rank, empty for a player.
    pub authority: String,
    /// Presence of the account.
    pub presence: Presence,
}

impl CharacterSummary {
    /// Characters outlive a deleted account: nobody can play them.
    pub fn has_account(&self) -> bool {
        !self.login.is_empty()
    }

    /// Whether the account exists but may not log in.
    pub fn is_blocked(&self) -> bool {
        self.has_account() && self.account_status != STATUS_OPEN
    }
}

/// A character with what only its own page shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CharacterDetail {
    pub summary: CharacterSummary,
    pub experience: i64,
    pub health: i64,
    pub mana: i64,
    pub strength: i64,
    pub vitality: i64,
    pub dexterity: i64,
    pub intelligence: i64,
    pub stat_points: i64,
    pub skill_points: i64,
    pub skill_group: i64,
    pub alignment: i64,
    pub horse_level: i64,
    pub x: i64,
    pub y: i64,
    pub account_created: String,
    /// The account's item shop money, "EP" to the players.
    pub cash: i64,
    pub biologist: BiologistProgress,
    pub biologist_missions: Vec<BiologistMission>,
    /// The names of the account's other characters.
    pub other_characters: Vec<String>,
    /// Left out of the JSON when empty (the command lists them with their names instead).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<OwnedItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GameMaster {
    pub character: String,
    pub authority: String,
}

/// One server wide rate (`priv_settings`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ServerRate {
    /// `PLAYER`, `GUILD` or `EMPIRE`.
    pub scope: String,
    pub scope_id: u32,
    pub rate: &'static str,
    pub percent: i64,
    pub until: String,
}

/// How many rows the player database holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct PopulationCounts {
    pub accounts: i64,
    pub characters: i64,
    pub items: i64,
    pub guilds: i64,
}

fn rate_label(kind: i64) -> &'static str {
    match kind {
        1 => "Eşya düşürme",
        2 => "Yang düşürme",
        3 => "On katı Yang düşürme",
        4 => "Deneyim",
        _ => "Bilinmeyen",
    }
}

const SUMMARY_COLUMNS: &str = "CAST(p.id AS SIGNED), p.name, CAST(p.job AS SIGNED), CAST(p.level AS SIGNED), CAST(p.gold AS SIGNED), CAST(p.cheque AS SIGNED), CAST(p.playtime AS SIGNED), CAST(p.map_index AS SIGNED), \
     CAST(p.last_play AS CHAR), COALESCE((SELECT g.name FROM {guild_member} m JOIN {guild} g ON g.id = m.guild_id WHERE m.pid = p.id LIMIT 1), ''), CAST(p.account_id AS SIGNED), COALESCE(a.login, ''), COALESCE(a.status, ''), \
     CAST(COALESCE(UNIX_TIMESTAMP(a.last_play), 0) AS SIGNED), COALESCE((SELECT CAST(gm.mAuthority AS CHAR) FROM {gmlist} gm WHERE gm.mName = p.name LIMIT 1), '')";
/// How many columns [`SUMMARY_COLUMNS`] selects; the detail's own follow.
const SUMMARY_COLUMN_COUNT: usize = 15;

/// `SELECT <summary columns><more> FROM player ... <rest>`.
fn character_query(database: &ManagementDatabase, more_columns: &str, rest: &str) -> String {
    let columns = SUMMARY_COLUMNS
        .replace("{guild_member}", &database.player_table("guild_member"))
        .replace("{guild}", &database.player_table("guild"))
        .replace("{gmlist}", &database.common_table("gmlist"));
    format!("SELECT {columns}{more_columns} FROM {} p LEFT JOIN {} a ON a.id = p.account_id {rest}", database.player_table("player"), database.account_table("account"))
}

fn summary_of(row: &MySqlRow, stack: &StackSnapshot) -> Result<CharacterSummary> {
    let login = text(row, 11)?;
    let presence = stack.presence.presence_of(&login, number(row, 13)?, unix_now());
    Ok(CharacterSummary {
        id: number(row, 0)? as u32,
        name: text(row, 1)?,
        race: number(row, 2)? as u8,
        level: number(row, 3)? as u32,
        gold: number(row, 4)?,
        cheque: number(row, 5)?,
        playtime_minutes: number(row, 6)?,
        map_index: number(row, 7)?,
        last_play: text(row, 8)?,
        guild: text(row, 9)?,
        account_id: number(row, 10)? as u32,
        login,
        account_status: text(row, 12)?,
        authority: text(row, 14)?,
        presence,
    })
}

/// Every character, by name.
pub async fn list_characters(database: &ManagementDatabase, stack: &StackSnapshot) -> Result<Vec<CharacterSummary>> {
    let rows = sqlx::query(&character_query(database, "", "ORDER BY p.name")).fetch_all(&database.pool).await.context("karakterler okunamadı")?;
    rows.iter().map(|row| summary_of(row, stack)).collect()
}

/// The id of the character called `name_or_id`; a name wins over a number.
pub async fn find_character(database: &ManagementDatabase, name_or_id: &str) -> Result<u32> {
    let statement = format!("SELECT CAST(id AS SIGNED) FROM {} WHERE name = CONVERT(? USING latin1) OR id = ? ORDER BY name = CONVERT(? USING latin1) DESC LIMIT 1", database.player_table("player"));
    let name = game_bytes(name_or_id.trim());
    let id = name_or_id.trim().parse::<u32>().unwrap_or(0); // no character has the id 0
    let row = sqlx::query(&statement).bind(name.clone()).bind(id).bind(name).fetch_optional(&database.pool).await.context("karakter aranamadı")?;
    match row {
        Some(row) => Ok(number(&row, 0)? as u32),
        None => bail!("'{name_or_id}' adında ya da numarasında bir karakter yok"),
    }
}

pub(super) async fn load_summary(database: &ManagementDatabase, stack: &StackSnapshot, character_id: u32) -> Result<CharacterSummary> {
    let row = sqlx::query(&character_query(database, "", "WHERE p.id = ?")).bind(character_id).fetch_optional(&database.pool).await.context("karakter okunamadı")?;
    summary_of(&row.with_context(|| format!("{character_id} numaralı karakter yok"))?, stack)
}

/// A character with its items, those in the account's storage included.
pub async fn load_character(database: &ManagementDatabase, stack: &StackSnapshot, character_id: u32) -> Result<CharacterDetail> {
    let more: String = ["p.exp", "p.hp", "p.mp", "p.st", "p.ht", "p.dx", "p.iq", "p.stat_point", "p.skill_point", "p.skill_group", "p.alignment", "p.horse_level", "p.x", "p.y", "a.cash", "p.biolog_mission", "p.biolog_collected", "p.biolog_cooldown"].iter().map(|column| format!(", CAST({column} AS SIGNED)")).collect();
    let statement = character_query(database, &format!("{more}, CAST(a.create_time AS CHAR)"), "WHERE p.id = ?");
    let row = sqlx::query(&statement).bind(character_id).fetch_optional(&database.pool).await.context("karakter okunamadı")?;
    let row = row.with_context(|| format!("{character_id} numaralı karakter yok"))?;
    let summary = summary_of(&row, stack)?;
    let value = |offset: usize| number(&row, SUMMARY_COLUMN_COUNT + offset);

    let others = format!("SELECT name FROM {} WHERE account_id = ? AND id <> ? ORDER BY name", database.player_table("player"));
    let others = sqlx::query(&others).bind(summary.account_id).bind(character_id).fetch_all(&database.pool).await.context("hesabın karakterleri okunamadı")?;

    let repository = ItemRepository::new(database.pool.clone(), &database.table_postfix);
    let mut rows = repository.load_for_owner(character_id).await.context("eşyalar okunamadı")?;
    for window in ["SAFEBOX", "MALL"] {
        rows.extend(repository.load_for_window(summary.account_id, window).await.context("depo okunamadı")?);
    }
    let mut items: Vec<OwnedItem> = rows.iter().map(OwnedItem::from_row).collect();
    items.sort_by_key(|item| (item.place, item.cell));

    Ok(CharacterDetail {
        experience: value(0)?,
        health: value(1)?,
        mana: value(2)?,
        strength: value(3)?,
        vitality: value(4)?,
        dexterity: value(5)?,
        intelligence: value(6)?,
        stat_points: value(7)?,
        skill_points: value(8)?,
        skill_group: value(9)?,
        alignment: value(10)?,
        horse_level: value(11)?,
        x: value(12)?,
        y: value(13)?,
        cash: value(14)?,
        biologist: BiologistProgress { mission: value(15)? as u8, collected: value(16)? as u16, ready_at: value(17)? },
        biologist_missions: load_biologist_missions(database).await?,
        account_created: text(&row, SUMMARY_COLUMN_COUNT + 18)?,
        other_characters: others.iter().map(|row| text(row, 0)).collect::<Result<_>>()?,
        items,
        summary,
    })
}

pub async fn load_biologist_missions(database: &ManagementDatabase) -> Result<Vec<BiologistMission>> {
    // The repository reads this table from its first pool only.
    let repository = BootRepository::new(database.pool.clone(), database.pool.clone(), database.table_postfix.clone());
    let missions = repository.load_biolog_missions().await.context("biyolog görevleri okunamadı")?;
    Ok(missions.iter().map(BiologistMission::from_row).collect())
}

pub async fn list_game_masters(database: &ManagementDatabase) -> Result<Vec<GameMaster>> {
    let statement = format!("SELECT mName, CAST(mAuthority AS CHAR) FROM {} ORDER BY mAuthority+0, mName", database.common_table("gmlist"));
    let rows = sqlx::query(&statement).fetch_all(&database.pool).await.context("GM listesi okunamadı")?;
    rows.iter().map(|row| Ok(GameMaster { character: text(row, 0)?, authority: text(row, 1)? })).collect()
}

pub async fn list_rates(database: &ManagementDatabase) -> Result<Vec<ServerRate>> {
    let statement = format!("SELECT CAST(priv_type AS CHAR), CAST(id AS SIGNED), CAST(type AS SIGNED), CAST(value AS SIGNED), CAST(duration AS CHAR) FROM {} ORDER BY priv_type, id, type", database.common_table("priv_settings"));
    let rows = sqlx::query(&statement).fetch_all(&database.pool).await.context("oranlar okunamadı")?;
    rows.iter().map(|row| Ok(ServerRate { scope: text(row, 0)?, scope_id: number(row, 1)? as u32, rate: rate_label(number(row, 2)?), percent: number(row, 3)?, until: text(row, 4)? })).collect()
}

pub async fn count_population(database: &ManagementDatabase) -> Result<PopulationCounts> {
    let count = |table: String| format!("(SELECT COUNT(*) FROM {table})");
    let statement = format!("SELECT {}, {}, {}, {}", count(database.account_table("account")), count(database.player_table("player")), count(database.player_table("item")), count(database.player_table("guild")));
    let row = sqlx::query(&statement).fetch_one(&database.pool).await.context("sayılar okunamadı")?;
    Ok(PopulationCounts { accounts: number(&row, 0)?, characters: number(&row, 1)?, items: number(&row, 2)?, guilds: number(&row, 3)? })
}

/// The tables a new item is made with, from the files the server reads.
pub fn load_gift_tables(paths: &DataPaths) -> Result<BootTables> {
    let read = |path: std::path::PathBuf| std::fs::read(&path).with_context(|| format!("{} okunamadı", path.display()));
    let proto = read(paths.conf_directory().join("item_proto.txt"))?;
    let names = read(paths.conf_directory().join("item_names.txt"))?;
    let set = load_item_proto(&ItemProtoSources { proto: &proto, names: &names, language_names: &[] }).context("item_proto.txt okunamadı")?;
    let mut tables = item_tables(set.items);
    let random = read(paths.locale_directory().join("item_apply_random.txt"))?;
    tables.item_apply_random = std::sync::Arc::new(ItemApplyRandomTable::parse(&decode_latin1(&random)).context("item_apply_random.txt okunamadı")?);
    let dragon_soul = read(paths.locale_directory().join("dragon_soul_table.txt"))?;
    tables.dragon_soul = std::sync::Arc::new(DragonSoulTable::parse(&dragon_soul).context("dragon_soul_table.txt okunamadı")?);
    Ok(tables)
}

/// The folder name of every map by its number.
pub fn load_map_names(paths: &DataPaths) -> Result<BTreeMap<i64, String>> {
    let path = paths.locale_directory().join("map/index");
    let index = std::fs::read(&path).with_context(|| format!("{} okunamadı", path.display()))?;
    Ok(parse_map_index(&decode_latin1(&index)).into_iter().map(|(name, number)| (i64::from(number), name)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summary_columns_are_counted() {
        // Top level commas only: the functions' own are inside brackets.
        let mut depth = 0;
        let commas = SUMMARY_COLUMNS.chars().filter(|character| {
            match character {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
            *character == ',' && depth == 0
        });
        assert_eq!(commas.count() + 1, SUMMARY_COLUMN_COUNT);
    }
}
