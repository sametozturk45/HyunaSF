//! Login session packets (port of `ClientManagerLogin.cpp` and the login parts of `ClientManager.cpp`).
//!
//! Flow: the auth core announces a login key (`GD_AUTH_LOGIN`); when the client reaches a game
//! core, that core presents the key (`GD_LOGIN_BY_KEY`) and receives the account with its
//! character list (`DG_LOGIN_SUCCESS`). Cores also report logouts, player counts and re-announce
//! their connected accounts after a restart (`GD_SETUP`).

use bytes::Bytes;
use futures::future::BoxFuture;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::db_to_game::LoginAlready;
use hyunasf_protocol::generated::game_to_db::{AuthLogin, LoginByKey, Setup};
use hyunasf_protocol::generated::common_packets::{DC, LoginOnSetup, NeedLoginLogInfo};
use hyunasf_protocol::generated::headers::db_to_game;
use hyunasf_protocol::generated::tables::{AccountTable, LogoutPacket, PlayerCountPacket, PlayerTable, SimplePlayer};
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use tracing::{debug, info, warn};

use crate::dispatch::{FrameHandler, HandlerContext, HandlerError};
use crate::login::{NewLogin, RestoredLogin, normalize_login};
use crate::state::{DbState, PeerLifecycleListener};

/// `GD_AUTH_LOGIN`: the auth core registers a freshly issued login key.
pub struct AuthLoginHandler;

impl FrameHandler for AuthLoginHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = AuthLogin::decode(&mut &frame.payload[..])?;
            let login = normalize_login(&request.login.to_text_lossy());
            debug!(account_id = request.id, %login, login_key = request.login_key, "auth login");

            let accepted = context.state.logins.register_auth_login(&NewLogin {
                account_id: request.id,
                login_key: request.login_key,
                login,
                social_id: request.social_id.to_text_lossy(),
                hwid: request.hwid.to_text_lossy(),
                client_key: request.client_key,
            });
            if !accepted {
                warn!(login_key = request.login_key, "login key already in use");
            }
            context.peer.send_raw(db_to_game::AUTH_LOGIN, frame.handle, Bytes::from_static(if accepted { &[1] } else { &[0] }));
            Ok(())
        })
    }
}

/// `GD_LOGIN_BY_KEY`: a game core validates a client's login key and fetches the character list.
pub struct LoginByKeyHandler;

impl FrameHandler for LoginByKeyHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = LoginByKey::decode(&mut &frame.payload[..])?;
            handle_login_by_key(context, frame.handle, &request).await;
            Ok(())
        })
    }
}

/// Original `CreateAccountPlayerDataFromRes` cache override: the selection list entry shows the cached state.
fn apply_cached_player(slot: &mut SimplePlayer, cached: &PlayerTable) {
    use hyunasf_protocol::generated::constants::{PART_ACCE, PART_HAIR, PART_MAIN};
    slot.name = FixedCString::from_bytes(cached.name.as_bytes());
    slot.job = cached.job as u8;
    slot.level = cached.level;
    slot.play_minutes = cached.playtime as u32;
    slot.st = cached.st as u8;
    slot.ht = cached.ht as u8;
    slot.dx = cached.dx as u8;
    slot.iq = cached.iq as u8;
    slot.main_part = cached.parts[PART_MAIN as usize];
    slot.hair_part = cached.parts[PART_HAIR as usize];
    slot.acce_part = cached.parts[PART_ACCE as usize];
    slot.mount_vnum = cached.mount_vnum;
    slot.pet_vnum = cached.pet_vnum;
    slot.costume_armor = cached.costume_armor;
    slot.costume_hair = cached.costume_hair;
    slot.costume_weapon = cached.costume_weapon;
    slot.x = cached.x;
    slot.y = cached.y;
    slot.skill_group = cached.skill_group;
    slot.change_name = 0;
}

async fn handle_login_by_key(context: &HandlerContext, handle: u32, request: &LoginByKey) {
    let (state, peer) = (&context.state, &context.peer);
    let login = normalize_login(&request.login.to_text_lossy());
    let reject = |reason: &str| {
        info!(%login, login_key = request.login_key, reason, "login by key rejected");
        peer.send_empty(db_to_game::LOGIN_NOT_EXIST, handle);
    };

    let Some(session) = state.logins.find_by_key(request.login_key) else { return reject("unknown login key") };

    // The original checks "already logged on" before comparing login name and client key.
    if state.logins.is_logon(&session.login) {
        info!(%login, "login by key rejected: already logged on");
        peer.send_packet(db_to_game::LOGIN_ALREADY, handle, &LoginAlready { login: FixedCString::from_text(&login) });
        return;
    }
    if session.login != login {
        return reject("login name differs");
    }
    if session.client_key != request.client_key {
        return reject("client key differs");
    }

    let loaded = async {
        let index = state.accounts.load_or_create_player_index(session.account_id).await?;
        let players = state.accounts.load_account_players(session.account_id).await?;
        Ok::<_, sqlx::Error>((index, players))
    }
    .await;
    let (index, players) = match loaded {
        Ok((Some(index), players)) => (index, players),
        Ok((None, _)) => return reject("account has no player index"),
        Err(error) => {
            warn!(%login, %error, "loading the account failed");
            return reject("database error");
        }
    };

    // The account row sent to the core: identity, empire and the character slots.
    let mut account = AccountTable { id: session.account_id, empire: index.empire, ..AccountTable::default() };
    account.login = FixedCString::from_text(&session.login);
    account.passwd = FixedCString::from_text("TEMP");
    account.social_id = FixedCString::from_text(&session.social_id);
    account.hwid = FixedCString::from_text(&session.hwid);
    account.status = FixedCString::from_text("OK");
    for (slot, player_id) in account.players.iter_mut().zip(index.player_ids) {
        slot.id = player_id;
    }
    for row in &players {
        if let Some(slot) = account.players.iter_mut().find(|slot| slot.id != 0 && slot.id == row.id) {
            *slot = row.to_simple_player();
        }
    }
    // The player cache holds changes that were not written to SQL yet, so it wins over the table rows.
    for slot in account.players.iter_mut().filter(|slot| slot.id != 0) {
        if let Some(cached) = state.cache.peek_player(slot.id) {
            apply_cached_player(slot, &cached);
        }
    }

    // The logon can still lose a race against a concurrent login of the same account.
    let client_ip = request.ip.to_text_lossy();
    if !state.logins.insert_logon(&session.login, peer.id(), &client_ip) {
        info!(%login, "login by key rejected: logged on concurrently");
        peer.send_packet(db_to_game::LOGIN_ALREADY, handle, &LoginAlready { login: FixedCString::from_text(&session.login) });
        return;
    }
    state.logins.store_account(&session.login, account.clone());
    info!(%login, account_id = session.account_id, characters = players.len(), "login by key accepted");
    peer.send_packet(db_to_game::LOGIN_SUCCESS, handle, &account);
}

/// `GD_LOGOUT`: the account left the game.
pub struct LogoutHandler;

impl FrameHandler for LogoutHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = LogoutPacket::decode(&mut &frame.payload[..])?;
            let login = normalize_login(&request.login.to_text_lossy());
            if login.is_empty() {
                return Ok(());
            }
            let state = &context.state;
            // Unknown accounts are ignored, like the original.
            let Some(player_ids) = state.logins.player_ids_of(&login) else { return Ok(()) };
            for listener in state.account_listeners() {
                listener.on_account_logout(&player_ids);
            }
            if state.logins.delete_logon(&login, context.peer.id()) {
                info!(%login, "logout");
            }
            Ok(())
        })
    }
}

/// `GD_DC`: forget the login key of a disconnected account.
pub struct DisconnectHandler;

impl FrameHandler for DisconnectHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = DC::decode(&mut &frame.payload[..])?;
            context.state.logins.delete_login_key(&normalize_login(&request.login.to_text_lossy()));
            Ok(())
        })
    }
}

/// `GD_VALID_LOGOUT`: the account's last-player marker is cleared.
pub struct ValidLogoutHandler;

impl FrameHandler for ValidLogoutHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = NeedLoginLogInfo::decode(&mut &frame.payload[..])?;
            // The original looks the record up by *account id* using this field.
            context.state.logins.reset_last_player_id(request.player_id);
            Ok(())
        })
    }
}

/// `GD_PLAYER_COUNT`: a core reports how many players it hosts.
pub struct PlayerCountHandler;

impl FrameHandler for PlayerCountHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let report = PlayerCountPacket::decode(&mut &frame.payload[..])?;
            context.peer.set_user_count(report.count);
            Ok(())
        })
    }
}

/// Keeps login sessions in step with the cores: replays the accounts a core re-announces in
/// `GD_SETUP` and drops the accounts of a core that disconnected.
pub struct LoginSessionListener;

impl PeerLifecycleListener for LoginSessionListener {
    fn on_peer_setup<'a>(&'a self, context: &'a HandlerContext, setup: &'a Setup, trailing: &'a [u8]) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let count = setup.login_count as usize;
            let needed = count.checked_mul(LoginOnSetup::WIRE_SIZE).filter(|needed| *needed <= trailing.len());
            let Some(_) = needed else {
                return Err(HandlerError::Protocol(format!("GD_SETUP announces {count} logins but carries only {} bytes", trailing.len())));
            };

            let mut records = trailing;
            let mut restored = 0;
            for _ in 0..count {
                let record = LoginOnSetup::decode(&mut records)?;
                let login = normalize_login(&record.login.to_text_lossy());
                let replay = RestoredLogin {
                    login: NewLogin {
                        account_id: record.id,
                        login_key: record.login_key,
                        login: login.clone(),
                        social_id: record.social_id.to_text_lossy(),
                        hwid: record.hwid.to_text_lossy(),
                        client_key: record.client_key,
                    },
                    ip: record.host.to_text_lossy(),
                };
                if context.state.logins.restore_login(&replay, context.peer.id()) {
                    restored += 1;
                } else {
                    info!(%login, "login replay skipped: account already logged on elsewhere");
                }
            }
            if count > 0 {
                info!(peer = context.peer.id(), announced = count, restored, "logins replayed from GD_SETUP");
            }
            Ok(())
        })
    }

    fn on_peer_disconnected<'a>(&'a self, state: &'a DbState, peer: &'a crate::peer::PeerHandle) -> BoxFuture<'a, ()> {
        Box::pin(async move { state.logins.remove_peer_logons(peer.id()) })
    }
}
