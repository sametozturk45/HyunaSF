//! `manage`: the running game from the command line ([`crate::management`]). Sub commands (each a [`ToolCommand`]):
//! * `server` – the containers, who is connected, game masters, rates;
//! * `players`, `player` – characters, one character with its items; `online` – who is in the game, from the server;
//! * `logs`, `server-log` – the log database, the lines the services print;
//! * `give-item`, `edit-item`, `remove-item`, `set-money`, `change-cash`, `set-biologist`, `account-status`, `kick`,
//!   `announce` – changes; without `--write` they only show what they would do.
//!
//! Works on the compose stack: its database (`tools/docker/config/db.conf`, published on 127.0.0.1) and, when it is open,
//! the management channel of its db service (key in `src/.env`).

mod changes;
mod logs;
mod players;
mod server;

use anyhow::Result;
use clap::{Arg, ArgAction, ArgMatches, Command};

use super::{CommandOutcome, ToolCommand};
use crate::context::ToolContext;
use crate::management::database::DatabaseAddress;
use crate::management::changes::ChangeMode;

const CHARACTER_ARGUMENT: &str = "character";
const WRITE_ARGUMENT: &str = "write";

pub struct ManageCommand;

fn sub_commands() -> Vec<Box<dyn ToolCommand>> {
    vec![
        Box::new(server::ServerCommand),
        Box::new(players::PlayersCommand),
        Box::new(players::PlayerCommand),
        Box::new(players::OnlineCommand),
        Box::new(logs::LogsCommand),
        Box::new(logs::ServerLogCommand),
        Box::new(changes::GiveItemCommand),
        Box::new(changes::EditItemCommand),
        Box::new(changes::RemoveItemCommand),
        Box::new(changes::SetMoneyCommand),
        Box::new(changes::ChangeCashCommand),
        Box::new(changes::SetBiologistCommand),
        Box::new(changes::AccountStatusCommand),
        Box::new(changes::KickCommand),
        Box::new(changes::AnnounceCommand),
    ]
}

impl ToolCommand for ManageCommand {
    fn name(&self) -> &'static str {
        "manage"
    }

    fn definition(&self) -> Command {
        let command = Command::new(self.name())
            .about("Oyun ve oyuncu yönetimi: sunucunun durumu, karakterler ve eşyaları, günlükler, eşya verme, atma, duyuru")
            .subcommand_required(true)
            .arg_required_else_help(true)
            .after_help("Örnekler:\n  hyunasf-tools manage server\n  hyunasf-tools manage player Anna\n  hyunasf-tools manage logs game_event --character Anna --limit 20\n  hyunasf-tools manage give-item Anna 19 --bonus MAX_HP=2000 --write\n\nDeğiştiren komutlar --write verilmeden yalnız ne yapacağını gösterir. Yönetim kanalı açıksa (src/.env içinde MANAGEMENT_KEY) değişikliği çalışan sunucu yapar ve oyundaki karakter hemen görür. Kapalıysa veritabanına yazılır; o zaman var olan bir satır (eşya silme, para) ancak hesap oyundan çıkalı 10 dakikayı geçtiyse değiştirilir.");
        sub_commands().iter().fold(command, |command, sub_command| command.subcommand(sub_command.definition()))
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let (name, sub_arguments) = arguments.subcommand().expect("clap requires a sub command");
        let sub_commands = sub_commands();
        let sub_command = sub_commands.iter().find(|sub_command| sub_command.name() == name).expect("registered sub command");
        sub_command.run(sub_arguments, context)
    }
}

fn address(context: &ToolContext) -> Result<DatabaseAddress> {
    DatabaseAddress::of_stack(&context.paths)
}

/// The positional character argument: a name or an id.
fn character_argument() -> Arg {
    Arg::new(CHARACTER_ARGUMENT).value_name("KARAKTER").required(true).help("Karakterin adı ya da numarası")
}

fn character_of(arguments: &ArgMatches) -> &str {
    arguments.get_one::<String>(CHARACTER_ARGUMENT).map(String::as_str).unwrap_or_default() // clap requires it
}

fn write_argument() -> Arg {
    Arg::new(WRITE_ARGUMENT).long(WRITE_ARGUMENT).action(ArgAction::SetTrue).help("Değişikliği gerçekten yap (verilmezse yalnız ne yapılacağı gösterilir)")
}

fn mode_of(arguments: &ArgMatches) -> ChangeMode {
    if arguments.get_flag(WRITE_ARGUMENT) { ChangeMode::Apply } else { ChangeMode::Preview }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sub_command_names_match_definitions() {
        for sub_command in sub_commands() {
            assert_eq!(sub_command.definition().get_name(), sub_command.name());
        }
        ManageCommand.definition().debug_assert();
    }
}
