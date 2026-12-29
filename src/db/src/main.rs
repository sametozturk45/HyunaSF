//! Entry point of the database service.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use hyunasf_common::config::LegacyConfig;
use hyunasf_common::{shutdown, telemetry};
use hyunasf_db_service::config::DbServiceConfig;
use hyunasf_db_service::database::DatabasePools;
use hyunasf_db_service::dispatch::HandlerRegistry;
use hyunasf_db_service::boot::BootData;
use hyunasf_db_service::game_log::{self, GameLog};
use hyunasf_db_service::handlers::character::PlayerCacheLogoutListener;
use hyunasf_db_service::handlers::event_flag::EventFlagSetupListener;
use hyunasf_db_service::handlers::guild_war::GuildWarSetupListener;
use hyunasf_db_service::handlers::event_manager::EventSetupListener;
use hyunasf_db_service::handlers::item_shop::ItemShopSetupListener;
use hyunasf_db_service::handlers::marriage::MarriageSetupListener;
use hyunasf_db_service::handlers::party::PartySetupListener;
use hyunasf_db_service::handlers::priv_handlers::PrivSetupListener;
use hyunasf_db_service::handlers::{self, boot::ItemRangeReturnListener, login::LoginSessionListener};
use hyunasf_db_service::item_id_range::is_set;
use hyunasf_db_service::server::DbServer;
use hyunasf_db_service::presence::PresenceListener;
use hyunasf_db_service::repository::game_log::GameLogRepository;
use hyunasf_db_service::state::DbState;
use tokio::net::TcpListener;
use tracing::info;

#[tokio::main]
async fn main() -> Result<()> {
    telemetry::init_telemetry("info");

    let config_path = std::env::args().nth(1).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("tools/docker/config/db.conf"));
    let config = DbServiceConfig::from_legacy(&LegacyConfig::load(&config_path)?.with_env_overrides("HYUNASF_"))?;

    // Fail fast (after retries) if any schema is unreachable.
    let pools = DatabasePools::connect(&config).await?;
    info!("connected to all schemas");

    let (game_log, log_rows) = match &config.game_log_database {
        Some(endpoint) => {
            info!(host = %endpoint.host, database = %endpoint.database, "game events go to the log database");
            let (game_log, rows) = GameLog::new(game_log::QUEUE_LENGTH);
            (game_log, Some((rows, GameLogRepository::new(endpoint))))
        }
        None => {
            info!("no SQL_GAME_LOG: game events are not recorded");
            (GameLog::default(), None)
        }
    };
    let state = DbState::new(config, pools).with_game_log(game_log).with_peer_listener(Arc::new(PresenceListener)).with_peer_listener(Arc::new(LoginSessionListener)).with_peer_listener(Arc::new(ItemRangeReturnListener))
        .with_peer_listener(Arc::new(PartySetupListener))
        .with_peer_listener(Arc::new(GuildWarSetupListener))
        .with_peer_listener(Arc::new(PrivSetupListener))
        .with_peer_listener(Arc::new(EventFlagSetupListener))
        .with_peer_listener(Arc::new(MarriageSetupListener))
        .with_peer_listener(Arc::new(ItemShopSetupListener))
        .with_peer_listener(Arc::new(EventSetupListener));
    // Logged-out characters leave the write-behind cache after the logout linger time.
    let logout_listener = Arc::new(PlayerCacheLogoutListener::new(state.cache.clone()));
    let state = Arc::new(state.with_account_listener(logout_listener));

    // The db refuses to start when it cannot build its item id range or read the boot tables.
    state.item_ids.build(state.config.item_id_range).await?;
    let own_range = state.item_ids.build_own_range(state.config.item_id_range.0, state.config.item_id_range.1).await?;
    anyhow::ensure!(is_set(&own_range), "cannot build ITEM_ID_RANGE {:?}", state.config.item_id_range);
    state.own_item_ids.initialize(own_range.clone());
    info!(min = own_range.min, max = own_range.max, next = own_range.usable_item_id_min, "own item id range ready");
    let protected = handlers::safebox::protect_readable_passwords(&state).await?;
    if protected > 0 {
        info!(count = protected, "readable safebox passwords replaced by hashes");
    }
    handlers::priv_handlers::restore_privs(&state).await;
    handlers::guild::initialize_guilds(&state).await?;
    handlers::guild_reservation::boot_reservations(&state).await?;
    handlers::marriage::initialize_marriages(&state).await?;
    state.load_event_flags().await?;
    info!(count = state.event_flags.snapshot().len(), "event flags loaded");
    state.set_boot_data(BootData::load(&state.boot_tables, &state.config.proto_dir).await?);
    handlers::monarch::initialize_monarchy(&state);
    handlers::building::initialize_buildings(&state);
    handlers::item_shop::initialize_item_shop(&state).await;
    handlers::event_manager::initialize_events(&state, false, false).await;

    let mut registry = HandlerRegistry::new();
    handlers::register_all(&mut registry);

    let listener = TcpListener::bind(("0.0.0.0", state.config.bind_port)).await?;
    info!(port = state.config.bind_port, "db service listening");

    // Write-behind flusher; on shutdown it writes every dirty record before the process exits (original `Destroy`).
    let (flusher_stop, flusher_stopped) = tokio::sync::watch::channel(false);
    let money_log_flusher = tokio::spawn(handlers::economy::run_money_log_flusher(state.clone(), flusher_stopped.clone()));
    let priv_expiry = tokio::spawn(handlers::priv_handlers::run_priv_expiry(state.clone(), flusher_stopped.clone()));
    let item_award_refresh = tokio::spawn(handlers::item_award::run_item_award_refresh(state.clone(), flusher_stopped.clone()));
    let guild_timers = tokio::spawn(handlers::guild::run_guild_timers(state.clone(), flusher_stopped.clone()));
    let marriage_timers = tokio::spawn(handlers::marriage::run_marriage_timers(state.clone(), flusher_stopped.clone()));
    let event_clock = tokio::spawn(handlers::event_manager::run_event_clock(state.clone(), flusher_stopped.clone()));
    let log_writer = log_rows.map(|(rows, store)| tokio::spawn(game_log::run_writer(state.game_log.clone(), rows, Arc::new(store), flusher_stopped.clone())));
    let flusher = tokio::spawn(state.cache.clone().run_flusher(flusher_stopped));

    match &state.config.management {
        Some(management) => {
            let listener = TcpListener::bind((management.bind_address, management.port)).await?;
            info!(address = %management.bind_address, port = management.port, "management channel open");
            tokio::spawn(hyunasf_db_service::management::server::run(state.clone(), listener, management.key.clone()));
        }
        None => info!("no MANAGEMENT_KEY: the management channel is closed"),
    }

    let server = DbServer::new(state, registry);
    tokio::select! {
        _ = server.run(listener) => {},
        _ = shutdown::wait_for_shutdown_signal() => info!("shutdown signal received"),
    }
    let _ = flusher_stop.send(true);
    flusher.await?;
    money_log_flusher.await?;
    priv_expiry.await?;
    item_award_refresh.await?;
    guild_timers.await?;
    marriage_timers.await?;
    event_clock.await?;
    if let Some(log_writer) = log_writer {
        log_writer.await?;
    }
    Ok(())
}
