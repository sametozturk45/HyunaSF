//! The containers of the compose stack. Runs the `docker` program and only reads (`ps`, `inspect`, `logs`): starting and
//! stopping the server stays a deliberate act on the command line.

use std::process::Command;

use anyhow::{Context, Result, bail};
use serde::Serialize;

use super::clock::{parse_utc_timestamp, unix_now};
use super::presence::PresenceBook;
use super::server_log::{ServerLogLine, parse_lines};

/// The project name of `src/docker-compose.yml`.
const COMPOSE_PROJECT: &str = "hyunasf";
/// The compose service names that are not game cores.
const DATABASE_SERVICE: &str = "mariadb";
const DB_SERVICE: &str = "db";
const AUTH_SERVICE: &str = "auth";

/// What a container is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceKind {
    Database,
    DbService,
    Auth,
    GameCore,
}

impl ServiceKind {
    fn of_service(service: &str) -> Self {
        match service {
            DATABASE_SERVICE => Self::Database,
            DB_SERVICE => Self::DbService,
            AUTH_SERVICE => Self::Auth,
            _ => Self::GameCore,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Database => "Veritabanı",
            Self::DbService => "DB servisi",
            Self::Auth => "Giriş sunucusu",
            Self::GameCore => "Oyun çekirdeği",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ServiceState {
    /// Compose service name (`ch1-core1`).
    pub service: String,
    pub kind: ServiceKind,
    pub running: bool,
    /// Docker's own words (`running`, `exited`, `restarting`).
    pub state: String,
    /// Unix seconds of the last start.
    pub started_at: Option<i64>,
    pub restart_count: u32,
    #[serde(skip)]
    pub container: String,
}

fn run_docker(arguments: &[&str]) -> Result<std::process::Output> {
    let output = Command::new("docker").args(arguments).output().context("docker çalıştırılamadı (kurulu mu?)")?;
    if !output.status.success() {
        bail!("docker {}: {}", arguments.first().unwrap_or(&""), String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(output)
}

/// One line of `docker inspect` in the format [`service_states`] asks for.
fn parse_state(line: &str) -> Option<ServiceState> {
    let mut parts = line.split('|');
    let (service, container, state, started_at, restarts) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    Some(ServiceState {
        service: service.to_string(),
        kind: ServiceKind::of_service(service),
        running: state == "running",
        state: state.to_string(),
        started_at: parse_utc_timestamp(started_at),
        restart_count: restarts.trim().parse().ok()?,
        container: container.trim_start_matches('/').to_string(),
    })
}

/// Every container of the stack, stopped ones included; empty when the stack was never started.
pub fn service_states() -> Result<Vec<ServiceState>> {
    let listed = run_docker(&["ps", "--all", "--quiet", "--filter", &format!("label=com.docker.compose.project={COMPOSE_PROJECT}")])?;
    let listed = String::from_utf8_lossy(&listed.stdout).into_owned();
    let identifiers: Vec<&str> = listed.split_whitespace().collect();
    if identifiers.is_empty() {
        return Ok(Vec::new());
    }
    let mut arguments = vec!["inspect", "--format", "{{index .Config.Labels \"com.docker.compose.service\"}}|{{.Name}}|{{.State.Status}}|{{.State.StartedAt}}|{{.RestartCount}}"];
    arguments.extend(identifiers);
    let output = run_docker(&arguments)?;
    let mut states = String::from_utf8_lossy(&output.stdout).lines().map(|line| parse_state(line).with_context(|| format!("docker inspect çıktısı anlaşılamadı: {line}"))).collect::<Result<Vec<_>>>()?;
    states.sort_by(|left, right| (left.kind, &left.service).cmp(&(right.kind, &right.service)));
    Ok(states)
}

/// What a container printed, oldest first; the newest `tail` lines, or everything.
pub fn service_output(service: &ServiceState, tail: Option<usize>) -> Result<Vec<ServerLogLine>> {
    let tail = tail.map_or_else(|| "all".to_string(), |lines| lines.to_string());
    let output = run_docker(&["logs", "--tail", &tail, &service.container])?;
    // The services print to one of the two streams; a panic message goes to the other.
    let mut lines = parse_lines(&service.service, &String::from_utf8_lossy(&output.stdout));
    lines.extend(parse_lines(&service.service, &String::from_utf8_lossy(&output.stderr)));
    Ok(lines)
}

/// The state of the stack at one moment.
#[derive(Debug, Clone)]
pub struct StackSnapshot {
    pub services: Vec<ServiceState>,
    /// Why the containers could not be read.
    pub problem: Option<String>,
    pub presence: PresenceBook,
    /// When the snapshot was taken (unix seconds).
    pub taken_at: i64,
}

impl StackSnapshot {
    /// Reads the containers and the db service's output. Never fails: what cannot be read is unknown.
    pub fn take() -> Self {
        let taken_at = unix_now();
        match Self::read() {
            Ok((services, presence)) => Self { services, problem: None, presence, taken_at },
            Err(error) => Self { services: Vec::new(), problem: Some(format!("{error:#}")), presence: PresenceBook::unknown(), taken_at },
        }
    }

    /// For readers that do not need to know who is in the game.
    pub fn unread() -> Self {
        Self { services: Vec::new(), problem: None, presence: PresenceBook::unknown(), taken_at: unix_now() }
    }

    fn read() -> Result<(Vec<ServiceState>, PresenceBook)> {
        let services = service_states()?;
        let running_db = services.iter().find(|service| service.kind == ServiceKind::DbService && service.running);
        let presence = match running_db {
            None => PresenceBook::stopped(),
            Some(service) => {
                let started_at = service.started_at.context("db servisinin başlama zamanı okunamadı")?;
                let core_starts = services.iter().filter(|service| service.kind == ServiceKind::GameCore && service.running).filter_map(|service| service.started_at).collect();
                PresenceBook::from_output(&service_output(service, None)?, started_at, core_starts)
            }
        };
        Ok((services, presence))
    }

    pub fn is_running(&self) -> bool {
        self.services.iter().any(|service| service.kind == ServiceKind::DbService && service.running)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspected_containers_are_read() {
        let state = parse_state("ch1-core1|/hyunasf-ch1-core1-1|running|2026-12-24T16:55:19.35Z|2").unwrap();
        assert_eq!((state.kind, state.running, state.restart_count), (ServiceKind::GameCore, true, 2));
        assert_eq!((state.container.as_str(), state.started_at), ("hyunasf-ch1-core1-1", Some(1_798_131_319)));
        assert_eq!(parse_state("db|/x|exited|2026-12-24T16:55:19Z|0").unwrap().kind, ServiceKind::DbService);
        assert!(parse_state("db|/x").is_none());
    }
}
