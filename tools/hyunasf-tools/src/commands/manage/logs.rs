//! `manage logs` (the log databases) and `manage server-log` (what the services print).

use std::io::{self, Write};

use anyhow::{Result, bail, ensure};
use clap::{Arg, ArgMatches, Command, value_parser};
use serde::Serialize;

use super::address;
use crate::commands::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::management::database::with_database;
use crate::management::event_logs::entry_text;
use crate::management::game_logs::{CharacterFilter, LogEntry, LogFilter, LogOverview, LogSource, action_label, log_overview};
use crate::management::players::{find_character, load_character};
use crate::management::server_log::{LogLevel, ServerLogLine};
use crate::management::stack::{StackSnapshot, service_output, service_states};
use crate::output::{Report, TextTable};

const TABLE_ARGUMENT: &str = "table";
const CHARACTER_OPTION: &str = "character";
const TEXT_ARGUMENT: &str = "text";
const LIMIT_ARGUMENT: &str = "limit";
const KIND_ARGUMENT: &str = "type";
const DAYS_ARGUMENT: &str = "days";
const SERVICE_ARGUMENT: &str = "service";
const LEVEL_ARGUMENT: &str = "level";

fn limit_argument(default: &'static str) -> Arg {
    Arg::new(LIMIT_ARGUMENT).long(LIMIT_ARGUMENT).value_name("SAYI").value_parser(value_parser!(u32).range(1..=5000)).default_value(default).help("En yeni kaç satır (en çok 5000)")
}

fn text_argument() -> Arg {
    Arg::new(TEXT_ARGUMENT).long(TEXT_ARGUMENT).value_name("METİN").help("Yalnız içinde bu metin geçenler")
}

#[derive(Serialize)]
struct TableListReport {
    #[serde(flatten)]
    overview: LogOverview,
}

impl Report for TableListReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        if let Some(problem) = &self.overview.problem {
            writeln!(output, "{problem}\n")?;
        }
        let mut table = TextTable::new(["tablo", "içerik", "satır", "yazan"]);
        for size in &self.overview.tables {
            let writer = if LogSource::by_name(size.table).is_some_and(LogSource::is_current) { "sunucu" } else { "eski sunucu" };
            table.add_row([size.table.to_string(), size.label.to_string(), size.rows.map_or("-".to_string(), |rows| rows.to_string()), writer.to_string()]);
        }
        table.write_to(output)
    }
}

#[derive(Serialize)]
struct LogReport {
    table: &'static str,
    /// Only the newest so many days were looked at.
    days: Option<u32>,
    entries: Vec<LogEntry>,
}

impl Report for LogReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        let mut table = TextTable::new(["zaman", "karakter", "olay", "eşya", "ayrıntı"]);
        for entry in &self.entries {
            let vnum = if entry.vnum == 0 { String::new() } else { entry.vnum.to_string() };
            table.add_row([entry.time.clone(), entry.character.clone(), action_label(&entry.action).unwrap_or(&entry.action).to_string(), vnum, entry_text(entry, |vnum| format!("NPC / canavar {vnum}"))]);
        }
        table.write_to(output)?;
        let period = self.days.map(|days| format!(" (son {days} gün)")).unwrap_or_default();
        writeln!(output, "{} satır{period}", self.entries.len())
    }
}

pub struct LogsCommand;

impl ToolCommand for LogsCommand {
    fn name(&self) -> &'static str {
        "logs"
    }

    fn definition(&self) -> Command {
        let kinds: Vec<&str> = LogSource::all().flat_map(|source| source.kinds()).map(|(code, _)| *code).collect();
        Command::new(self.name())
            .about("Oyun kayıtları: tablo adı verilmezse tabloları ve satır sayılarını, verilirse kayıtlarını (en yeni önce) gösterir")
            .arg(Arg::new(TABLE_ARGUMENT).value_name("TABLO").value_parser(LogSource::all().map(LogSource::name).collect::<Vec<_>>()).help("Okunacak tablo"))
            .arg(Arg::new(CHARACTER_OPTION).long(CHARACTER_OPTION).value_name("KARAKTER").help("Yalnız bu karakterin kayıtları (ad ya da numara)"))
            .arg(Arg::new(KIND_ARGUMENT).long(KIND_ARGUMENT).value_name("TÜR").value_parser(kinds).help("Yalnız bu türden kayıtlar (yalnız yeni günlükler)"))
            .arg(Arg::new(DAYS_ARGUMENT).long(DAYS_ARGUMENT).value_name("GÜN").value_parser(value_parser!(u32).range(1..=3650)).help("Yalnız son bu kadar gün (yalnız yeni günlükler; tek süzgeç --text ise 7)"))
            .arg(text_argument())
            .arg(limit_argument("100"))
            .after_help("Örnekler:\n  hyunasf-tools manage logs\n  hyunasf-tools manage logs game_event --character Anna --limit 20\n  hyunasf-tools manage logs game_event --type ITEM_DROP --days 3\n  hyunasf-tools manage logs management_action\n\nZamanlar UTC'dir. Yeni sunucunun günlükleri game_event, chat_message ve management_action; ötekiler eski sunucunun kayıtlarıdır.")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let Some(source) = arguments.get_one::<String>(TABLE_ARGUMENT).and_then(|name| LogSource::by_name(name)) else {
            if [CHARACTER_OPTION, TEXT_ARGUMENT, KIND_ARGUMENT, DAYS_ARGUMENT].iter().any(|option| arguments.contains_id(option)) {
                bail!("süzmek için tablo adı da gerekli (ör. game_event)");
            }
            context.emit(&TableListReport { overview: log_overview(&address(context)?)? })?;
            return Ok(CommandOutcome::Success);
        };
        let kind = arguments.get_one::<String>(KIND_ARGUMENT).cloned();
        if let Some(kind) = &kind {
            ensure!(source.kinds().iter().any(|(code, _)| code == kind), "{} tablosunda {kind} türü yok (olanlar: {})", source.name(), source.kinds().iter().map(|(code, _)| *code).collect::<Vec<_>>().join(", "));
        }
        let character = match arguments.get_one::<String>(CHARACTER_OPTION) {
            Some(name) => Some(with_database(&address(context)?, async |database| {
                let id = find_character(database, name).await?;
                Ok(CharacterFilter { id, name: load_character(database, &StackSnapshot::unread(), id).await?.summary.name })
            })?),
            None => None,
        };
        let filter = LogFilter {
            character,
            text: arguments.get_one::<String>(TEXT_ARGUMENT).cloned().unwrap_or_default(),
            limit: arguments.get_one::<u32>(LIMIT_ARGUMENT).copied().unwrap_or(100),
            kind,
            days: arguments.get_one::<u32>(DAYS_ARGUMENT).copied(),
        }
        .bounded_for(source);
        let entries = source.read(&address(context)?, &filter)?;
        context.emit(&LogReport { table: source.name(), days: filter.days, entries })?;
        Ok(CommandOutcome::Success)
    }
}

#[derive(Serialize)]
struct ServerLogReport {
    lines: Vec<ServerLogLine>,
}

impl Report for ServerLogReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        for line in &self.lines {
            let level = line.level.map(|level| level.name().to_uppercase()).unwrap_or_default();
            writeln!(output, "{} {level:<5} {:<10} {}", line.time, line.service, line.message)?;
        }
        Ok(())
    }
}

pub struct ServerLogCommand;

impl ToolCommand for ServerLogCommand {
    fn name(&self) -> &'static str {
        "server-log"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("Çalışan servislerin yazdığı satırlar (docker logs), eskiden yeniye")
            .arg(Arg::new(SERVICE_ARGUMENT).value_name("SERVİS").help("Yalnız bu servis (ör. db, auth, ch1-core1); verilmezse hepsi"))
            .arg(Arg::new(LEVEL_ARGUMENT).long(LEVEL_ARGUMENT).value_name("ÖNEM").value_parser(LogLevel::NAMES).help("En az bu önemdekiler (warn: uyarılar ve hatalar)"))
            .arg(text_argument())
            .arg(limit_argument("200"))
            .after_help("Örnekler:\n  hyunasf-tools manage server-log --level warn\n  hyunasf-tools manage server-log ch1-core1 --text login --limit 50")
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let services = service_states()?;
        let wanted = arguments.get_one::<String>(SERVICE_ARGUMENT);
        if let Some(wanted) = wanted
            && !services.iter().any(|service| service.service == *wanted)
        {
            bail!("'{wanted}' adında bir servis yok (var olanlar: {})", services.iter().map(|service| service.service.as_str()).collect::<Vec<_>>().join(", "));
        }
        let least = arguments.get_one::<String>(LEVEL_ARGUMENT).and_then(|name| LogLevel::from_name(name));
        let text = arguments.get_one::<String>(TEXT_ARGUMENT).map(|text| text.to_lowercase());
        let mut lines = Vec::new();
        for service in services.iter().filter(|service| wanted.is_none_or(|wanted| service.service == *wanted)) {
            lines.extend(service_output(service, None)?);
        }
        lines.retain(|line| least.is_none_or(|least| line.is_at_least(least)) && text.as_ref().is_none_or(|text| line.message.to_lowercase().contains(text)));
        lines.sort_by(|left, right| left.time.cmp(&right.time));
        let limit = arguments.get_one::<u32>(LIMIT_ARGUMENT).copied().unwrap_or(200) as usize;
        lines.drain(..lines.len().saturating_sub(limit));
        context.emit(&ServerLogReport { lines })?;
        Ok(CommandOutcome::Success)
    }
}
