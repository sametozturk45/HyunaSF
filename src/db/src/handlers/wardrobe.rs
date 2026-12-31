//! The wardrobe (HyunaSF messages, see `hyunasf_protocol::wardrobe`): breaking a costume into a look, the worn looks and
//! the presets. The stored wardrobe itself goes out with the character ([`super::player`]).

use bytes::Bytes;
use futures::future::BoxFuture;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::message_codec::MessageCodec;
use hyunasf_protocol::wardrobe::headers::{DB_TO_GAME_WARDROBE, GAME_TO_DB_WARDROBE};
use hyunasf_protocol::wardrobe::{BreakRefusal, WardrobeAnswer, WardrobeRequest};
use tracing::{error, info};

use crate::dispatch::{FrameHandler, HandlerContext, HandlerError, HandlerRegistry};
use crate::repository::wardrobe::LookExchange;

pub fn register(registry: &mut HandlerRegistry) {
    registry.register(GAME_TO_DB_WARDROBE, WardrobeHandler);
}

struct WardrobeHandler;

impl FrameHandler for WardrobeHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let store = &context.state.wardrobes;
            let (player_id, result) = match WardrobeRequest::from_message_bytes(&frame.payload)? {
                WardrobeRequest::Break { player_id, item_id, vnum } => {
                    let answer = match break_costume(context, player_id, item_id, vnum).await {
                        Ok(()) => WardrobeAnswer::Broken { item_id, vnum },
                        Err(refusal) => WardrobeAnswer::NotBroken { item_id, refusal },
                    };
                    send(context, frame.handle, &answer);
                    return Ok(());
                }
                WardrobeRequest::KeepLooks { player_id, looks } => (player_id, store.keep_looks(player_id, &looks).await),
                WardrobeRequest::KeepPreset { player_id, preset } => (player_id, store.keep_preset(player_id, &preset).await),
                WardrobeRequest::DeletePreset { player_id, number } => (player_id, store.delete_preset(player_id, number).await),
                WardrobeRequest::Empty { player_id } => {
                    // The change of the sex that emptied it is stored first: a crash in between must not leave the
                    // character with the old sex and without its looks.
                    context.state.cache.write_character(player_id).await;
                    (player_id, store.empty(player_id).await)
                }
            };
            if let Err(error) = result {
                error!(player_id, %error, "storing the looks of a character failed");
            }
            Ok(())
        })
    }
}

/// The item is deleted and its look stored, or nothing happens at all.
async fn break_costume(context: &HandlerContext, player_id: u32, item_id: u32, vnum: u32) -> Result<(), BreakRefusal> {
    let state = &context.state;
    let exchange = state.wardrobes.exchange_item(player_id, item_id, vnum);
    let result = state.cache.exchange_item(item_id, player_id, vnum, exchange, |result| matches!(result, Ok(LookExchange::Done))).await;
    match result.ok_or(BreakRefusal::Gone)? {
        Ok(LookExchange::Done) => {
            info!(player_id, item_id, vnum, "costume broken into a look");
            Ok(())
        }
        Ok(LookExchange::AlreadyOwned) => Err(BreakRefusal::Owned),
        Err(error) => {
            error!(player_id, item_id, vnum, %error, "breaking a costume failed");
            Err(BreakRefusal::Failed)
        }
    }
}

/// Sends the wardrobe of a character that is being loaded. One that cannot be read must not keep the player out of the
/// game: the character comes without it, and the core then refuses every change to it.
pub(super) async fn deliver(context: &HandlerContext, handle: u32, player_id: u32) {
    match context.state.wardrobes.load(player_id).await {
        Ok(wardrobe) => send(context, handle, &WardrobeAnswer::Delivered { wardrobe }),
        Err(error) => error!(player_id, %error, "loading the wardrobe failed"),
    }
}

fn send(context: &HandlerContext, handle: u32, answer: &WardrobeAnswer) {
    context.peer.send_raw(DB_TO_GAME_WARDROBE, handle, Bytes::from(answer.to_message_bytes()));
}
