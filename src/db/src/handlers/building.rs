//! Buildings: `GD_CREATE_OBJECT`, `GD_DELETE_OBJECT` and `GD_UPDATE_LAND`. The db stores the change and relays it
//! to every core; booting cores get the current lands and objects in `DG_BOOT`.

use futures::future::BoxFuture;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::game_to_db::CreateObject;
use hyunasf_protocol::generated::headers::{db_to_game, game_to_db};
use hyunasf_protocol::wire::WireCodec;
use bytes::Bytes;
use tracing::{debug, error};

use super::guild::broadcast;
use crate::dispatch::{FrameHandler, HandlerContext, HandlerError, HandlerRegistry};
use crate::state::DbState;

/// Boot: the lands and objects start from what the boot tables read.
pub fn initialize_buildings(state: &DbState) {
    if let Some(data) = state.boot_data() {
        state.buildings.lock().expect("buildings poisoned").load(data.lands.clone(), data.objects.clone());
    }
}

/// `GD_CREATE_OBJECT`: stores a new building and announces it with its id.
pub struct CreateObjectHandler;

impl FrameHandler for CreateObjectHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = CreateObject::decode(&mut &frame.payload[..])?;
            let state = &context.state;
            let id = match state.building_store.insert_object(&request).await {
                Ok(0) => {
                    error!("cannot insert object");
                    return Ok(());
                }
                Ok(id) => id,
                Err(error) => {
                    error!(%error, "cannot insert object");
                    return Ok(());
                }
            };
            let object = state.buildings.lock().expect("buildings poisoned").add_object(id, &request);
            broadcast(state, db_to_game::CREATE_OBJECT, &object, None);
            Ok(())
        })
    }
}

/// `GD_DELETE_OBJECT` (`u32 id`): removes a building; an unknown id is only logged.
pub struct DeleteObjectHandler;

impl FrameHandler for DeleteObjectHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let id = u32::decode(&mut &frame.payload[..])?;
            let state = &context.state;
            match state.building_store.delete_object(id).await {
                Ok(true) => {}
                outcome => {
                    error!(id, ?outcome, "no object by id");
                    return Ok(());
                }
            }
            state.buildings.lock().expect("buildings poisoned").remove_object(id);
            state.peers.forward(db_to_game::DELETE_OBJECT, &Bytes::from(id.to_le_bytes().to_vec()), None, 0);
            Ok(())
        })
    }
}

/// `GD_UPDATE_LAND` (`u32 land id`, `u32 guild id`): a land changes owner; unknown lands are ignored.
pub struct UpdateLandHandler;

impl FrameHandler for UpdateLandHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let mut input = &frame.payload[..];
            let land_id = u32::decode(&mut input)?;
            let guild_id = u32::decode(&mut input)?;
            let state = &context.state;
            let land = state.buildings.lock().expect("buildings poisoned").assign_land(land_id, guild_id);
            let Some(land) = land else {
                debug!(land_id, "UPDATE_LAND: unknown land");
                return Ok(());
            };
            if let Err(error) = state.building_store.save_land_owner(land_id, guild_id).await {
                error!(land_id, %error, "saving the land owner failed");
            }
            broadcast(state, db_to_game::UPDATE_LAND, &land, None);
            Ok(())
        })
    }
}

/// Registers the building handlers.
pub fn register(registry: &mut HandlerRegistry) {
    registry.register(game_to_db::CREATE_OBJECT, CreateObjectHandler);
    registry.register(game_to_db::DELETE_OBJECT, DeleteObjectHandler);
    registry.register(game_to_db::UPDATE_LAND, UpdateLandHandler);
}
