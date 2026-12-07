//! Character lifecycle packets: `GD_PLAYER_CREATE` and `GD_PLAYER_DELETE`, plus the logout hook that
//! starts the cache expiry countdown.

use bytes::Bytes;
use futures::future::BoxFuture;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::db_to_game::CreateSuccess;
use hyunasf_protocol::generated::headers::db_to_game;
use hyunasf_protocol::generated::tables::{PlayerCreatePacket, PlayerDeletePacket, SimplePlayer};
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use tracing::{error, info, warn};

use crate::cache::CacheService;
use crate::dispatch::{FrameHandler, HandlerContext, HandlerError};
use crate::login::normalize_login;
use crate::state::AccountSessionListener;
use std::sync::Arc;

/// Number of trailing `social_id` characters the delete private code is compared with.
const PRIVATE_CODE_LENGTH: usize = 7;

/// Outcome of the create steps; each maps to one reply header.
enum CreateOutcome {
    Created(SimplePlayer),
    Exists,
    Failed,
}

/// `GD_PLAYER_CREATE`: validates the slot and name, inserts the character and links it to the account.
pub struct PlayerCreateHandler;

impl FrameHandler for PlayerCreateHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = PlayerCreatePacket::decode(&mut &frame.payload[..])?;
            let outcome = match create_character(context, &request).await {
                Ok(outcome) => outcome,
                Err(error) => {
                    error!(account_id = request.account_id, %error, "character creation failed");
                    CreateOutcome::Failed
                }
            };
            let peer = &context.peer;
            match outcome {
                CreateOutcome::Created(player) => {
                    info!(account_id = request.account_id, player_id = player.id, name = %player.name.to_text_lossy(), "character created");
                    context.state.create_throttle.record(request.account_id);
                    peer.send_packet(
                        db_to_game::PLAYER_CREATE_SUCCESS,
                        frame.handle,
                        &CreateSuccess { account_character_index: request.account_index, player },
                    );
                }
                CreateOutcome::Exists => {
                    peer.send_empty(db_to_game::PLAYER_CREATE_ALREADY, frame.handle);
                }
                CreateOutcome::Failed => {
                    peer.send_empty(db_to_game::PLAYER_CREATE_FAILED, frame.handle);
                }
            }
            Ok(())
        })
    }
}

async fn create_character(context: &HandlerContext, request: &PlayerCreatePacket) -> Result<CreateOutcome, sqlx::Error> {
    let state = &context.state;
    if state.create_throttle.is_cooling_down(request.account_id) {
        return Ok(CreateOutcome::Failed);
    }

    // The slot must exist and be empty.
    match state.characters.slot_player_id(request.account_id, request.account_index).await? {
        None => return Ok(CreateOutcome::Failed),
        Some(player_id) if player_id > 0 => return Ok(CreateOutcome::Exists),
        Some(_) => {}
    }
    if state.characters.name_exists(request.player_table.name.as_bytes()).await? {
        return Ok(CreateOutcome::Exists);
    }

    let template = &request.player_table;
    let Some(player_id) = state.characters.insert(request.account_id, template).await? else { return Ok(CreateOutcome::Exists) };

    if !state.characters.assign_slot(request.account_id, request.account_index, player_id).await? {
        error!(account_id = request.account_id, player_id, "linking the new character to its account failed; rolling back");
        state.characters.delete_character_row(player_id).await?;
        return Ok(CreateOutcome::Failed);
    }

    // The creation reply shows level 1 regardless of the template (original behaviour).
    Ok(CreateOutcome::Created(SimplePlayer {
        id: player_id,
        name: FixedCString::from_bytes(template.name.as_bytes()),
        job: template.job as u8,
        level: 1,
        play_minutes: 0,
        st: template.st as u8,
        ht: template.ht as u8,
        dx: template.dx as u8,
        iq: template.iq as u8,
        main_part: u32::from(template.part_base),
        x: template.x,
        y: template.y,
        mount_vnum: template.mount_vnum,
        pet_vnum: template.pet_vnum,
        costume_armor: template.costume_armor,
        costume_hair: template.costume_hair,
        costume_weapon: template.costume_weapon,
        ..SimplePlayer::default()
    }))
}

/// `GD_PLAYER_DELETE`: checks the private code and level limits, archives the character into
/// `player_deleted` and removes it together with its items, quests, affects and social links.
///
/// Not ported yet: the original also refused while the character had an Ikarus offline shop (S7).
pub struct PlayerDeleteHandler;

impl FrameHandler for PlayerDeleteHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = PlayerDeletePacket::decode(&mut &frame.payload[..])?;
            // Malformed requests get no reply at all in the original.
            if request.login.as_bytes().is_empty() || request.player_id == 0 || usize::from(request.account_index) >= crate::repository::account::PLAYER_SLOTS {
                return Ok(());
            }
            let reply = match delete_character(context, &request).await {
                Ok(true) => db_to_game::PLAYER_DELETE_SUCCESS,
                Ok(false) => db_to_game::PLAYER_DELETE_FAILED,
                Err(error) => {
                    error!(player_id = request.player_id, %error, "character deletion failed");
                    db_to_game::PLAYER_DELETE_FAILED
                }
            };
            context.peer.send_raw(reply, frame.handle, Bytes::copy_from_slice(&[request.account_index]));
            Ok(())
        })
    }
}

/// True when the character was deleted, false when the request must be answered with a failure.
async fn delete_character(context: &HandlerContext, request: &PlayerDeletePacket) -> Result<bool, sqlx::Error> {
    let state = &context.state;
    let login = normalize_login(&request.login.to_text_lossy());
    let refuse = |reason: &str| {
        info!(player_id = request.player_id, %login, reason, "character deletion refused");
        Ok(false)
    };

    // The private code is the last 7 characters of the account's social id.
    let Some(social_id) = state.logins.social_id_of(&login) else { return refuse("account not logged in") };
    let expected = social_id.as_bytes();
    let code_matches = expected.len() >= PRIVATE_CODE_LENGTH
        && request.private_code.as_bytes().get(..PRIVATE_CODE_LENGTH) == Some(&expected[expected.len() - PRIVATE_CODE_LENGTH..]);
    if !code_matches {
        return refuse("private code mismatch");
    }

    let (upper, lower) = (i64::from(state.config.player_delete_level_limit), i64::from(state.config.player_delete_level_limit_lower));
    let outside_limits = |level: i64| level >= upper || level < lower;
    if let Some(cached) = state.cache.get_player_for_load(request.player_id)
        && outside_limits(i64::from(cached.level))
    {
        return refuse("level outside the allowed range (cached)");
    }

    let Some(character) = state.characters.find_in_slot(request.account_index, request.player_id).await? else { return refuse("no such character in the slot") };
    if outside_limits(character.level) {
        return refuse("level outside the allowed range");
    }

    if !state.characters.archive(request.player_id).await? {
        return refuse("archiving failed");
    }
    info!(player_id = request.player_id, "character archived");

    // Cached state must not be written back after the rows are gone.
    state.cache.discard_character(request.player_id).await;

    if !state.characters.clear_slot(request.account_index, request.player_id).await? {
        warn!(player_id = request.player_id, "clearing the account slot failed");
        return refuse("slot update failed");
    }
    state.characters.purge(request.player_id, &character.name).await?;
    Ok(true)
}

/// Starts the cache expiry countdown of every character of an account that logged out
/// (original `InsertLogoutPlayer`).
pub struct PlayerCacheLogoutListener {
    cache: Arc<CacheService>,
}

impl PlayerCacheLogoutListener {
    pub fn new(cache: Arc<CacheService>) -> Self {
        Self { cache }
    }
}

impl AccountSessionListener for PlayerCacheLogoutListener {
    fn on_account_logout(&self, player_ids: &[u32]) {
        for player_id in player_ids {
            self.cache.record_logout(*player_id);
        }
    }
}
