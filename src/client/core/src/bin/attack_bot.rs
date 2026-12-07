//! Live attack scenario: enters the game, picks the nearest monster in sight, walks onto it and hits it.
//!
//! Usage: `attack_bot <login> <password> [host] [auth_port] [channel_port] [slot] [hits]`

use std::time::Duration;

use anyhow::{Context, Result, bail};
use hyunasf_client::events::ServerEvent;
use hyunasf_client::transport::ServerConnection;

/// `CharacterAdd.kind` of a monster (0 = monster, 1 = NPC, 6 = player).
const CHARACTER_KIND_MONSTER: u8 = 0;
const MOVE_FUNCTION_WAIT: u8 = 0;
const SIGHT_COLLECTION_SECONDS: u64 = 2;
const HIT_INTERVAL_MS: u64 = 600;
const REPLY_WAIT_MS: u64 = 400;

#[tokio::main]
async fn main() -> Result<()> {
    let mut arguments = std::env::args().skip(1);
    let login = arguments.next().context("usage: attack_bot <login> <password> [host] [auth_port] [channel_port] [slot] [hits]")?;
    let password = arguments.next().context("missing password")?;
    let host = arguments.next().unwrap_or_else(|| "127.0.0.1".to_string());
    let auth_port: u16 = arguments.next().map(|value| value.parse()).transpose()?.unwrap_or(30001);
    let channel_port: u16 = arguments.next().map(|value| value.parse()).transpose()?.unwrap_or(30003);
    let slot: u8 = arguments.next().map(|value| value.parse()).transpose()?.unwrap_or(0);
    let hits: u32 = arguments.next().map(|value| value.parse()).transpose()?.unwrap_or(10);

    let mut auth = ServerConnection::connect((host.as_str(), auth_port)).await?;
    auth.handshake().await?;
    let login_key = auth.authenticate(&login, &password).await?;
    drop(auth);

    let mut game = ServerConnection::connect((host.as_str(), channel_port)).await?;
    game.handshake().await?;
    game.login_with_key(&login, login_key).await?;
    let me = game.select_character(slot).await?;
    game.enter_game().await?;
    println!("in the game as {} (vid {}) at ({}, {})", me.name, me.vid, me.x, me.y);

    // Collect the monsters in sight for a moment, then pick the nearest.
    let mut monsters = Vec::new();
    let collect = tokio::time::sleep(Duration::from_secs(SIGHT_COLLECTION_SECONDS));
    tokio::pin!(collect);
    loop {
        tokio::select! {
            () = &mut collect => break,
            event = game.next_event() => match event? {
                ServerEvent::CharacterAdded(add) if add.kind == CHARACTER_KIND_MONSTER && add.vid != me.vid => monsters.push(add),
                _ => {}
            },
        }
    }
    let distance = |x: i32, y: i32| (f64::from(x - me.x).powi(2) + f64::from(y - me.y).powi(2)).sqrt();
    let Some(target) = monsters.iter().min_by(|a, b| distance(a.x, a.y).total_cmp(&distance(b.x, b.y))) else { bail!("no monster in sight") };
    println!("target: monster vid {} race {} at ({}, {}), {:.0} units away", target.vid, target.race_num, target.x, target.y, distance(target.x, target.y));

    // The server trusts reported positions: stand on the monster, then hit it.
    game.send_move(MOVE_FUNCTION_WAIT, 0, 0, target.x, target.y, 0).await?;
    for hit in 1..=hits {
        game.send_attack(0, target.vid).await?;
        let reply = tokio::time::timeout(Duration::from_millis(REPLY_WAIT_MS), async {
            loop {
                let event = game.next_event().await?;
                if matches!(event, ServerEvent::TargetUpdated { .. } | ServerEvent::Died { .. }) {
                    return anyhow::Ok(event);
                }
            }
        })
        .await;
        match reply {
            Ok(event) => println!("hit {hit}: {:?}", event?),
            Err(_) => println!("hit {hit}: no reply"),
        }
        tokio::time::sleep(Duration::from_millis(HIT_INTERVAL_MS)).await;
    }
    Ok(())
}
