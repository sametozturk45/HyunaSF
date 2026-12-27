//! `manage server`.

use std::io::{self, Write};

use anyhow::Result;
use clap::{ArgMatches, Command};
use hyunasf_management::session::ToolKind;
use serde::Serialize;

use super::address;
use crate::commands::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::management::channel::{Channel, ChannelSettings};
use crate::management::clock::age_text;
use crate::management::database::with_database;
use crate::management::players::{GameMaster, PopulationCounts, ServerRate, count_population, list_game_masters, list_rates};
use crate::management::stack::{ServiceState, StackSnapshot};
use crate::output::{Report, TextTable};

#[derive(Serialize)]
struct ConnectedAccount {
    login: String,
    connected_seconds: i64,
}

#[derive(Serialize)]
struct ServerReport {
    services: Vec<ServiceState>,
    services_problem: Option<String>,
    /// Whether changes can be sent to the running server.
    channel_open: bool,
    channel_problem: Option<String>,
    connected_accounts: Vec<ConnectedAccount>,
    population: Option<PopulationCounts>,
    game_masters: Vec<GameMaster>,
    rates: Vec<ServerRate>,
    database_problem: Option<String>,
    #[serde(skip)]
    taken_at: i64,
}

impl Report for ServerReport {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        match &self.services_problem {
            Some(problem) => writeln!(output, "servisler okunamadı: {problem}")?,
            None if self.services.is_empty() => writeln!(output, "sunucu hiç başlatılmamış (konteyner yok)")?,
            None => {
                let mut table = TextTable::new(["servis", "görev", "durum", "başlama", "yeniden başlama"]);
                for service in &self.services {
                    let started = service.started_at.map(|start| age_text(self.taken_at - start)).unwrap_or_default();
                    table.add_row([service.service.clone(), service.kind.label().to_string(), service.state.clone(), started, service.restart_count.to_string()]);
                }
                table.write_to(output)?;
            }
        }
        writeln!(output, "\n{}", self.channel_problem.as_deref().unwrap_or("Yönetim kanalı açık."))?;
        writeln!(output, "\nbağlı hesap: {}", self.connected_accounts.len())?;
        for account in &self.connected_accounts {
            writeln!(output, "  {} ({} girdi)", account.login, age_text(account.connected_seconds))?;
        }
        if let Some(problem) = &self.database_problem {
            return writeln!(output, "\n{problem}");
        }
        if let Some(population) = &self.population {
            writeln!(output, "\nhesap / karakter / eşya / lonca: {} / {} / {} / {}", population.accounts, population.characters, population.items, population.guilds)?;
        }
        writeln!(output, "\nGM listesi:")?;
        for master in &self.game_masters {
            writeln!(output, "  {} ({})", master.character, master.authority)?;
        }
        writeln!(output, "\noranlar:")?;
        for rate in &self.rates {
            writeln!(output, "  {} {}: {} %{} (bitiş {})", rate.scope, rate.scope_id, rate.rate, rate.percent, rate.until)?;
        }
        Ok(())
    }
}

pub struct ServerCommand;

impl ToolCommand for ServerCommand {
    fn name(&self) -> &'static str {
        "server"
    }

    fn definition(&self) -> Command {
        Command::new(self.name()).about("Servislerin ve yönetim kanalının durumu, bağlı hesaplar, GM listesi ve sunucu oranları").after_help("Örnek:\n  hyunasf-tools manage server")
    }

    fn run(&self, _arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let stack = StackSnapshot::take();
        let connected_accounts = stack.presence.online_logins().into_iter().map(|(login, since)| ConnectedAccount { login, connected_seconds: stack.taken_at - since }).collect();
        let facts = with_database(&address(context)?, async |database| Ok((count_population(database).await?, list_game_masters(database).await?, list_rates(database).await?)));
        let (population, game_masters, rates, database_problem) = match facts {
            Ok((population, game_masters, rates)) => (Some(population), game_masters, rates, None),
            Err(error) => (None, Vec::new(), Vec::new(), Some(format!("{error:#}"))),
        };
        // A closed channel is a choice of the operator, no fault: it does not touch the exit code.
        let channel_problem = Channel::open(&ChannelSettings::of_stack(&context.paths, ToolKind::Tools)?).err().map(|problem| problem.to_string());
        // A stopped server is a state to report, not a failure of the command; the exit code tells scripts.
        let healthy = stack.problem.is_none() && database_problem.is_none() && stack.services.iter().all(|service| service.running) && stack.is_running();
        context.emit(&ServerReport { taken_at: stack.taken_at, services: stack.services, services_problem: stack.problem, channel_open: channel_problem.is_none(), channel_problem, connected_accounts, population, game_masters, rates, database_problem })?;
        Ok(if healthy { CommandOutcome::Success } else { CommandOutcome::ProblemsFound })
    }
}
