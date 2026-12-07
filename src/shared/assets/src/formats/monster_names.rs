//! The names the client shows above monsters, stones and other non-player actors: vnum -> translated name, read
//! from `locale/<language>/mob_proto`. The server does not send these names; the original client looks them up in
//! its own table too (`CPythonNonPlayer::GetName`, used by `CPythonNetworkStream::RecvCharacterAdditionalInfo` and
//! the character append packets). The same table says how strong a monster is ([`MonsterStanding`]), which the
//! server does not send either (`CPythonNonPlayer::GetMonsterLevel`, `GetMonsterGrade`), and what kind of actor
//! each one is (`bType`), which the client needs for those it has not met yet (the marks of the area map).

use std::collections::HashMap;

use anyhow::{Context, Result};

use super::client_proto::ClientMobTable;
use super::code_page::CodePage;
use crate::client_pack::PackCollection;
use crate::client_pack::keys::MOB_PROTO_KEY;

/// How strong a monster is, as the client's table has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonsterStanding {
    pub level: u8,
    /// From 0 (the weakest sort) upwards: pawn, strong pawn, knight, strong knight, boss, king.
    pub rank: u8,
}

/// Vnum -> the name players see, and how strong the monster is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MonsterNameTable {
    names: HashMap<u32, String>,
    standings: HashMap<u32, MonsterStanding>,
    /// The `CHAR_TYPE_*` number of every record.
    actor_types: HashMap<u32, u8>,
}

impl MonsterNameTable {
    /// Takes the translated name of every record; a vnum listed twice keeps its last name (as the client's map
    /// insert order does) and records without a name are left out.
    pub fn new(mob_table: &ClientMobTable, code_page: CodePage) -> Self {
        let names = mob_table.records().filter(|record| !record.name_bytes().is_empty()).map(|record| (record.vnum(), code_page.decode(record.name_bytes()))).collect();
        let standings = mob_table.records().map(|record| (record.vnum(), MonsterStanding { level: record.level(), rank: record.rank() })).collect();
        let actor_types = mob_table.records().map(|record| (record.vnum(), record.actor_type())).collect();
        Self { names, standings, actor_types }
    }

    /// Reads the table of `language` (the locale folder: `tr`, `en`, ...) from the packs.
    pub fn from_packs(packs: &PackCollection, language: &str) -> Result<Self> {
        let mob_table_path = format!("locale/{language}/mob_proto");
        let mob_table = ClientMobTable::decode(&packs.read(&mob_table_path)?, &MOB_PROTO_KEY).with_context(|| format!("'{mob_table_path}' okunamadı"))?;
        Ok(Self::new(&mob_table, CodePage::for_language_code(language)))
    }

    /// The name of the monster / NPC `vnum`, when the table has one.
    pub fn get(&self, vnum: u32) -> Option<&str> {
        self.names.get(&vnum).map(String::as_str)
    }

    /// How strong the monster / NPC `vnum` is, when the table lists it.
    pub fn standing(&self, vnum: u32) -> Option<MonsterStanding> {
        self.standings.get(&vnum).copied()
    }

    /// What kind of actor `vnum` is (a `CHAR_TYPE_*` number), when the table lists it.
    pub fn actor_type(&self, vnum: u32) -> Option<u8> {
        self.actor_types.get(&vnum).copied()
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/assets/formats/monster_names.rs"]
mod tests;
