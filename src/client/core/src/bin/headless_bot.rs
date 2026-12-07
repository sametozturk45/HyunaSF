//! Headless bot: logs in at the auth core, enters a channel core with the received key, selects a character, enters
//! the game, says something and prints what the server sends for a while.
//!
//! Usage: `headless_bot <login> <password> [host] [auth_port] [channel_port] [slot] [listen_seconds]`

use std::time::Duration;

use anyhow::{Context, Result};
use hyunasf_client::events::ServerEvent;
use hyunasf_client::transport::ServerConnection;

const DEFAULT_HOST: &str = "127.0.0.1";
const DEFAULT_AUTH_PORT: u16 = 30001;
const DEFAULT_CHANNEL_PORT: u16 = 30003;
const DEFAULT_LISTEN_SECONDS: u64 = 5;
const CHAT_TYPE_TALKING: u8 = 0;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::from_default_env()).init();
    let mut arguments = std::env::args().skip(1);
    let login = arguments.next().context("usage: headless_bot <login> <password> [host] [auth_port] [channel_port] [slot] [listen_seconds]")?;
    let password = arguments.next().context("missing password")?;
    let host = arguments.next().unwrap_or_else(|| DEFAULT_HOST.to_string());
    let auth_port: u16 = arguments.next().map(|value| value.parse()).transpose()?.unwrap_or(DEFAULT_AUTH_PORT);
    let channel_port: u16 = arguments.next().map(|value| value.parse()).transpose()?.unwrap_or(DEFAULT_CHANNEL_PORT);
    let slot: u8 = arguments.next().map(|value| value.parse()).transpose()?.unwrap_or(0);
    let listen_seconds: u64 = arguments.next().map(|value| value.parse()).transpose()?.unwrap_or(DEFAULT_LISTEN_SECONDS);

    // 1. Auth core: account name + password -> login key.
    let mut auth = ServerConnection::connect((host.as_str(), auth_port)).await.context("auth core")?;
    auth.handshake().await?;
    let login_key = auth.authenticate(&login, &password).await?;
    println!("auth ok, login key {login_key}");
    drop(auth);

    // 2. Channel core: login key -> character list -> select -> enter the game.
    let mut channel = ServerConnection::connect((host.as_str(), channel_port)).await.context("channel core")?;
    channel.handshake().await?;
    let select = channel.login_with_key(&login, login_key).await?;
    println!("empire {}, characters: {:?}", select.empire, select.characters);
    let character = channel.select_character(slot).await?;
    println!("playing {character:?}");
    channel.enter_game().await?;
    println!("in the game");

    channel.send_chat(CHAT_TYPE_TALKING, "hello from the rust client").await?;

    // 3. Print server events for a while.
    let deadline = tokio::time::sleep(Duration::from_secs(listen_seconds));
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            () = &mut deadline => break,
            event = channel.next_event() => match event? {
                ServerEvent::Other { header, bytes } => println!("packet {header} ({} bytes)", bytes.len()),
                event => println!("{event:?}"),
            },
        }
    }
    Ok(())
}
