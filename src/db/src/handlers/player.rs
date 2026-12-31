//! Character data packets: `GD_PLAYER_LOAD`, `GD_PLAYER_SAVE`, `GD_QUEST_SAVE`, `GD_ADD_AFFECT`, `GD_REMOVE_AFFECT`.

use bytes::{BufMut, Bytes, BytesMut};
use futures::future::BoxFuture;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::common_packets::{AffectElement, BlockChat, NeedLoginLogInfo};
use hyunasf_protocol::generated::game_to_db::{AddAffect, RemoveAffect};
use hyunasf_protocol::generated::headers::db_to_game;
use hyunasf_protocol::generated::tables::{PlayerItem, PlayerLoadPacket, PlayerTable, QuestTable};
use hyunasf_protocol::wire::WireCodec;
use tracing::{debug, error, info, warn};

use crate::dispatch::{FrameHandler, HandlerContext, HandlerError};

/// Concatenates `count: u32` and the wire form of every element (the layout of the item/quest/affect load packets).
fn counted_list<T: WireCodec>(elements: &[T]) -> Bytes {
    let mut payload = BytesMut::with_capacity(4 + elements.len() * T::WIRE_SIZE);
    payload.put_u32_le(u32::try_from(elements.len()).expect("element count fits the wire format"));
    for element in elements {
        payload.put_slice(&element.to_wire_bytes());
    }
    payload.freeze()
}

/// `GD_PLAYER_LOAD`: sends the character, its items, quests and affects.
///
/// Reply order (same as the original): `PLAYER_LOAD_SUCCESS`, `NEED_LOGIN_LOG` (when the account switched
/// character), the wardrobe (HyunaSF, [`super::wardrobe`]), `ITEM_LOAD`, `QUEST_LOAD`, `AFFECT_LOAD`.
///
/// Deviation: when the load fails (unknown character, or the account is already playing) the original
/// still answered the already issued item/quest/affect queries and left an item cache set behind for a
/// player nobody loaded. Here a failed load sends `PLAYER_LOAD_FAILED` and nothing else.
pub struct PlayerLoadHandler;

impl FrameHandler for PlayerLoadHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = PlayerLoadPacket::decode(&mut &frame.payload[..])?;
            load_player(context, frame.handle, &request).await
        })
    }
}

async fn load_player(context: &HandlerContext, handle: u32, request: &PlayerLoadPacket) -> Result<(), HandlerError> {
    let (state, peer) = (&context.state, &context.peer);
    let fail = |reason: &str| {
        info!(player_id = request.player_id, account_id = request.account_id, reason, "player load failed");
        peer.send_empty(db_to_game::PLAYER_LOAD_FAILED, handle);
    };

    // Nobody changes a stored character while it is being loaded (`management::actions`).
    let _loading = state.cache.use_stored_characters().await;

    // A returning account keeps the caches of all its characters alive.
    for player_id in state.logins.player_ids_of_account(request.account_id) {
        state.cache.cancel_logout(player_id);
    }

    // Cache first: it holds changes that were not written to SQL yet.
    let cached = state.cache.get_player_for_load(request.player_id);
    let from_cache = cached.is_some();
    let mut player = match cached {
        Some(player) => player,
        None => match state.players.load(request.player_id).await {
            Ok(Some(player)) => player,
            Ok(None) => {
                fail("unknown character");
                return Ok(());
            }
            Err(error) => {
                error!(player_id = request.player_id, %error, "loading the character failed");
                fail("database error");
                return Ok(());
            }
        },
    };

    if !state.logins.begin_play(request.account_id) {
        fail("account missing or already playing");
        return Ok(());
    }
    // This server has no billing, so there are no premium times to merge in.
    player.premium_times = [0; 9];

    peer.send_packet(db_to_game::PLAYER_LOAD_SUCCESS, handle, &player);
    if state.logins.note_last_player(request.account_id, player.id) {
        peer.send_packet(db_to_game::NEED_LOGIN_LOG, handle, &NeedLoginLogInfo { player_id: player.id });
    }
    debug!(player_id = player.id, from_cache, "player loaded");

    // Before the items: the core dresses the character when they arrive.
    super::wardrobe::deliver(context, handle, player.id).await;

    let items = load_items(context, &player).await?;
    peer.send_raw(db_to_game::ITEM_LOAD, handle, counted_list(&items));

    // The original cache-hit path skipped zero-valued quests, the database path returned all of them.
    let quests = state.quests.load(player.id, from_cache).await?;
    peer.send_raw(db_to_game::QUEST_LOAD, handle, counted_list(&quests));

    // Remind every core of the gifts this account still has waiting (original `ItemAward`).
    if let Some(login) = state.logins.login_of_account(request.account_id) {
        super::item_award::announce_gifts(state, &state.item_awards.gift_notices_for(&login));
    }

    let affects = state.affects.load(player.id).await?;
    let mut payload = BytesMut::new();
    payload.put_u32_le(player.id);
    payload.put_slice(&counted_list(&affects));
    peer.send_raw(db_to_game::AFFECT_LOAD, handle, payload.freeze());
    Ok(())
}

/// Items of a loaded character: from the item cache when its set exists, otherwise from SQL (which
/// then opens the set so later saves are cached).
async fn load_items(context: &HandlerContext, player: &PlayerTable) -> Result<Vec<PlayerItem>, HandlerError> {
    let cache = &context.state.cache;
    if cache.has_owner_set(player.id) {
        return Ok(cache.items_of_owner(player.id).into_iter().filter(|item| item.vnum != 0).collect());
    }
    let items = context.state.items.load_for_owner(player.id).await?;
    cache.open_owner_set(player.id);
    for item in &items {
        cache.insert_loaded_item(item.clone());
    }
    Ok(items)
}

/// `GD_PLAYER_SAVE`: the whole character row goes into the write-behind cache.
pub struct PlayerSaveHandler;

impl FrameHandler for PlayerSaveHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let player = PlayerTable::decode(&mut &frame.payload[..])?;
            debug!(player_id = player.id, "player save -> cache");
            context.state.cache.put_player(player);
            Ok(())
        })
    }
}

/// `GD_QUEST_SAVE`: a list of quest rows; value 0 deletes, anything else replaces. Written at once.
pub struct QuestSaveHandler;

impl FrameHandler for QuestSaveHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            if !frame.payload.len().is_multiple_of(QuestTable::WIRE_SIZE) {
                warn!(length = frame.payload.len(), element_size = QuestTable::WIRE_SIZE, "invalid quest save packet size");
                return Ok(());
            }
            let input = &mut &frame.payload[..];
            while !input.is_empty() {
                let quest = QuestTable::decode(input)?;
                if let Err(error) = context.state.quests.save(&quest).await {
                    error!(player_id = quest.pid, %error, "quest save failed");
                }
            }
            Ok(())
        })
    }
}

/// `GD_ADD_AFFECT`: `REPLACE INTO affect`.
pub struct AddAffectHandler;

impl FrameHandler for AddAffectHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = AddAffect::decode(&mut &frame.payload[..])?;
            if let Err(error) = context.state.affects.add(request.pid, &request.elem).await {
                error!(player_id = request.pid, %error, "affect add failed");
            }
            Ok(())
        })
    }
}

/// `GD_REMOVE_AFFECT`: `DELETE FROM affect`.
pub struct RemoveAffectHandler;

impl FrameHandler for RemoveAffectHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = RemoveAffect::decode(&mut &frame.payload[..])?;
            if let Err(error) = context.state.affects.remove(request.pid, request.kind, request.apply_on).await {
                error!(player_id = request.pid, %error, "affect remove failed");
            }
            Ok(())
        })
    }
}

/// Affect type the game core uses for "chat blocked" (original constant in `BlockChat`).
const AFFECT_BLOCK_CHAT: u32 = 223;

/// `GD_BLOCK_CHAT`: gives the named character a chat block affect for the requested duration.
pub struct BlockChatHandler;

impl FrameHandler for BlockChatHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = BlockChat::decode(&mut &frame.payload[..])?;
            let state = &context.state;
            let player_id = match state.characters.find_id_by_name(request.name.as_bytes()).await {
                Ok(Some(player_id)) => player_id,
                Ok(None) => return Ok(()), // unknown name: nothing to do (like the original)
                Err(error) => {
                    error!(%error, "looking up the character to block failed");
                    return Ok(());
                }
            };
            let element = AffectElement { kind: AFFECT_BLOCK_CHAT, apply_on: 0, apply_value: 0, flag: 0, duration: request.duration, sp_cost: 0 };
            if let Err(error) = state.affects.add(player_id, &element).await {
                error!(player_id, %error, "adding the chat block failed");
            }
            Ok(())
        })
    }
}
