//! Every log there is as one kind of entry: when, who, what, details.
//!
//! * the log database of the new server ([`super::event_logs`]): what happens now;
//! * the tables of the original server's log database ([`OLD_TABLES`]): its old rows, and what the tools noted while the
//!   new database was not installed ([`super::audit`]). Nothing else writes them any more.
//!
//! [`OLD_TABLES`] describes each table with SQL expressions (fixed text, never user input); the filters are bound.

use anyhow::{Context, Result, ensure};
use serde::Serialize;

use super::audit::OLD_TABLE_PREFIX;
use super::database::{DatabaseAddress, LogDatabaseMissing, ManagementDatabase, game_bytes, number, text, with_database, with_log_database};
use super::event_logs::{EVENT_TABLES, EventTable, kind_label};

/// Most entries one query returns.
pub const MAXIMUM_ENTRIES: u32 = 5000;
/// A text is searched by looking at every row, so without any other condition only the newest so many days are.
pub const TEXT_SEARCH_DAYS: u32 = 7;

/// Who a row is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Subject {
    /// A character id; the name comes from the player table.
    CharacterId(&'static str),
    /// The table keeps the name itself.
    Name { name: &'static str, id: Option<&'static str> },
    Nobody,
}

/// One table of the original server's log database. Expressions name its columns with the alias `l`.
#[derive(Debug, Clone, Copy)]
pub struct LogTable {
    /// The name on the command line, which is the table's name.
    pub name: &'static str,
    pub label: &'static str,
    time: &'static str,
    subject: Subject,
    /// A code; see [`action_label`].
    action: &'static str,
    detail: &'static str,
    vnum: Option<&'static str>,
}

/// Every readable table of the original server, the fullest ones first.
pub const OLD_TABLES: &[LogTable] = &[
    LogTable { name: "log", label: "Oyun olayları", time: "l.time", subject: Subject::CharacterId("l.who"), action: "l.how", detail: "l.hint", vnum: Some("l.vnum") },
    LogTable { name: "command_log", label: "GM komutları", time: "l.date", subject: Subject::Name { name: "l.username", id: None }, action: "'GM_COMMAND'", detail: "CONCAT('/', l.command)", vnum: None },
    LogTable { name: "ikarusshop_log", label: "Oyuncu dükkânları", time: "l.datetime", subject: Subject::CharacterId("l.who"), action: "l.what", detail: "CONCAT_WS(' ', IF(l.extra='', NULL, l.extra), IF(l.count=0, NULL, CONCAT('x', l.count)), IF(l.yang=0, NULL, CONCAT(l.yang, ' Yang')), IF(l.cheque=0, NULL, CONCAT(l.cheque, ' Won')))", vnum: Some("l.vnum") },
    LogTable { name: "levellog", label: "Seviye atlama", time: "l.time", subject: Subject::Name { name: "l.name", id: Some("l.pid") }, action: "'LEVEL_UP'", detail: "CONCAT('Seviye ', l.level)", vnum: None },
    LogTable { name: "refinelog", label: "Yükseltme", time: "l.time", subject: Subject::CharacterId("l.pid"), action: "IF(l.is_success, 'REFINE SUCCESS', 'REFINE FAIL')", detail: "CONCAT_WS(' ', l.item_name, l.setType)", vnum: None },
    LogTable { name: "goldlog", label: "Yang hareketleri", time: "CONCAT(l.date, ' ', l.time)", subject: Subject::CharacterId("l.pid"), action: "l.how", detail: "CONCAT_WS(' ', l.what, l.hint)", vnum: None },
    LogTable { name: "chat_log", label: "Sohbet", time: "l.`when`", subject: Subject::Name { name: "l.who_name", id: Some("l.who_id") }, action: "'CHAT'", detail: "CONCAT_WS(' ', IF(l.whom_name='', NULL, CONCAT('> ', l.whom_name, ':')), l.msg)", vnum: None },
    LogTable { name: "shout_log", label: "Bağırma", time: "l.time", subject: Subject::Nobody, action: "'SHOUT'", detail: "l.text", vnum: None },
    LogTable { name: "loginlog2", label: "Oturumlar", time: "l.login_time", subject: Subject::CharacterId("l.pid"), action: "'SESSION'", detail: "CONCAT('Kanal ', l.channel, ', ', l.playtime)", vnum: None },
    LogTable { name: "quest_reward_log", label: "Görev ödülleri", time: "l.time", subject: Subject::CharacterId("l.pid"), action: "'QUEST_REWARD'", detail: "CONCAT_WS(' ', l.quest_name, l.reward_value1, l.reward_value2)", vnum: None },
    LogTable { name: "fish_log", label: "Balıkçılık", time: "l.time", subject: Subject::CharacterId("l.pid"), action: "IF(l.success, 'FISH SUCCESS', 'FISH FAIL')", detail: "CONCAT('Harita ', l.map_index)", vnum: Some("l.item_vnum") },
    LogTable { name: "cube", label: "Üretim", time: "l.time", subject: Subject::CharacterId("l.pid"), action: "IF(l.success, 'CUBE SUCCESS', 'CUBE FAIL')", detail: "CONCAT('x', l.item_count)", vnum: Some("l.item_vnum") },
    LogTable { name: "change_name", label: "Ad değişikliği", time: "l.time", subject: Subject::CharacterId("l.pid"), action: "'CHANGE_NAME'", detail: "CONCAT(l.old_name, ' > ', l.new_name)", vnum: None },
    LogTable { name: "hack_log", label: "Hile uyarıları", time: "l.time", subject: Subject::Name { name: "l.name", id: None }, action: "'HACK'", detail: "l.why", vnum: None },
    LogTable { name: "speed_hack", label: "Hız hilesi", time: "l.time", subject: Subject::CharacterId("l.pid"), action: "'SPEED_HACK'", detail: "CONCAT('x', l.hack_count)", vnum: None },
    LogTable { name: "bootlog", label: "Sunucu açılışları", time: "l.time", subject: Subject::Nobody, action: "'BOOT'", detail: "CONCAT(l.hostname, ' kanal ', l.channel)", vnum: None },
];

/// A log that can be read.
#[derive(Debug, Clone, Copy)]
pub enum LogSource {
    /// A table of the new server's log database.
    Current(&'static EventTable),
    /// A table of the original server's.
    Old(&'static LogTable),
}

impl LogSource {
    /// Every log, those of the new server first.
    pub fn all() -> impl Iterator<Item = Self> {
        EVENT_TABLES.iter().map(Self::Current).chain(OLD_TABLES.iter().map(Self::Old))
    }

    pub fn by_name(name: &str) -> Option<Self> {
        Self::all().find(|source| source.name() == name)
    }

    /// The table's name, also on the command line.
    pub fn name(self) -> &'static str {
        match self {
            Self::Current(table) => table.name,
            Self::Old(table) => table.name,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Current(table) => table.label,
            Self::Old(table) => table.label,
        }
    }

    /// The codes its entries can be narrowed to, with their names; none for the original server's tables.
    pub fn kinds(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Current(table) => table.kinds,
            Self::Old(_) => &[],
        }
    }

    pub fn is_current(self) -> bool {
        matches!(self, Self::Current(_))
    }

    /// The newest entries that match, newest first. Not asynchronous: opens a connection of its own.
    pub fn read(self, address: &DatabaseAddress, filter: &LogFilter) -> Result<Vec<LogEntry>> {
        match self {
            Self::Current(table) => with_log_database(address, async |database| table.read(database, filter).await),
            Self::Old(table) => {
                ensure!(filter.kind.is_none() && filter.days.is_none(), "tür ve gün süzgeci yalnız yeni günlüklerde var ({})", EVENT_TABLES.iter().map(|table| table.name).collect::<Vec<_>>().join(", "));
                with_database(address, async |database| read_old_entries(database, table, filter).await)
            }
        }
    }
}

/// What to look for.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LogFilter {
    /// Only rows about this character. Tables that do not know characters then have none.
    pub character: Option<CharacterFilter>,
    /// Part of the action, the details or the character's name.
    pub text: String,
    /// Newest so many, at most [`MAXIMUM_ENTRIES`].
    pub limit: u32,
    /// Only entries with this code (logs of the new server only).
    pub kind: Option<String>,
    /// Only the newest so many days (logs of the new server only).
    pub days: Option<u32>,
}

impl LogFilter {
    /// The filter with [`TEXT_SEARCH_DAYS`] when a text is all that narrows a log of the new server; those grow without
    /// end.
    pub fn bounded_for(self, source: LogSource) -> Self {
        let is_unbounded = source.is_current() && !self.text.trim().is_empty() && self.character.is_none() && self.kind.is_none() && self.days.is_none();
        if is_unbounded { Self { days: Some(TEXT_SEARCH_DAYS), ..self } } else { self }
    }
}

pub(super) fn limit_of(filter: &LogFilter) -> u32 {
    filter.limit.clamp(1, MAXIMUM_ENTRIES)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterFilter {
    pub id: u32,
    pub name: String,
}

/// One entry. The fields after `vnum` are only known for the logs of the new server, each where it applies.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct LogEntry {
    /// `2026-05-06 10:29:23`; UTC in the logs of the new server, the original server's clock in its own.
    pub time: String,
    /// 0 when the table does not say.
    pub character_id: u32,
    pub character: String,
    pub action: String,
    pub detail: String,
    pub vnum: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gold_change: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cheque_change: Option<i64>,
    /// The character on the other side.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counterpart: Option<String>,
    /// The NPC or monster on the other side.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counterpart_vnum: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub character_level: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel: Option<u32>,
    /// Who used the management tool.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operator: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_success: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LogTableSize {
    pub table: &'static str,
    pub label: &'static str,
    /// `None` when the table cannot be read; [`LogOverview::problem`] says why.
    pub rows: Option<u64>,
}

/// Every log with its size.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LogOverview {
    pub tables: Vec<LogTableSize>,
    /// Why the new server's log database could not be read (it may not be installed yet).
    pub problem: Option<String>,
}

/// A pattern that finds `text` anywhere in a value.
pub(super) fn contains_pattern(text: &str) -> String {
    let escaped = text.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
    format!("%{escaped}%")
}

/// The statement for `table`; the text pattern is bound three times when `with_text`, the character before it.
fn statement(table: &LogTable, log_table: &str, player_table: &str, filter: &LogFilter) -> String {
    let (id, name) = match table.subject {
        Subject::CharacterId(id) => (id, "COALESCE(p.name, '')"),
        Subject::Name { name, id } => (id.unwrap_or("0"), name),
        Subject::Nobody => ("0", "''"),
    };
    let join = if matches!(table.subject, Subject::CharacterId(_)) { format!(" LEFT JOIN {player_table} p ON p.id = {id}") } else { String::new() };
    let mut conditions = Vec::new();
    if filter.character.is_some() {
        conditions.push(match table.subject {
            Subject::CharacterId(id) => format!("{id} = ?"),
            Subject::Name { name, .. } => format!("{name} = CONVERT(? USING latin1)"),
            Subject::Nobody => "FALSE".to_string(),
        });
    }
    if !filter.text.trim().is_empty() {
        let like = |expression: &str| format!("{expression} LIKE CONVERT(? USING latin1)");
        conditions.push(format!("({} OR {} OR {})", like(table.action), like(table.detail), like(name)));
    }
    let condition = if conditions.is_empty() { String::new() } else { format!(" WHERE {}", conditions.join(" AND ")) };
    let vnum = table.vnum.unwrap_or("0");
    // `levellog` has no id; the time orders every table.
    format!(
        "SELECT CAST({time} AS CHAR), CAST({id} AS SIGNED), {name}, {action}, {detail}, CAST({vnum} AS SIGNED) FROM {log_table} l{join}{condition} ORDER BY {time} DESC LIMIT {limit}",
        time = table.time,
        action = table.action,
        detail = table.detail,
        limit = limit_of(filter),
    )
}

async fn read_old_entries(database: &ManagementDatabase, table: &LogTable, filter: &LogFilter) -> Result<Vec<LogEntry>> {
    let statement = statement(table, &database.log_table(table.name), &database.player_table("player"), filter);
    let mut query = sqlx::query(&statement);
    if let Some(character) = &filter.character {
        query = match table.subject {
            Subject::CharacterId(_) => query.bind(character.id),
            Subject::Name { .. } => query.bind(game_bytes(&character.name)),
            Subject::Nobody => query,
        };
    }
    if !filter.text.trim().is_empty() {
        let pattern = game_bytes(&contains_pattern(filter.text.trim()));
        query = query.bind(pattern.clone()).bind(pattern.clone()).bind(pattern);
    }
    let rows = query.fetch_all(&database.pool).await.with_context(|| format!("{} tablosu okunamadı", table.name))?;
    rows.iter().map(|row| Ok(LogEntry { time: text(row, 0)?, character_id: number(row, 1)? as u32, character: text(row, 2)?, action: text(row, 3)?, detail: text(row, 4)?, vnum: number(row, 5)? as u32, ..LogEntry::default() })).collect()
}

/// How many rows every log holds. A log database that is not installed is a state to show, not a failure.
pub fn log_overview(address: &DatabaseAddress) -> Result<LogOverview> {
    let current = with_log_database(address, async |database| {
        let mut counts = Vec::with_capacity(EVENT_TABLES.len());
        for table in EVENT_TABLES {
            counts.push(table.count(database).await?);
        }
        Ok(counts)
    });
    let (counts, problem) = match current {
        Ok(counts) => (counts, None),
        Err(error) if error.is::<LogDatabaseMissing>() => (Vec::new(), Some(LogDatabaseMissing.to_string())),
        Err(error) => return Err(error),
    };
    let mut tables: Vec<LogTableSize> = EVENT_TABLES.iter().enumerate().map(|(position, table)| LogTableSize { table: table.name, label: table.label, rows: counts.get(position).copied() }).collect();
    with_database(address, async |database| {
        for table in OLD_TABLES {
            let statement = format!("SELECT COUNT(*) FROM {}", database.log_table(table.name));
            let row = sqlx::query(&statement).fetch_one(&database.pool).await.with_context(|| format!("{} tablosu okunamadı", table.name))?;
            tables.push(LogTableSize { table: table.name, label: table.label, rows: Some(number(&row, 0)? as u64) });
        }
        Ok(())
    })?;
    Ok(LogOverview { tables, problem })
}

/// The Turkish name of an action code; `None` for a code nobody named.
pub fn action_label(code: &str) -> Option<&'static str> {
    if let Some(label) = kind_label(code.strip_prefix(OLD_TABLE_PREFIX).unwrap_or(code)) {
        return Some(label);
    }
    Some(match code {
        "GM_LOGIN" => "GM girişi",
        "GM" => "GM komutu",
        "EMPIRE_PRIV" => "İmparatorluk oranı",
        "OVERFLOW_GOLD" => "Yang sınırı aşıldı",
        "WARP" => "Işınlanma",
        "GET" => "Yerden aldı",
        "ACHIEVEMENT_REWARD" => "Başarım ödülü",
        "USE_ITEM" => "Eşya kullandı",
        "BOSS_KILL" => "Patron öldürdü",
        "STONE_KILL" => "Metin kırdı",
        "DS_ACTIVATE" => "Simya açıldı",
        "DS_DEACTIVATE" => "Simya kapandı",
        "SKILLUP" => "Beceri yükseldi",
        "REMOVE" => "Eşya silindi",
        "ADD_ATTRIBUTE_SUCCESS" | "ADD_ATTRIBUTE2_SUCCESS" | "ADD_RARE_ATTR" => "Efsun eklendi",
        "ADD_ATTRIBUTE_FAIL" | "ADD_ATTRIBUTE2_FAIL" => "Efsun tutmadı",
        "CHANGE_ATTRIBUTE" | "CHANGE_RARE_ATTR" => "Efsun değişti",
        "PURGE" => "Temizleme",
        "RESET_POINT" => "Puan sıfırlama",
        "DEAD_BY_NPC" => "Canavar öldürdü",
        "SYSTEM_DROP" => "Düşürülen eşya",
        "CREATE PLAYER" => "Karakter açıldı",
        "REFINE SUCCESS" | "REMOVE (REFINE SUCCESS)" => "Yükseltme tuttu",
        "REFINE FAIL" | "REMOVE (REFINE FAIL)" => "Yükseltme tutmadı",
        "BUY" => "Satın aldı",
        "SELL" => "Sattı",
        "SAFEBOX PUT" => "Depoya koydu",
        "SAFEBOX GET" => "Depodan aldı",
        "READ_SUCCESS" => "Kitap okundu",
        "READ_FAIL" => "Kitap okunamadı",
        "ITEM_SPLIT" => "Eşya bölündü",
        "REAL_TIME_EXPIRE" => "Eşyanın süresi doldu",
        "EXCHANGE_GIVE" => "Ticarette verdi",
        "EXCHANGE_TAKE" => "Ticarette aldı",
        "CHAT" => "Mesaj",
        "SESSION" => "Oturum",
        "FISH SUCCESS" => "Balık tuttu",
        "FISH FAIL" => "Balık kaçtı",
        "CUBE SUCCESS" => "Üretim tuttu",
        "CUBE FAIL" => "Üretim tutmadı",
        "CHANGE_NAME" => "Ad değişti",
        "HACK" => "Hile şüphesi",
        "SPEED_HACK" => "Hız hilesi şüphesi",
        "BOOT" => "Sunucu açıldı",
        "SHOP_SAFEBOX_LOAD" => "Dükkân kasası açıldı",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_names_are_unique_and_plain() {
        let mut names: Vec<&str> = LogSource::all().map(LogSource::name).collect();
        assert!(names.iter().all(|name| name.chars().all(|character| character.is_ascii_alphanumeric() || character == '_')));
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), LogSource::all().count());
    }

    #[test]
    fn filters_become_bound_conditions() {
        let filter = LogFilter { character: Some(CharacterFilter { id: 3, name: "anna".to_string() }), text: "x'y".to_string(), ..LogFilter::default() };
        for table in OLD_TABLES {
            let statement = statement(table, "`log`.`t`", "`player`.`player`", &filter);
            let expected = if table.subject == Subject::Nobody { 3 } else { 4 };
            assert_eq!(statement.matches('?').count(), expected, "{}", table.name);
            assert!(!statement.contains("x'y") && statement.ends_with("LIMIT 1"));
        }
    }

    #[test]
    fn wildcards_in_the_searched_text_are_literal() {
        assert_eq!(contains_pattern("50%_\\"), "%50\\%\\_\\\\%");
    }

    #[test]
    fn a_text_alone_searches_only_the_newest_days() {
        let text = LogFilter { text: "kılıç".to_string(), ..LogFilter::default() };
        let events = LogSource::by_name("game_event").unwrap();
        assert_eq!(text.clone().bounded_for(events).days, Some(TEXT_SEARCH_DAYS));
        assert_eq!(text.clone().bounded_for(LogSource::by_name("log").unwrap()).days, None, "the old tables do not grow");
        assert_eq!(LogFilter { days: Some(90), ..text.clone() }.bounded_for(events).days, Some(90));
        assert_eq!(LogFilter { kind: Some("LOGIN".to_string()), ..text }.bounded_for(events).days, None);
        assert_eq!(LogFilter::default().bounded_for(events).days, None);
    }

    #[test]
    fn the_tools_own_rows_are_named_in_both_logs() {
        assert_eq!((action_label("TOOLKIT_GIVE_ITEM"), action_label("GIVE_ITEM"), action_label("SYSTEM_DROP")), (Some("Eşya verildi"), Some("Eşya verildi"), Some("Düşürülen eşya")));
    }
}
