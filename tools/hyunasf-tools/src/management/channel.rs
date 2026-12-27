//! The tools' end of the management channel of the running server (`docs/architecture/management-channel.md`): the key
//! and the port from `src/.env`, the connection, and every reason for a "no" in words for the user.
//!
//! Two kinds of "no connection" are told apart, because they decide whether a change may be made in the database
//! instead ([`super::changes`]):
//! * **closed** ([`ClosedReason`]): no usable key, or nothing listens on the port. Then no server holds the channel open;
//! * **unusable**: something listens but does not talk to us (another key, another version). The server may well be
//!   running with an open channel, so nothing may be written behind its back.
//!
//! The key is never printed: no error of this module carries it.

use std::fmt;
use std::net::Ipv4Addr;

use anyhow::Result;
use hyunasf_management::client::{ClientError, ManagementClient};
use hyunasf_management::requests::{ManagementFailure, ManagementRequest, ManagementResponse, OnlineCharacter};
use hyunasf_management::session::{MAXIMUM_OPERATOR_NAME_LENGTH, MINIMUM_KEY_LENGTH, ManagementKey, Operator, SessionError, ToolKind};

use crate::context::DataPaths;
use crate::stack_environment::StackEnvironment;

const KEY_VARIABLE: &str = "MANAGEMENT_KEY";
const PORT_VARIABLE: &str = "MANAGEMENT_HOST_PORT";
/// Where `src/docker-compose.yml` publishes the channel when `MANAGEMENT_HOST_PORT` is not set.
const DEFAULT_PORT: u16 = 30090;
/// The operator when the system does not say who is logged in; the server refuses an empty name.
const UNKNOWN_OPERATOR: &str = "unknown";

/// Why the channel is closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClosedReason {
    NoKey,
    ShortKey,
    /// Nobody listens on the port.
    NotListening,
}

impl fmt::Display for ClosedReason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoKey => write!(formatter, "Yönetim kanalı kapalı: src/.env içinde {KEY_VARIABLE} yok."),
            Self::ShortKey => write!(formatter, "Yönetim kanalı kapalı: src/.env içindeki {KEY_VARIABLE} çok kısa (en az {MINIMUM_KEY_LENGTH} karakter olmalı)."),
            Self::NotListening => write!(formatter, "Yönetim kanalı kapalı: sunucu çalışmıyor ya da kanal açılmadan başlatılmış."),
        }
    }
}

/// Why something could not be done over the channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChannelError {
    Closed(ClosedReason),
    /// Something answers, but it cannot be talked to; the text says why. Nothing was asked.
    Unusable(String),
    /// The server said no.
    Refused(ManagementFailure),
    /// The connection broke after the request went out: it may have been carried out.
    Interrupted,
}

impl fmt::Display for ChannelError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Closed(reason) => reason.fmt(formatter),
            Self::Unusable(reason) => write!(formatter, "Yönetim kanalına bağlanılamadı: {reason}"),
            Self::Refused(failure) => formatter.write_str(&failure_text(failure)),
            Self::Interrupted => write!(formatter, "Sunucuyla bağlantı yanıt gelmeden koptu. {OUTCOME_UNKNOWN}"),
        }
    }
}

impl std::error::Error for ChannelError {}

const OUTCOME_UNKNOWN: &str = "İşlem yapılmış da olabilir, yapılmamış da: yinelemeden önce karakterin durumuna bak.";

/// A refusal of the server in Turkish.
pub fn failure_text(failure: &ManagementFailure) -> String {
    match failure {
        ManagementFailure::UnknownCharacter => "Böyle bir karakter yok.".to_string(),
        ManagementFailure::CharacterBusy => "Karakter şu an oyuna giriyor, çıkıyor ya da harita değiştiriyor. Birkaç saniye sonra yeniden dene.".to_string(),
        ManagementFailure::NotInGame => "Karakter oyunda değil.".to_string(),
        ManagementFailure::UnknownItemKind { vnum } => format!("{vnum} numaralı eşya yok."),
        ManagementFailure::BadCount { maximum } => format!("Adet 1 ile {maximum} arasında olmalı."),
        ManagementFailure::NotStackable => "Bu eşya üst üste konmuyor; adet 1 olmalı.".to_string(),
        ManagementFailure::TooManyBonuses { maximum } => format!("Bir eşyada en çok {maximum} efsun olur."),
        ManagementFailure::EmptyBonus => "Efsunun türü ve değeri boş olamaz.".to_string(),
        ManagementFailure::BonusesOnStack => "Üst üste konan eşyaya efsun verilmez.".to_string(),
        ManagementFailure::TooManyStones { sockets } => format!("Bu eşyada {sockets} taş yuvası var."),
        ManagementFailure::NotAStone { vnum } => format!("{vnum} numaralı eşya bir taş değil."),
        ManagementFailure::NoRoom => "Envanterde bu eşyaya yer yok.".to_string(),
        ManagementFailure::ItemNotFound => "Karakterde bu eşya yok.".to_string(),
        ManagementFailure::NothingToDo => "Değiştirilecek bir miktar verilmedi.".to_string(),
        ManagementFailure::BadAmount { maximum } => format!("Miktar 0 ile {maximum} arasında olmalı."),
        ManagementFailure::BadText { maximum } => format!("Metin tek satır, 1 ile {maximum} karakter arasında olmalı ve oyunun gösterebildiği harflerden oluşmalı."),
        ManagementFailure::NoGameCore => "Açık bir kanal çekirdeği yok; bu iş için en az bir kanal çalışmalı.".to_string(),
        ManagementFailure::OutcomeUnknown => format!("Oyun çekirdeği zamanında yanıt vermedi. {OUTCOME_UNKNOWN}"),
        ManagementFailure::Internal => "Sunucu işlemi yapamadı; nedeni db servisinin günlüğünde.".to_string(),
    }
}

/// Where the channel is and who speaks on it.
#[derive(Debug, Clone)]
pub struct ChannelSettings {
    pub port: u16,
    pub key: Result<ManagementKey, ClosedReason>,
    pub operator: Operator,
}

impl ChannelSettings {
    /// The channel of the compose stack, from `src/.env`. A machine without that file has a closed channel.
    pub fn of_stack(paths: &DataPaths, tool: ToolKind) -> Result<Self> {
        Self::from_environment(&StackEnvironment::load(paths)?, tool)
    }

    fn from_environment(environment: &StackEnvironment, tool: ToolKind) -> Result<Self> {
        let key = match environment.value(KEY_VARIABLE) {
            Some(key) => ManagementKey::from_text(key).ok_or(ClosedReason::ShortKey),
            None => Err(ClosedReason::NoKey),
        };
        Ok(Self { port: environment.port(PORT_VARIABLE, DEFAULT_PORT)?, key, operator: Operator { name: operator_name(), tool } })
    }
}

/// The user of the operating system: who did what stays answerable in the log.
pub fn operator_name() -> String {
    let named = ["USER", "LOGNAME", "USERNAME"].iter().filter_map(|variable| std::env::var(variable).ok()).find(|name| !name.trim().is_empty());
    let name: String = named.unwrap_or_default().chars().filter(|character| !character.is_control()).take(MAXIMUM_OPERATOR_NAME_LENGTH).collect();
    if name.trim().is_empty() { UNKNOWN_OPERATOR.to_string() } else { name }
}

/// An open connection. Brings its own runtime: the commands and the ToolKit's threads are not asynchronous.
pub struct Channel {
    runtime: tokio::runtime::Runtime,
    client: ManagementClient,
}

impl Channel {
    /// Connects and greets; asks for nothing yet (the server records requests, not connections).
    pub fn open(settings: &ChannelSettings) -> Result<Self, ChannelError> {
        let key = settings.key.as_ref().map_err(|reason| ChannelError::Closed(*reason))?;
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|error| ChannelError::Unusable(error.to_string()))?;
        let client = runtime.block_on(ManagementClient::connect((Ipv4Addr::LOCALHOST, settings.port), key, &settings.operator)).map_err(connect_error)?;
        Ok(Self { runtime, client })
    }

    /// Asks once. After [`ChannelError::Interrupted`] the connection is of no use any more, and the request must not be
    /// repeated unseen.
    pub fn request(&mut self, request: &ManagementRequest) -> Result<ManagementResponse, ChannelError> {
        match self.runtime.block_on(self.client.request(request)) {
            Ok(ManagementResponse::Failed { failure }) => Err(ChannelError::Refused(failure)),
            Ok(response) => Ok(response),
            Err(_) => Err(ChannelError::Interrupted),
        }
    }

    /// The characters in the game, by name.
    pub fn characters(&mut self) -> Result<Vec<OnlineCharacter>, ChannelError> {
        match self.request(&ManagementRequest::ListCharacters)? {
            ManagementResponse::Characters { mut characters } => {
                characters.sort_by(|left, right| left.character_name.cmp(&right.character_name));
                Ok(characters)
            }
            _ => Err(ChannelError::Unusable(UNEXPECTED_ANSWER.to_string())),
        }
    }
}

/// An answer that does not belong to the request; for a change this says nothing about what was done.
pub const UNEXPECTED_ANSWER: &str = "sunucu beklenmedik bir yanıt verdi";

fn connect_error(error: ClientError) -> ChannelError {
    let reason = match error {
        ClientError::Session(SessionError::Io(error)) if error.kind() == std::io::ErrorKind::ConnectionRefused => return ChannelError::Closed(ClosedReason::NotListening),
        ClientError::NoAnswer => "sunucu yanıt vermiyor.".to_string(),
        ClientError::Session(SessionError::WrongKey) => format!("sunucunun anahtarı src/.env içindeki {KEY_VARIABLE} ile aynı değil. Anahtar değiştiyse db servisi yeniden başlatılmalı."),
        // Docker accepts on the published port although nothing listens behind it; a full server hangs up the same way.
        ClientError::Session(SessionError::Closed) => "sunucu bağlantıyı hemen kapattı. Anahtar yeni eklendiyse db servisi yeniden başlatılmalı; değilse çok fazla araç bağlı olabilir.".to_string(),
        ClientError::Session(SessionError::OtherVersion { theirs }) => format!("sunucu kanalın başka bir sürümünü konuşuyor ({theirs}). Araç ve sunucu aynı koddan derlenmeli."),
        ClientError::Session(error) => format!("bağlantı kurulamadı ({error})."),
    };
    ChannelError::Unusable(reason)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(text: &str) -> ChannelSettings {
        ChannelSettings::from_environment(&StackEnvironment::new(".env", text), ToolKind::Tools).unwrap()
    }

    #[test]
    fn without_a_usable_key_the_channel_is_closed() {
        for (text, reason) in [("", ClosedReason::NoKey), ("MANAGEMENT_KEY=\n", ClosedReason::NoKey), ("MANAGEMENT_KEY=secret-but-short\n", ClosedReason::ShortKey)] {
            let settings = settings(text);
            assert_eq!(settings.port, DEFAULT_PORT);
            let error = Channel::open(&settings).err().unwrap();
            assert_eq!(error, ChannelError::Closed(reason));
            assert!(!format!("{error} {settings:?}").contains("secret-but"), "the key is never shown");
        }
        assert!(ChannelSettings::from_environment(&StackEnvironment::new(".env", "MANAGEMENT_HOST_PORT=many"), ToolKind::Tools).is_err());
    }

    #[test]
    fn a_port_nobody_listens_on_is_a_closed_channel() {
        // Bound and released again: free at this moment.
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let settings = settings(&format!("MANAGEMENT_HOST_PORT={port}\nMANAGEMENT_KEY={}\n", "k".repeat(MINIMUM_KEY_LENGTH)));
        assert_eq!(Channel::open(&settings).err(), Some(ChannelError::Closed(ClosedReason::NotListening)));
    }

    #[test]
    fn a_listener_that_hangs_up_is_not_a_closed_channel() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let hang_up = std::thread::spawn(move || drop(listener.accept()));
        let settings = settings(&format!("MANAGEMENT_HOST_PORT={port}\nMANAGEMENT_KEY={}\n", "k".repeat(MINIMUM_KEY_LENGTH)));
        assert!(matches!(Channel::open(&settings).err(), Some(ChannelError::Unusable(_))));
        hang_up.join().unwrap();
    }

    #[test]
    fn an_unknown_outcome_warns_before_a_repetition() {
        for error in [ChannelError::Interrupted, ChannelError::Refused(ManagementFailure::OutcomeUnknown)] {
            assert!(error.to_string().contains("yinelemeden önce"));
        }
        assert!(!ChannelError::Refused(ManagementFailure::CharacterBusy).to_string().contains("yinelemeden önce"));
    }
}
