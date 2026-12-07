//! Monarchy packets: elections (`GD_ELECT_MONARCH`, `GD_CANDIDACY`, `GD_COME_TO_VOTE`), the treasuries
//! (`GD_ADD/DEC/TAKE_MONARCH_MONEY`), GM commands (`GD_RMCANDIDACY`, `GD_SETMONARCH`, `GD_RMMONARCH`) and the
//! transfer of the crown (`GD_CHANGE_MONARCH_LORD`).

use bytes::{BufMut, Bytes, BytesMut};
use futures::future::BoxFuture;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::common_packets::{ChangeMonarchLord, ChangeMonarchLordACK};
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use tracing::{debug, error, info, warn};

use crate::dispatch::{FrameHandler, HandlerContext, HandlerError, HandlerRegistry};
use crate::monarch::Deposit;
use crate::state::DbState;

/// Names in monarchy packets are 32 byte fields.
const NAME_FIELD_LENGTH: usize = 32;

fn name_field(name: &[u8]) -> FixedCString<32> {
    FixedCString::from_bytes(name)
}

/// The two-field reply of the GM commands: result flag and the name.
fn name_reply(result: i32, name: &FixedCString<32>) -> Bytes {
    let mut payload = BytesMut::with_capacity(4 + NAME_FIELD_LENGTH);
    payload.put_i32_le(result);
    name.encode(&mut payload);
    payload.freeze()
}

fn money_reply(empire: i32, money: i32) -> Bytes {
    let mut payload = BytesMut::with_capacity(8);
    payload.put_i32_le(empire);
    payload.put_i32_le(money);
    payload.freeze()
}

/// Boot: the monarchs start from what `DG_BOOT` tables were read with.
pub fn initialize_monarchy(state: &DbState) {
    if let Some(data) = state.boot_data() {
        state.monarchy.lock().expect("monarchy poisoned").load(data.monarch.clone(), data.monarch_candidacy.clone());
    }
}

/// `GD_ELECT_MONARCH` (`u32 selected`, `u32 voter`): one vote per player; answers `1` or `0` to the asker.
pub struct ElectMonarchHandler;

impl FrameHandler for ElectMonarchHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let mut input = &frame.payload[..];
            let selected = u32::decode(&mut input)?;
            let voter = u32::decode(&mut input)?;
            let accepted = context.state.monarchy.lock().expect("monarchy poisoned").vote(voter, selected);
            if accepted && let Err(error) = context.state.monarch_store.insert_vote(voter, selected).await {
                error!(voter, %error, "storing the monarch vote failed");
            }
            context.peer.send_raw(db_to_game::ELECT_MONARCH, frame.handle, Bytes::from(i32::from(accepted).to_le_bytes().to_vec()));
            Ok(())
        })
    }
}

/// `GD_CANDIDACY` (`u32 pid`, 32 byte name): registers a candidate and tells every core; a refusal only answers the asker with `0`.
pub struct CandidacyHandler;

impl FrameHandler for CandidacyHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let mut input = &frame.payload[..];
            let pid = u32::decode(&mut input)?;
            let name = FixedCString::<32>::decode(&mut input)?;
            let state = &context.state;
            let added = state.monarchy.lock().expect("monarchy poisoned").add_candidate(pid, name.as_bytes());
            if !added {
                debug!(pid, "monarch candidacy refused");
                context.peer.send_raw(db_to_game::CANDIDACY, frame.handle, name_reply(0, &name));
                return Ok(());
            }
            if let Err(error) = state.monarch_store.insert_candidate(pid).await {
                error!(pid, %error, "storing the candidacy failed");
            }
            let mut payload = BytesMut::new();
            payload.put_u32_le(pid);
            name.encode(&mut payload);
            state.peers.forward_replying(db_to_game::CANDIDACY, &payload.freeze(), context.peer.id(), frame.handle, 0);
            Ok(())
        })
    }
}

/// `GD_COME_TO_VOTE`: the original only tallied the votes for a log line; nothing is stored or sent.
pub struct ComeToVoteHandler;

impl FrameHandler for ComeToVoteHandler {
    fn handle<'a>(&'a self, _context: &'a HandlerContext, _frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            debug!("monarch vote tally requested (no effect)");
            Ok(())
        })
    }
}

/// Defines the two treasury handlers that answer every core with the requested amounts.
macro_rules! treasury_handler {
    ($handler:ident, $header:expr, |$book:ident, $empire:ident, $money:ident| $apply:expr) => {
        pub struct $handler;

        impl FrameHandler for $handler {
            fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
                Box::pin(async move {
                    let mut input = &frame.payload[..];
                    let $empire = i32::decode(&mut input)?;
                    let $money = i32::decode(&mut input)?;
                    let state = &context.state;
                    let changed_total = {
                        let mut $book = state.monarchy.lock().expect("monarchy poisoned");
                        $apply
                    };
                    if let Some(total) = changed_total {
                        if let Err(error) = state.monarch_store.save_money($empire as usize, total).await {
                            error!(empire = $empire, %error, "saving the monarch treasury failed");
                        }
                    }
                    // Answered to everybody even when nothing changed, like the original.
                    state.peers.forward_replying($header, &money_reply($empire, $money), context.peer.id(), frame.handle, 0);
                    Ok(())
                })
            }
        }
    };
}

treasury_handler!(AddMonarchMoneyHandler, db_to_game::ADD_MONARCH_MONEY, |book, empire, money| match book.add_money(empire, i64::from(money)) {
    Deposit::Stored(total) => Some(total),
    Deposit::OverLimit | Deposit::UnknownEmpire => None,
});
treasury_handler!(DecMonarchMoneyHandler, db_to_game::DEC_MONARCH_MONEY, |book, empire, money| book.dec_money(empire, i64::from(money)));

/// `GD_TAKE_MONARCH_MONEY` (`i32 empire`, `u32 pid`, `i32 money`): only the empire's monarch may take; the asker is
/// answered with the amount, or 0 when refused.
pub struct TakeMonarchMoneyHandler;

impl FrameHandler for TakeMonarchMoneyHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let mut input = &frame.payload[..];
            let empire = i32::decode(&mut input)?;
            let pid = u32::decode(&mut input)?;
            let money = i32::decode(&mut input)?;
            let state = &context.state;
            let total = state.monarchy.lock().expect("monarchy poisoned").take_money(empire, pid, i64::from(money));
            let granted = match total {
                Some(total) => {
                    if let Err(error) = state.monarch_store.save_money(empire as usize, total).await {
                        error!(empire, %error, "saving the monarch treasury failed");
                    }
                    money
                }
                None => 0,
            };
            context.peer.send_raw(db_to_game::TAKE_MONARCH_MONEY, frame.handle, money_reply(empire, granted));
            Ok(())
        })
    }
}

/// `GD_RMCANDIDACY` (32 byte name, GM command): removes a candidate. Everybody hears of a success, the asker of a failure.
pub struct RemoveCandidacyHandler;

impl FrameHandler for RemoveCandidacyHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let name = FixedCString::<32>::decode(&mut &frame.payload[..])?;
            info!(name = %name.to_text_lossy(), "[MONARCH_GM] remove candidacy");
            let state = &context.state;
            let removed = state.monarchy.lock().expect("monarchy poisoned").remove_candidate(name.as_bytes());
            match removed {
                Some(pid) => {
                    if let Err(error) = state.monarch_store.delete_candidate(pid).await {
                        error!(pid, %error, "deleting the candidacy failed");
                    }
                    state.peers.forward_replying(db_to_game::RMCANDIDACY, &name_reply(1, &name), context.peer.id(), frame.handle, frame.handle);
                }
                None => {
                    context.peer.send_raw(db_to_game::RMCANDIDACY, frame.handle, name_reply(0, &name));
                }
            }
            Ok(())
        })
    }
}

/// `GD_SETMONARCH` (32 byte name, GM command): crowns the character in the empire of its account. The answers use
/// the `RMCANDIDACY` header, as in the original (the game ignores them).
///
/// DEVIATION: the original wrote the crown with an SQL statement naming a column that does not exist, so no monarch
/// survived a restart; the statement is corrected here.
pub struct SetMonarchHandler;

impl FrameHandler for SetMonarchHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let name = FixedCString::<32>::decode(&mut &frame.payload[..])?;
            info!(name = %name.to_text_lossy(), "[MONARCH_GM] set monarch");
            let state = &context.state;
            let found = match state.monarch_store.find_player_by_name(name.as_bytes()).await {
                Ok(found) => found,
                Err(error) => {
                    error!(%error, "looking up the new monarch failed");
                    None
                }
            };
            let Some(player) = found else {
                context.peer.send_raw(db_to_game::RMCANDIDACY, frame.handle, name_reply(0, &name));
                return Ok(());
            };
            state.monarchy.lock().expect("monarchy poisoned").crown(player.empire, player.player_id, &player.name, player.gold);
            if let Err(error) = state.monarch_store.replace_monarch(player.empire, player.player_id, player.gold).await {
                error!(empire = player.empire, %error, "storing the new monarch failed");
            }
            state.peers.forward_replying(db_to_game::RMCANDIDACY, &name_reply(1, &name), context.peer.id(), frame.handle, frame.handle);
            Ok(())
        })
    }
}

/// `GD_RMMONARCH` (32 byte name, GM command): dethrones the monarch with this name.
///
/// DEVIATION: the original deleted the SQL row but never cleared its memory (its success test looked at the
/// number of rows of a DELETE, which is always 0) and always answered failure; here the monarch is removed from
/// memory as well and a success is announced to every core.
pub struct RemoveMonarchHandler;

impl FrameHandler for RemoveMonarchHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let name = FixedCString::<32>::decode(&mut &frame.payload[..])?;
            info!(name = %name.to_text_lossy(), "[MONARCH_GM] remove monarch");
            let state = &context.state;
            let empire = state.monarchy.lock().expect("monarchy poisoned").empire_of_monarch(name.as_bytes());
            let Some(empire) = empire else {
                context.peer.send_raw(db_to_game::RMCANDIDACY, frame.handle, name_reply(0, &name));
                return Ok(());
            };
            if let Err(error) = state.monarch_store.delete_monarch(empire).await {
                error!(empire, %error, "deleting the monarch failed");
            }
            state.monarchy.lock().expect("monarchy poisoned").dethrone(empire);
            state.peers.forward_replying(db_to_game::RMMONARCH, &name_reply(1, &name), context.peer.id(), frame.handle, frame.handle);
            Ok(())
        })
    }
}

/// `GD_CHANGE_MONARCH_LORD` (`u8 empire`, `u32 pid`): hands the crown to another character of the same empire, then
/// tells every peer the change and the new monarch table.
pub struct ChangeMonarchLordHandler;

impl FrameHandler for ChangeMonarchLordHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = ChangeMonarchLord::decode(&mut &frame.payload[..])?;
            let state = &context.state;
            let eligible = match state.monarch_store.eligible_lord(request.pid, request.empire).await {
                Ok(eligible) => eligible,
                Err(error) => {
                    error!(%error, "checking the new monarch failed");
                    return Ok(());
                }
            };
            let Some((name, date)) = eligible else {
                warn!(pid = request.pid, empire = request.empire, "monarch change refused: not a character of that empire");
                return Ok(());
            };
            match state.monarch_store.change_lord(request.empire, request.pid).await {
                Ok(true) => {}
                outcome => {
                    debug!(?outcome, empire = request.empire, "monarch row not changed");
                    return Ok(());
                }
            }
            match state.boot_tables.load_monarch().await {
                Ok(loaded) => state.monarchy.lock().expect("monarchy poisoned").merge_loaded(&loaded),
                Err(error) => error!(%error, "reloading the monarchs failed"),
            }
            let ack = ChangeMonarchLordACK { empire: request.empire, pid: request.pid, name: name_field(&name), date: name_field(date.as_bytes()) };
            let info = state.monarchy.lock().expect("monarchy poisoned").info().clone();
            state.peers.forward_to_every_peer(db_to_game::CHANGE_MONARCH_LORD_ACK, &Bytes::from(ack.to_wire_bytes()));
            state.peers.forward_to_every_peer(db_to_game::UPDATE_MONARCH_INFO, &Bytes::from(info.to_wire_bytes()));
            Ok(())
        })
    }
}

/// Registers the monarchy handlers.
pub fn register(registry: &mut HandlerRegistry) {
    registry.register(game_to_db::ELECT_MONARCH, ElectMonarchHandler);
    registry.register(game_to_db::CANDIDACY, CandidacyHandler);
    registry.register(game_to_db::COME_TO_VOTE, ComeToVoteHandler);
    registry.register(game_to_db::ADD_MONARCH_MONEY, AddMonarchMoneyHandler);
    registry.register(game_to_db::DEC_MONARCH_MONEY, DecMonarchMoneyHandler);
    registry.register(game_to_db::TAKE_MONARCH_MONEY, TakeMonarchMoneyHandler);
    registry.register(game_to_db::RMCANDIDACY, RemoveCandidacyHandler);
    registry.register(game_to_db::SETMONARCH, SetMonarchHandler);
    registry.register(game_to_db::RMMONARCH, RemoveMonarchHandler);
    registry.register(game_to_db::CHANGE_MONARCH_LORD, ChangeMonarchLordHandler);
}
