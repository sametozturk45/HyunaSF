//! Account maintenance packets: empire selection and character renaming.

use futures::future::BoxFuture;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::game_to_db::ChangeName;
use hyunasf_protocol::generated::headers::db_to_game;
use hyunasf_protocol::generated::tables::EmpireSelectPacket;
use hyunasf_protocol::wire::WireCodec;
use tracing::{info, warn};

use crate::dispatch::{FrameHandler, HandlerContext, HandlerError};

/// Start map and position of each empire's capital (`g_start_map` / `g_start_position`).
const EMPIRE_START_POINTS: [(u32, u32, u32); 3] = [
    (1, 469_300, 964_200),  // empire 1
    (21, 55_700, 157_900),  // empire 2
    (41, 969_600, 278_400), // empire 3
];

fn empire_start_point(empire: u8) -> Option<(u32, u32, u32)> {
    EMPIRE_START_POINTS.get(usize::from(empire).checked_sub(1)?).copied()
}

/// `GD_EMPIRE_SELECT`: stores the empire and moves every character of the account to its capital.
pub struct EmpireSelectHandler;

impl FrameHandler for EmpireSelectHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = EmpireSelectPacket::decode(&mut &frame.payload[..])?;
            // The original indexed its tables with the raw value (out of range = garbage).
            let Some((map_index, x, y)) = empire_start_point(request.empire) else {
                return Err(HandlerError::Protocol(format!("invalid empire {}", request.empire)));
            };
            let accounts = &context.state.accounts;
            accounts.set_empire(request.account_id, request.empire).await?;

            if let Some(index) = accounts.find_player_index(request.account_id).await? {
                for player_id in index.player_ids.into_iter().filter(|player_id| *player_id != 0) {
                    accounts.move_player(player_id, map_index, x, y).await?;
                }
            }
            info!(account_id = request.account_id, empire = request.empire, "empire selected");
            context.peer.send_raw(db_to_game::EMPIRE_SELECT, frame.handle, bytes::Bytes::copy_from_slice(&[request.empire]));
            Ok(())
        })
    }
}

/// `GD_CHANGE_NAME`: renames a character unless the name is taken.
pub struct ChangeNameHandler;

impl FrameHandler for ChangeNameHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = ChangeName::decode(&mut &frame.payload[..])?;
            let (accounts, peer) = (&context.state.accounts, &context.peer);
            let name = request.name.as_bytes();

            match accounts.is_name_taken_by_other(name, request.pid).await {
                Ok(true) => {
                    peer.send_empty(db_to_game::PLAYER_CREATE_ALREADY, frame.handle);
                    return Ok(());
                }
                Ok(false) => {}
                Err(error) => {
                    warn!(%error, "name availability check failed");
                    peer.send_empty(db_to_game::PLAYER_CREATE_FAILED, frame.handle);
                    return Ok(());
                }
            }
            accounts.rename_player(request.pid, name).await?;
            info!(player_id = request.pid, "character renamed");
            let confirmation = hyunasf_protocol::generated::db_to_game::ChangeName { pid: request.pid, name: request.name };
            peer.send_packet(db_to_game::CHANGE_NAME, frame.handle, &confirmation);
            Ok(())
        })
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/db/handlers/account.rs"]
mod tests;
