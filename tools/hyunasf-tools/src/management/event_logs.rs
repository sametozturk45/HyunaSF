//! The log database of the new server, `hyn_log` (schema: `src/db/scripts/mariadb/log/`, columns: `KURULUM.md` 6.1):
//! what happens in the game, what is said, and what the management tools do. The rows are written by the db service
//! (`docs/game/phase4-game-service.md` F4.27) and by the tools' own changes ([`super::audit`]). Times are UTC.

use anyhow::{Context, Result};
use hyunasf_game_service::event_log::{GOLD_FROM_GROUND, GOLD_TO_GROUND, LEFT_ON_GROUND, NO_ROOM, RESET_ALL_DATA, RUN_OUT};
use hyunasf_management::requests::ManagementFailure;
use sqlx::Row;
use sqlx::mysql::MySqlRow;

use super::channel::failure_text;
use super::database::{LogDatabase, log_database_error};
use super::game_logs::{LogEntry, LogFilter, contains_pattern, limit_of};

/// One table of the log database. Expressions name its columns with the alias `l`; they are fixed text, never input.
#[derive(Debug, Clone, Copy)]
pub struct EventTable {
    /// The table's name, also on the command line.
    pub name: &'static str,
    pub label: &'static str,
    /// The codes the rows can have, with their Turkish names.
    pub kinds: &'static [(&'static str, &'static str)],
    kind: &'static str,
    character_id: &'static str,
    character_name: &'static str,
    detail: &'static str,
    /// `item_vnum, item_count, gold_change, cheque_change`, and the other single columns; `NULL` where there is none.
    item_and_money: [&'static str; 4],
    counterpart_name: &'static str,
    counterpart_vnum: &'static str,
    character_level: &'static str,
    channel: &'static str,
    operator: &'static str,
    is_success: &'static str,
}

const NONE: &str = "NULL";
const ITEM_AND_MONEY: [&str; 4] = ["l.item_vnum", "l.item_count", "l.gold_change", "l.cheque_change"];

/// The codes of `game_event.event_type`; the ones for player shops are reserved until the server has them.
const EVENT_KINDS: &[(&str, &str)] = &[
    ("LOGIN", "Giriş"),
    ("LOGOUT", "Çıkış"),
    ("ITEM_PICKUP", "Yerden aldı"),
    ("ITEM_DROP", "Yere attı"),
    ("ITEM_LOOT", "Eşya düştü"),
    ("ITEM_USE", "Eşya kullandı"),
    ("ITEM_DELETE", "Eşya sildi"),
    ("ITEM_DESTROY", "Eşya yok oldu"),
    ("GOLD_CHANGE", "Para değişti"),
    ("TRADE_GIVE", "Ticarette verdi"),
    ("TRADE_RECEIVE", "Ticarette aldı"),
    ("NPC_SHOP_BUY", "Dükkândan aldı"),
    ("NPC_SHOP_SELL", "Dükkâna sattı"),
    ("PLAYER_SHOP_BUY", "Oyuncudan satın aldı"),
    ("PLAYER_SHOP_SELL", "Oyuncuya sattı"),
    ("SAFEBOX_PUT", "Depoya koydu"),
    ("SAFEBOX_GET", "Depodan aldı"),
    ("MALL_GET", "Nesne marketten aldı"),
    ("REFINE_SUCCESS", "Yükseltme tuttu"),
    ("REFINE_FAIL", "Yükseltme tutmadı"),
    ("ATTRIBUTE_ADD_SUCCESS", "Efsun eklendi"),
    ("ATTRIBUTE_ADD_FAIL", "Efsun tutmadı"),
    ("ATTRIBUTE_CHANGE", "Efsun değişti"),
    (LEVEL_UP, "Seviye atladı"),
    ("QUEST_REWARD", "Görev ödülü"),
    ("GM_COMMAND", "GM komutu"),
];
const LEVEL_UP: &str = "LEVEL_UP";
const CHAT_KINDS: &[(&str, &str)] = &[("TALK", "Konuşma"), ("SHOUT", "Bağırma"), ("PARTY", "Grup sohbeti"), ("GUILD", "Lonca sohbeti"), ("WHISPER", "Özel mesaj")];
const ACTION_KINDS: &[(&str, &str)] = &[
    (super::audit::GIVE_ITEM, "Eşya verildi"),
    (super::audit::REMOVE_ITEM, "Eşya silindi"),
    (super::audit::SET_MONEY, "Para değiştirildi"),
    (super::audit::EDIT_ITEM, "Eşya düzenlendi"),
    (super::audit::CHANGE_CASH, "EP değiştirildi"),
    (super::audit::SET_BIOLOGIST, "Biyolog ilerlemesi"),
    (super::audit::ACCOUNT_STATUS, "Hesap durumu"),
    ("KICK", "Oyundan atıldı"),
    ("ANNOUNCE", "Duyuru"),
    ("LIST_CHARACTERS", "Oyundakiler listelendi"),
];

pub const EVENT_TABLES: &[EventTable] = &[
    EventTable {
        name: "game_event",
        label: "Oyun olayları",
        kinds: EVENT_KINDS,
        kind: "l.event_type",
        character_id: "l.character_id",
        character_name: "l.character_name",
        detail: "l.detail",
        item_and_money: ITEM_AND_MONEY,
        counterpart_name: "l.counterpart_name",
        counterpart_vnum: "l.counterpart_vnum",
        character_level: "l.character_level",
        channel: "l.channel",
        operator: NONE,
        is_success: NONE,
    },
    EventTable {
        name: "chat_message",
        label: "Sohbet",
        kinds: CHAT_KINDS,
        kind: "l.chat_type",
        character_id: "l.character_id",
        character_name: "l.character_name",
        detail: "l.message",
        item_and_money: [NONE; 4],
        counterpart_name: "l.receiver_name",
        counterpart_vnum: NONE,
        character_level: NONE,
        channel: "l.channel",
        operator: NONE,
        is_success: NONE,
    },
    EventTable {
        name: "management_action",
        label: "Yönetim işlemleri",
        kinds: ACTION_KINDS,
        kind: "l.action_type",
        character_id: "l.target_character_id",
        character_name: "l.target_character_name",
        detail: "l.detail",
        item_and_money: ITEM_AND_MONEY,
        counterpart_name: NONE,
        counterpart_vnum: NONE,
        character_level: NONE,
        channel: NONE,
        operator: "l.operator_name",
        is_success: "l.is_success",
    },
];

/// The Turkish name of a code of any of the tables.
pub fn kind_label(code: &str) -> Option<&'static str> {
    EVENT_TABLES.iter().flat_map(|table| table.kinds).find(|(known, _)| *known == code).map(|(_, label)| *label)
}

impl EventTable {
    /// The statement; its parameters are bound in the order of [`EventTable::read`].
    fn statement(&self, filter: &LogFilter) -> String {
        let kind = format!("CONVERT({} USING utf8mb4)", self.kind);
        let texts = [self.character_name, &kind, self.detail, self.counterpart_name, self.operator];
        let [vnum, count, gold, cheque] = self.item_and_money;
        let numbers = [self.character_id, vnum, count, gold, cheque, self.counterpart_vnum, self.character_level, self.channel, self.is_success];
        let columns = ["CAST(l.event_date AS CHAR)".to_string()].into_iter().chain(texts.iter().map(|text| if *text == NONE { "CAST(NULL AS CHAR)".to_string() } else { (*text).to_string() })).chain(numbers.iter().map(|number| format!("CAST({number} AS SIGNED)")));

        let mut conditions = Vec::new();
        if filter.character.is_some() {
            conditions.push(format!("{} = ?", self.character_id));
        }
        if filter.kind.is_some() {
            conditions.push(format!("{} = ?", self.kind));
        }
        if filter.days.is_some() {
            conditions.push("l.event_date >= UTC_TIMESTAMP(3) - INTERVAL ? DAY".to_string());
        }
        if !filter.text.trim().is_empty() {
            let likes: Vec<String> = texts.iter().filter(|text| **text != NONE).map(|text| format!("{text} LIKE ?")).collect();
            conditions.push(format!("({})", likes.join(" OR ")));
        }
        let condition = if conditions.is_empty() { String::new() } else { format!(" WHERE {}", conditions.join(" AND ")) };
        format!("SELECT {} FROM {} l{condition} ORDER BY l.event_date DESC, l.id DESC LIMIT {}", columns.collect::<Vec<_>>().join(", "), self.name, limit_of(filter))
    }

    /// The newest rows that match, newest first.
    pub async fn read(&self, database: &LogDatabase, filter: &LogFilter) -> Result<Vec<LogEntry>> {
        let statement = self.statement(filter);
        let mut query = sqlx::query(&statement);
        if let Some(character) = &filter.character {
            query = query.bind(character.id);
        }
        if let Some(kind) = &filter.kind {
            query = query.bind(kind);
        }
        if let Some(days) = filter.days {
            query = query.bind(days);
        }
        if !filter.text.trim().is_empty() {
            let pattern = contains_pattern(filter.text.trim());
            for _ in 0..statement.matches(" LIKE ?").count() {
                query = query.bind(pattern.clone());
            }
        }
        let rows = query.fetch_all(&database.pool).await.map_err(log_database_error).with_context(|| format!("{} tablosu okunamadı", self.name))?;
        rows.iter().map(entry_of).collect()
    }

    pub async fn count(&self, database: &LogDatabase) -> Result<u64> {
        let statement = format!("SELECT COUNT(*) FROM {}", self.name);
        let count: i64 = sqlx::query_scalar(&statement).fetch_one(&database.pool).await.map_err(log_database_error).with_context(|| format!("{} tablosu okunamadı", self.name))?;
        Ok(count as u64)
    }
}

/// A row in the column order of [`EventTable::statement`].
fn entry_of(row: &MySqlRow) -> Result<LogEntry> {
    let text = |position: usize| row.try_get::<Option<String>, _>(position);
    let number = |position: usize| row.try_get::<Option<i64>, _>(position);
    let small = |position: usize| -> Result<Option<u32>> { Ok(number(position)?.map(u32::try_from).transpose()?) };
    let time = text(0)?.unwrap_or_default();
    Ok(LogEntry {
        // To the second, as the original server's tables have it.
        time: time.split_once('.').map_or(time.clone(), |(seconds, _)| seconds.to_string()),
        character: text(1)?.unwrap_or_default(),
        action: text(2)?.unwrap_or_default(),
        detail: text(3)?.unwrap_or_default(),
        counterpart: text(4)?,
        operator: text(5)?,
        character_id: small(6)?.unwrap_or(0),
        vnum: small(7)?.unwrap_or(0),
        count: small(8)?,
        gold_change: number(9)?,
        cheque_change: number(10)?,
        counterpart_vnum: small(11)?,
        character_level: small(12)?,
        channel: small(13)?,
        is_success: number(14)?.map(|is_success| is_success != 0),
    })
}

/// The refusals of the server that are always the same sentence; the log has them in the server's words.
const PLAIN_FAILURES: [ManagementFailure; 12] = [
    ManagementFailure::UnknownCharacter,
    ManagementFailure::CharacterBusy,
    ManagementFailure::NotInGame,
    ManagementFailure::NotStackable,
    ManagementFailure::EmptyBonus,
    ManagementFailure::BonusesOnStack,
    ManagementFailure::NoRoom,
    ManagementFailure::ItemNotFound,
    ManagementFailure::NothingToDo,
    ManagementFailure::NoGameCore,
    ManagementFailure::OutcomeUnknown,
    ManagementFailure::Internal,
];

/// The `detail` of an entry for people: codes and the server's sentences in Turkish, everything else as it is.
fn detail_text(entry: &LogEntry) -> String {
    let detail = entry.detail.as_str();
    let named = [(NO_ROOM, "envanterde yer yoktu"), (LEFT_ON_GROUND, "yerde kaldı"), (RESET_ALL_DATA, "karakter sıfırlandı"), (RUN_OUT, "süresi doldu"), (GOLD_FROM_GROUND, "yerden alındı"), (GOLD_TO_GROUND, "yere atıldı")];
    if let Some((_, text)) = named.iter().find(|(code, _)| *code == detail) {
        return (*text).to_string();
    }
    if entry.action == "LOGOUT" && let Some(seconds) = detail.strip_suffix(" s").and_then(|seconds| seconds.parse::<u64>().ok()) {
        return format!("oyunda {} dakika kaldı", seconds / 60);
    }
    if entry.is_success == Some(false) && let Some((failure, rest)) = PLAIN_FAILURES.iter().find_map(|failure| Some((failure, detail.strip_prefix(&failure.to_string())?))) {
        return format!("{}{rest}", failure_text(failure));
    }
    detail.to_string()
}

/// Everything an entry says besides time, character, kind and item, in one line. `creature_name` names an NPC or
/// monster by its vnum.
pub fn entry_text(entry: &LogEntry, creature_name: impl Fn(u32) -> String) -> String {
    let mut parts = Vec::new();
    if entry.is_success == Some(false) {
        parts.push("Reddedildi".to_string());
    }
    if let Some(count) = entry.count.filter(|count| *count > 1) {
        parts.push(format!("{count} adet"));
    }
    for (change, currency) in [(entry.gold_change, "Yang"), (entry.cheque_change, "Won")] {
        if let Some(change) = change {
            parts.push(format!("{}{} {currency}", if change < 0 { "-" } else { "+" }, grouped(change.unsigned_abs())));
        }
    }
    if entry.action == LEVEL_UP && let Some(level) = entry.character_level {
        parts.push(format!("Seviye {level}"));
    }
    parts.extend(entry.counterpart.as_ref().map(|name| format!("karşı taraf {name}")));
    parts.extend(entry.counterpart_vnum.map(creature_name));
    parts.push(detail_text(entry));
    parts.extend(entry.channel.map(|channel| format!("kanal {channel}")));
    parts.extend(entry.operator.as_ref().map(|name| format!("yapan {name}")));
    parts.retain(|part| !part.is_empty());
    parts.join(" · ")
}

/// `1234567` as `1.234.567`.
fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (position, digit) in digits.chars().enumerate() {
        if position > 0 && (digits.len() - position).is_multiple_of(3) {
            text.push('.');
        }
        text.push(digit);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::super::game_logs::CharacterFilter;
    use super::*;
    use hyunasf_protocol::game_events::{ChatRecordKind, GameEventKind};
    use hyunasf_protocol::message_codec::MessageCodec;

    #[test]
    fn everything_the_server_writes_has_a_name() {
        let events: Vec<&str> = (0..=u8::MAX).filter_map(|number| GameEventKind::from_message_bytes(&[number]).ok()).map(GameEventKind::code).collect();
        let chats: Vec<&str> = (0..=u8::MAX).filter_map(|number| ChatRecordKind::from_message_bytes(&[number]).ok()).map(ChatRecordKind::code).collect();
        assert!(events.len() >= 19 && !chats.is_empty(), "the codes are read from the protocol");
        assert!(events.iter().all(|code| EVENT_KINDS.iter().any(|(known, _)| known == code)));
        assert!(chats.iter().all(|code| CHAT_KINDS.iter().any(|(known, _)| known == code)));
        assert_eq!((kind_label("ITEM_LOOT"), kind_label("KICK"), kind_label("NEVER_HEARD")), (Some("Eşya düştü"), Some("Oyundan atıldı"), None));
    }

    #[test]
    fn filters_become_bound_conditions() {
        let all = LogFilter { character: Some(CharacterFilter { id: 3, name: "anna".to_string() }), text: "x'y".to_string(), limit: 0, kind: Some("TALK".to_string()), days: Some(7) };
        for (table, searched) in EVENT_TABLES.iter().zip([4, 4, 4]) {
            let statement = table.statement(&all);
            assert_eq!(statement.matches('?').count(), 3 + searched, "{}", table.name);
            assert!(!statement.contains("x'y") && !statement.contains("NULL LIKE") && statement.ends_with("LIMIT 1"));
            assert!(!table.statement(&LogFilter::default()).contains("WHERE"));
        }
    }

    #[test]
    fn an_entry_is_told_in_one_line() {
        let mob = |vnum: u32| format!("#{vnum}");
        let sale = LogEntry { action: "NPC_SHOP_SELL".to_string(), count: Some(5), gold_change: Some(1_234_567), cheque_change: Some(-2), counterpart_vnum: Some(9001), channel: Some(1), ..LogEntry::default() };
        assert_eq!(entry_text(&sale, mob), "5 adet · +1.234.567 Yang · -2 Won · #9001 · kanal 1");
        let refused = LogEntry { action: "GIVE_ITEM".to_string(), is_success: Some(false), detail: format!("{}; stones 28030", ManagementFailure::NoRoom), operator: Some("anna".to_string()), ..LogEntry::default() };
        assert_eq!(entry_text(&refused, mob), "Reddedildi · Envanterde bu eşyaya yer yok.; stones 28030 · yapan anna");
        let logout = LogEntry { action: "LOGOUT".to_string(), detail: "125 s".to_string(), ..LogEntry::default() };
        assert_eq!(entry_text(&logout, mob), "oyunda 2 dakika kaldı");
        assert_eq!(entry_text(&LogEntry { detail: RUN_OUT.to_string(), ..LogEntry::default() }, mob), "süresi doldu");
        assert_eq!(entry_text(&LogEntry { action: LEVEL_UP.to_string(), character_level: Some(31), ..LogEntry::default() }, mob), "Seviye 31");
    }
}
