//! Creates a character on an account from the command line (the playable client has no creation screen yet): logs
//! in, chooses the empire when the account has none, and asks the server for the character.
//!
//! Usage: `create_character <login> <password> <name> <race> [empire] [slot] [host] [auth_port] [channel_port]`
//! (`race` 0 ..= 7: warrior, assassin, sura, shaman, then the same four of the other sex; `empire` 1 ..= 3, only
//! used when the account has no character yet).

use anyhow::{Context, Result, bail};
use hyunasf_client::transport::ServerConnection;

const USAGE: &str = "usage: create_character <login> <password> <name> <race> [empire] [slot] [host] [auth_port] [channel_port]";
const DEFAULT_EMPIRE: u8 = 3;
const DEFAULT_HOST: &str = "127.0.0.1";
const DEFAULT_AUTH_PORT: u16 = 30001;
const DEFAULT_CHANNEL_PORT: u16 = 30003;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::from_default_env()).init();
    let mut arguments = std::env::args().skip(1);
    let login = arguments.next().context(USAGE)?;
    let password = arguments.next().context(USAGE)?;
    let name = arguments.next().context(USAGE)?;
    let race: u16 = arguments.next().context(USAGE)?.parse().context("race")?;
    let empire: u8 = arguments.next().map(|value| value.parse()).transpose()?.unwrap_or(DEFAULT_EMPIRE);
    let slot: u8 = arguments.next().map(|value| value.parse()).transpose()?.unwrap_or(0);
    let host = arguments.next().unwrap_or_else(|| DEFAULT_HOST.to_string());
    let auth_port: u16 = arguments.next().map(|value| value.parse()).transpose()?.unwrap_or(DEFAULT_AUTH_PORT);
    let channel_port: u16 = arguments.next().map(|value| value.parse()).transpose()?.unwrap_or(DEFAULT_CHANNEL_PORT);

    let mut auth = ServerConnection::connect((host.as_str(), auth_port)).await.context("auth core")?;
    auth.handshake().await?;
    let login_key = auth.authenticate(&login, &password).await?;
    drop(auth);

    let mut channel = ServerConnection::connect((host.as_str(), channel_port)).await.context("channel core")?;
    channel.handshake().await?;
    let select = channel.login_with_key(&login, login_key).await?;
    println!("empire {}, characters: {:?}", select.empire, select.characters);
    if select.characters.iter().any(|character| character.slot == slot) {
        bail!("slot {slot} already holds a character");
    }
    // An account without characters has not really chosen: the empire the server names for it at login can be a
    // placeholder, and a character can not be made before the choice is stored.
    if select.empire == 0 || select.characters.is_empty() {
        channel.choose_empire(empire).await?;
        println!("empire {empire} chosen");
    }
    if !channel.create_character(slot, &name, race).await? {
        bail!("the server refused to create '{name}' (name taken or not allowed)");
    }
    println!("created '{name}' (race {race}) in slot {slot}");
    Ok(())
}
