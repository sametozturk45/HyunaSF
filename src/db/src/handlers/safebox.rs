//! Safebox and mall: `GD_SAFEBOX_LOAD`, `GD_MALL_LOAD`, `GD_SAFEBOX_SAVE`,
//! `GD_SAFEBOX_CHANGE_SIZE` and `GD_SAFEBOX_CHANGE_PASSWORD`.
//!
//! Items of both windows are written straight to SQL (see `is_directly_persisted_window`);
//! only the header row (size, password, gold) is handled here. The password is stored as a hash
//! ([`crate::safebox_password`]).

use anyhow::Context as _;
use bytes::{BufMut, BytesMut};
use futures::future::BoxFuture;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::headers::db_to_game;
use hyunasf_protocol::generated::tables::{SafeboxChangePasswordPacket, SafeboxChangeSizePacket, SafeboxLoadPacket, SafeboxTable};
use hyunasf_protocol::wire::WireCodec;
use tracing::{error, warn};

use crate::dispatch::{FrameHandler, HandlerContext, HandlerError};
use crate::safebox_password::{self, DEFAULT_SAFEBOX_PASSWORD, HASH_START};
use crate::state::DbState;

/// Which account-wide item window a load request is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StorageKind {
    Safebox,
    Mall,
}

impl StorageKind {
    /// SQL `window` ENUM value.
    fn window_name(self) -> &'static str {
        match self {
            Self::Safebox => "SAFEBOX",
            Self::Mall => "MALL",
        }
    }

    fn answer_header(self) -> u8 {
        match self {
            Self::Safebox => db_to_game::SAFEBOX_LOAD,
            Self::Mall => db_to_game::MALL_LOAD,
        }
    }
}

/// [`safebox_password::matches`] on a blocking thread: the runtime goes on while the hash is computed.
async fn password_matches(stored: Vec<u8>, typed: &[u8]) -> bool {
    let typed = typed.to_vec();
    tokio::task::spawn_blocking(move || safebox_password::matches(&stored, &typed)).await.unwrap_or_else(|error| {
        error!(%error, "checking a safebox password failed");
        false
    })
}

/// Stores the hash of `password` for the account.
async fn store_password(state: &DbState, account_id: u32, password: Vec<u8>) -> anyhow::Result<()> {
    let hash = tokio::task::spawn_blocking(move || safebox_password::hash(&password)).await??;
    Ok(state.safeboxes.set_password(account_id, &hash).await?)
}

/// Turns the passwords that are stored readable (rows of the original, or written by hand) into hashes. The service
/// does it before it serves anybody and does not start when it fails: the column would be too short for new passwords.
pub async fn protect_readable_passwords(state: &DbState) -> anyhow::Result<usize> {
    let readable = state.safeboxes.readable_passwords(HASH_START).await?;
    let count = readable.len();
    for (account_id, password) in readable {
        store_password(state, account_id, password).await.context("storing the hash of a safebox password (did tools/docker/mariadb/init/50_safebox_password.sql run?)")?;
    }
    Ok(count)
}

/// Shared load flow for safebox and mall.
async fn load_storage(context: &HandlerContext, frame: &DbFrame, kind: StorageKind) -> Result<(), HandlerError> {
    let request = SafeboxLoadPacket::decode(&mut &frame.payload[..])?;
    let typed_password = request.password.as_bytes();

    let stored = match context.state.safeboxes.find(request.id).await {
        Ok(stored) => stored,
        Err(error) => {
            error!(account_id = request.id, %error, "loading the safebox header failed");
            return Ok(());
        }
    };

    let mut table = SafeboxTable::default();
    match stored {
        // No row yet: only the default password opens an unbought safebox.
        None => {
            if typed_password != DEFAULT_SAFEBOX_PASSWORD {
                context.peer.send_empty(db_to_game::SAFEBOX_WRONG_PASSWORD, frame.handle);
                return Ok(());
            }
        }
        Some(stored) => {
            if !password_matches(stored.password, typed_password).await {
                context.peer.send_empty(db_to_game::SAFEBOX_WRONG_PASSWORD, frame.handle);
                return Ok(());
            }
            table.id = stored.account_id;
            // The mall always reports size 1 (the original overwrote it).
            table.size = if kind == StorageKind::Mall { 1 } else { stored.size };
        }
    }
    if table.id == 0 {
        table.id = request.id;
    }

    let items = match context.state.items.load_for_window(request.id, kind.window_name()).await {
        Ok(items) => items,
        Err(error) => {
            error!(account_id = request.id, window = kind.window_name(), %error, "loading safebox items failed");
            return Ok(());
        }
    };
    let mut items = items;
    // Queued awards of the account's login are delivered while the storage opens.
    super::item_award::deliver_awards(&context.state, request.login.to_text_lossy().as_str(), request.id, table.size, kind == StorageKind::Mall, &mut items).await;
    table.item_count = u16::try_from(items.len()).unwrap_or(u16::MAX);

    let mut payload = BytesMut::new();
    payload.put_slice(&table.to_wire_bytes());
    for item in &items {
        payload.put_slice(&item.to_wire_bytes());
    }
    context.peer.send_raw(kind.answer_header(), frame.handle, payload.freeze());
    Ok(())
}

/// `GD_SAFEBOX_LOAD`.
pub struct SafeboxLoadHandler;

impl FrameHandler for SafeboxLoadHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move { load_storage(context, &frame, StorageKind::Safebox).await })
    }
}

/// `GD_MALL_LOAD`.
pub struct MallLoadHandler;

impl FrameHandler for MallLoadHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move { load_storage(context, &frame, StorageKind::Mall).await })
    }
}

/// `GD_SAFEBOX_SAVE`: stores the gold only.
pub struct SafeboxSaveHandler;

impl FrameHandler for SafeboxSaveHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let table = SafeboxTable::decode(&mut &frame.payload[..])?;
            if let Err(error) = context.state.safeboxes.save_gold(table.id, table.gold).await {
                error!(account_id = table.id, %error, "saving the safebox gold failed");
            }
            Ok(())
        })
    }
}

/// `GD_SAFEBOX_CHANGE_SIZE`: answers `DG_SAFEBOX_CHANGE_SIZE` with the new size once stored.
///
/// Deviation: the original never sent this answer (it tested `uiNumRows`, which is always 0 for
/// INSERT/UPDATE), so the game never learned about an enlarged safebox until the next load.
pub struct SafeboxChangeSizeHandler;

impl FrameHandler for SafeboxChangeSizeHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = SafeboxChangeSizePacket::decode(&mut &frame.payload[..])?;
            match context.state.safeboxes.change_size(request.id, request.size).await {
                Ok(()) => {
                    context.peer.send_raw(db_to_game::SAFEBOX_CHANGE_SIZE, frame.handle, bytes::Bytes::copy_from_slice(&[request.size]));
                }
                Err(error) => warn!(account_id = request.id, %error, "changing the safebox size failed"),
            }
            Ok(())
        })
    }
}

/// `GD_SAFEBOX_CHANGE_PASSWORD`: answers a single flag byte, 1 = changed, 0 = wrong old password.
///
/// Deviations: the old password must match exactly, as it must to open the safebox (the original ignored upper and
/// lower case here, which a hash cannot); and a password that could not be stored is answered with 0 (the original
/// said "changed").
pub struct SafeboxChangePasswordHandler;

impl FrameHandler for SafeboxChangePasswordHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = SafeboxChangePasswordPacket::decode(&mut &frame.payload[..])?;
            let stored = match context.state.safeboxes.password(request.id).await {
                Ok(stored) => stored,
                Err(error) => {
                    error!(account_id = request.id, %error, "reading the safebox password failed");
                    return Ok(());
                }
            };
            let accepted = match stored {
                Some(stored) => password_matches(stored, request.old_password.as_bytes()).await,
                None => false,
            };
            let changed = accepted && match store_password(&context.state, request.id, request.new_password.as_bytes().to_vec()).await {
                Ok(()) => true,
                Err(error) => {
                    error!(account_id = request.id, %error, "storing the safebox password failed");
                    false
                }
            };
            context.peer.send_raw(db_to_game::SAFEBOX_CHANGE_PASSWORD_ANSWER, frame.handle, bytes::Bytes::copy_from_slice(&[u8::from(changed)]));
            Ok(())
        })
    }
}
