//! `player` table access: loading and saving the full character row (`TPlayerTable`).
//!
//! Faithful to the original `CreatePlayerTableFromRes` / `CreatePlayerSaveQuery`, except that every
//! value is a bound parameter. Binary columns (`skill_level`, `quickslot`, `battlepass*`, `flower_event`)
//! hold the raw in-memory bytes of the C++ arrays; shorter blobs are zero padded (the original read
//! past the end of them).

use hyunasf_protocol::generated::constants::{PART_ACCE, PART_HAIR};
use hyunasf_protocol::generated::tables::PlayerTable;
use hyunasf_protocol::management::BiologistProgress;
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use sqlx::mysql::MySqlRow;
use sqlx::MySqlPool;

use super::columns::{signed, signed_or_zero, text_bytes};

/// Skill slots that count towards the sub skill point recalculation (original magic numbers).
const SKILL_CREATE_INDEX: usize = 123;
const SUB_SKILL_RULES: [(usize, u8); 5] = [(121, 20), (124, 20), (131, 10), (141, 20), (142, 20)];
/// Characters below this level have no sub skill points.
const SUB_SKILL_MINIMUM_LEVEL: u8 = 10;

/// Decodes the raw bytes of a C++ array stored in a blob column. Missing bytes read as zero.
fn decode_raw_blob<T: WireCodec>(bytes: &[u8]) -> Result<T, sqlx::Error> {
    let mut buffer = vec![0u8; T::WIRE_SIZE];
    let copied = bytes.len().min(T::WIRE_SIZE);
    buffer[..copied].copy_from_slice(&bytes[..copied]);
    T::decode(&mut &buffer[..]).map_err(|error| sqlx::Error::Decode(Box::new(error)))
}

/// Sequential column reader: the SELECT list and the decoding below must stay in the same order.
struct ColumnCursor<'row> {
    row: &'row MySqlRow,
    next: usize,
}

impl<'row> ColumnCursor<'row> {
    fn new(row: &'row MySqlRow) -> Self {
        Self { row, next: 0 }
    }

    fn advance(&mut self) -> usize {
        self.next += 1;
        self.next - 1
    }

    /// Numeric column (queried as `CAST(.. AS SIGNED)`), narrowed like the original `str_to_number`.
    fn number(&mut self) -> Result<i64, sqlx::Error> {
        signed(self.row, self.advance())
    }

    /// Nullable numeric column; NULL leaves the zero-initialised target at 0.
    fn number_or_zero(&mut self) -> Result<i64, sqlx::Error> {
        signed_or_zero(self.row, self.advance())
    }

    fn bytes(&mut self) -> Result<Vec<u8>, sqlx::Error> {
        text_bytes(self.row, self.advance())
    }
}

/// Column list shared by the SELECT; kept next to the decoder that consumes it.
fn select_statement(table: &str) -> String {
    let numbers = [
        "id", "job", "voice", "dir", "x", "y", "z", "map_index", "exit_x", "exit_y", "exit_map_index", "hp", "mp", "stamina", "random_hp", "random_sp",
        "playtime",
    ];
    let numbers_after_name = [
        "level", "level_step", "st", "ht", "dx", "iq", "exp", "stat_point", "skill_point", "sub_skill_point", "stat_reset_count", "part_base", "part_hair",
        "part_acce", "mount_vnum", "pet_vnum", "costume_armor", "costume_hair", "costume_weapon",
    ];
    let cast = |columns: &[&str]| columns.iter().map(|column| format!("CAST({column} AS SIGNED)")).collect::<Vec<_>>().join(", ");
    // Order matters: it mirrors `decode_row`.
    format!(
        "SELECT {first_numbers}, name, CAST(gold AS SIGNED), {later_numbers}, skill_level, quickslot, \
         CAST(skill_group AS SIGNED), CAST(alignment AS SIGNED), CAST(horse_level AS SIGNED), CAST(horse_riding AS SIGNED), \
         CAST(horse_hp AS SIGNED), CAST(horse_hp_droptime AS SIGNED), CAST(horse_stamina AS SIGNED), \
         CAST(UNIX_TIMESTAMP(NOW())-UNIX_TIMESTAMP(last_play) AS SIGNED), CAST(horse_skill_point AS SIGNED), \
         CAST(cheque AS SIGNED), CAST(gem AS SIGNED), battlepass, battlepass_elite, flower_event, \
         CAST(biolog_mission AS SIGNED), CAST(biolog_collected AS SIGNED), CAST(biolog_cooldown_reminder AS SIGNED), CAST(biolog_cooldown AS SIGNED) \
         FROM {table} WHERE id=?",
        first_numbers = cast(&numbers),
        later_numbers = cast(&numbers_after_name),
    )
}

/// Reads one `player` row (columns in the order produced by [`select_statement`]).
// The columns must be consumed strictly in SELECT order, so the fields are assigned one after another.
#[allow(clippy::field_reassign_with_default)]
fn decode_row(row: &MySqlRow) -> Result<PlayerTable, sqlx::Error> {
    let mut cursor = ColumnCursor::new(row);
    let mut player = PlayerTable::default();

    player.id = cursor.number()? as u32;
    player.job = cursor.number()? as u16;
    player.voice = cursor.number()? as u8;
    player.dir = cursor.number()? as u8;
    (player.x, player.y, player.z) = (cursor.number()? as i32, cursor.number()? as i32, cursor.number()? as i32);
    player.map_index = cursor.number()? as i32;
    (player.exit_x, player.exit_y, player.exit_map_index) = (cursor.number()? as i32, cursor.number()? as i32, cursor.number()? as i32);
    player.hp = cursor.number()? as i32;
    player.sp = cursor.number()? as i32; // column `mp`
    player.stamina = cursor.number()? as i16;
    player.random_hp = cursor.number()? as i16;
    player.random_sp = cursor.number()? as i16;
    player.playtime = cursor.number()? as i32;
    player.name = FixedCString::from_bytes(&cursor.bytes()?);
    player.gold = cursor.number_or_zero()? as i32; // nullable bigint
    player.level = cursor.number()? as u8;
    player.level_step = cursor.number()? as u8;
    player.st = cursor.number()? as i16;
    player.ht = cursor.number()? as i16;
    player.dx = cursor.number()? as i16;
    player.iq = cursor.number()? as i16;
    player.exp = cursor.number()? as u32;
    player.stat_point = cursor.number()? as i16;
    player.skill_point = cursor.number()? as i16;
    player.sub_skill_point = cursor.number()? as i16;
    player.stat_reset_count = cursor.number()? as i16;
    player.part_base = cursor.number()? as u8;
    player.parts[PART_HAIR as usize] = cursor.number()? as u32;
    player.parts[PART_ACCE as usize] = cursor.number()? as u32;
    player.mount_vnum = cursor.number()? as u32;
    player.pet_vnum = cursor.number()? as u32;
    player.costume_armor = cursor.number()? as u32;
    player.costume_hair = cursor.number()? as u32;
    player.costume_weapon = cursor.number()? as u32;
    player.skills = decode_raw_blob(&cursor.bytes()?)?;
    player.quickslot = decode_raw_blob(&cursor.bytes()?)?;
    player.skill_group = cursor.number()? as u8;
    player.alignment = cursor.number()? as i32;
    player.horse.level = cursor.number()? as u8;
    player.horse.riding = cursor.number()? as u8;
    player.horse.health = cursor.number()? as i16;
    player.horse.horse_health_drop_time = cursor.number()? as u32;
    player.horse.stamina = cursor.number()? as i16;
    player.logoff_interval = cursor.number()? as u32;
    player.horse_skill_point = cursor.number()? as i16;
    player.cheque = cursor.number()? as i32;
    player.gem = cursor.number()? as i32;
    player.battle_pass_data = decode_raw_blob(&cursor.bytes()?)?;
    player.battle_pass_data_elite = decode_raw_blob(&cursor.bytes()?)?;
    player.flower_event = decode_raw_blob(&cursor.bytes()?)?;
    player.biolog_actual_mission = cursor.number()? as u8;
    player.biolog_collected_items = cursor.number()? as u16;
    player.biolog_cooldown_reminder = cursor.number()? as u8;
    player.biolog_cooldown = cursor.number()? as i32;

    recalculate_sub_skill_points(&mut player);
    Ok(player)
}

/// Original "reset sub_skill_point" block of `CreatePlayerTableFromRes`: the sub skill point pool is
/// derived from the level and the sub skill levels on every load.
fn recalculate_sub_skill_points(player: &mut PlayerTable) {
    player.skills[SKILL_CREATE_INDEX].level = 0;
    player.sub_skill_point = if player.level >= SUB_SKILL_MINIMUM_LEVEL {
        let maximum_points = i16::from(player.level) - 9;
        let spent: i16 = SUB_SKILL_RULES.iter().map(|(index, cap)| i16::from(player.skills[*index].level.min(*cap))).sum();
        maximum_points - spent
    } else {
        0
    };
}

#[derive(Clone)]
pub struct PlayerRepository {
    pool: MySqlPool,
    table: String,
}

impl PlayerRepository {
    pub fn new(pool: MySqlPool, table_postfix: &str) -> Self {
        Self { pool, table: format!("player{table_postfix}") }
    }

    /// Loads a character; `None` when the id does not exist (the original answered `PLAYER_LOAD_FAILED`).
    pub async fn load(&self, player_id: u32) -> Result<Option<PlayerTable>, sqlx::Error> {
        let row = sqlx::query(&select_statement(&self.table)).bind(player_id).fetch_optional(&self.pool).await?;
        row.as_ref().map(decode_row).transpose()
    }

    /// Yang and won of a character; `None` when it does not exist.
    pub async fn money(&self, player_id: u32) -> Result<Option<(i32, i32)>, sqlx::Error> {
        let statement = format!("SELECT CAST(gold AS SIGNED), CAST(cheque AS SIGNED) FROM {} WHERE id=?", self.table);
        let row = sqlx::query(&statement).bind(player_id).fetch_optional(&self.pool).await?;
        row.map(|row| Ok((signed_or_zero(&row, 0)? as i32, signed_or_zero(&row, 1)? as i32))).transpose()
    }

    /// Sets only the money, not the time the character was played last.
    pub async fn set_money(&self, player_id: u32, gold: i32, cheque: i32) -> Result<(), sqlx::Error> {
        sqlx::query(&format!("UPDATE {} SET gold=?, cheque=? WHERE id=?", self.table)).bind(gold).bind(cheque).bind(player_id).execute(&self.pool).await?;
        Ok(())
    }

    /// How far a character is with the biologist; `None` when it does not exist.
    pub async fn biologist(&self, player_id: u32) -> Result<Option<BiologistProgress>, sqlx::Error> {
        let statement = format!("SELECT CAST(biolog_mission AS SIGNED), CAST(biolog_collected AS SIGNED), CAST(biolog_cooldown AS SIGNED) FROM {} WHERE id=?", self.table);
        let row = sqlx::query(&statement).bind(player_id).fetch_optional(&self.pool).await?;
        row.map(|row| Ok(BiologistProgress { mission: signed(&row, 0)? as u8, collected: signed(&row, 1)? as u16, ready_at: signed(&row, 2)? as i32 })).transpose()
    }

    /// Sets only the progress with the biologist, not the time the character was played last.
    pub async fn set_biologist(&self, player_id: u32, progress: BiologistProgress) -> Result<(), sqlx::Error> {
        let statement = format!("UPDATE {} SET biolog_mission=?, biolog_collected=?, biolog_cooldown=? WHERE id=?", self.table);
        sqlx::query(&statement).bind(progress.mission).bind(progress.collected).bind(progress.ready_at).bind(player_id).execute(&self.pool).await?;
        Ok(())
    }

    /// Original `CreatePlayerSaveQuery`: updates every cached-state column and stamps `last_play`.
    pub async fn save(&self, player: &PlayerTable) -> Result<(), sqlx::Error> {
        let statement = format!(
            "UPDATE {} SET job=?, voice=?, dir=?, x=?, y=?, z=?, map_index=?, exit_x=?, exit_y=?, exit_map_index=?, hp=?, mp=?, stamina=?, \
             random_hp=?, random_sp=?, playtime=?, level=?, level_step=?, st=?, ht=?, dx=?, iq=?, gold=?, exp=?, stat_point=?, skill_point=?, \
             sub_skill_point=?, stat_reset_count=?, ip=?, part_main=?, part_hair=?, part_acce=?, mount_vnum=?, pet_vnum=?, costume_armor=?, \
             costume_hair=?, costume_weapon=?, last_play=NOW(), skill_group=?, alignment=?, horse_level=?, horse_riding=?, horse_hp=?, \
             horse_hp_droptime=?, horse_stamina=?, horse_skill_point=?, cheque=?, gem=?, biolog_mission=?, biolog_collected=?, \
             biolog_cooldown_reminder=?, biolog_cooldown=?, skill_level=?, battlepass=?, battlepass_elite=?, flower_event=?, quickslot=? \
             WHERE id=?",
            self.table
        );
        sqlx::query(&statement)
            .bind(player.job)
            .bind(player.voice)
            .bind(player.dir)
            .bind(player.x)
            .bind(player.y)
            .bind(player.z)
            .bind(player.map_index)
            .bind(player.exit_x)
            .bind(player.exit_y)
            .bind(player.exit_map_index)
            .bind(player.hp)
            .bind(player.sp)
            .bind(player.stamina)
            .bind(player.random_hp)
            .bind(player.random_sp)
            .bind(player.playtime)
            .bind(player.level)
            .bind(player.level_step)
            .bind(player.st)
            .bind(player.ht)
            .bind(player.dx)
            .bind(player.iq)
            .bind(player.gold)
            .bind(player.exp)
            .bind(player.stat_point)
            .bind(player.skill_point)
            .bind(player.sub_skill_point)
            .bind(player.stat_reset_count)
            .bind(player.ip.as_bytes().to_vec())
            .bind(player.parts[hyunasf_protocol::generated::constants::PART_MAIN as usize])
            .bind(player.parts[PART_HAIR as usize])
            .bind(player.parts[PART_ACCE as usize])
            .bind(player.mount_vnum)
            .bind(player.pet_vnum)
            .bind(player.costume_armor)
            .bind(player.costume_hair)
            .bind(player.costume_weapon)
            .bind(player.skill_group)
            .bind(player.alignment)
            .bind(player.horse.level)
            .bind(player.horse.riding)
            .bind(player.horse.health)
            .bind(player.horse.horse_health_drop_time)
            .bind(player.horse.stamina)
            .bind(player.horse_skill_point)
            .bind(player.cheque)
            .bind(player.gem)
            .bind(player.biolog_actual_mission)
            .bind(player.biolog_collected_items)
            .bind(player.biolog_cooldown_reminder)
            .bind(player.biolog_cooldown)
            .bind(player.skills.to_wire_bytes())
            .bind(player.battle_pass_data.to_wire_bytes())
            .bind(player.battle_pass_data_elite.to_wire_bytes())
            .bind(player.flower_event.to_wire_bytes())
            .bind(player.quickslot.to_wire_bytes())
            .bind(player.id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/db/repository/player.rs"]
mod tests;
