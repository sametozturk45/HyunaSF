//! Entry point of the game service: reads the configuration, connects to the db service and serves the clients.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Result, bail};
use hyunasf_common::config::LegacyConfig;
use hyunasf_common::{shutdown, telemetry};
use hyunasf_game_service::service_config::GameServiceConfig;
use hyunasf_game_service::{party, population, quest, account_directory, boot_tables, connection, db_client, db_link, dragon_soul_table, emotions, item_apply_random, item_ids, map_instances, map_locations, map_regions, mob_elements, service_config, service_context, world_population};
use tokio::net::TcpListener;
use tracing::{info, warn};

#[tokio::main]
async fn main() -> Result<()> {
    telemetry::init_telemetry("info");

    let config_paths: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
    if config_paths.is_empty() {
        bail!("usage: hyunasf-game-service <config file>... (later files override earlier ones)");
    }
    let mut layered = LegacyConfig::default();
    for path in &config_paths {
        layered = layered.with_overrides(LegacyConfig::load(path)?.into_entries());
    }
    let config = GameServiceConfig::from_legacy(&layered.with_env_overrides("HYUNASF_"))?;
    info!(role = ?config.role, hostname = %config.hostname, channel = config.channel, client_port = config.client_port, peer_port = config.peer_port, maps = config.allowed_maps.len(), "starting service");

    let db_stream = db_link::connect_with_retry(&config.db_address, config.db_port).await?;
    let (db_client, db_outbound) = db_client::DbClient::new();
    // Only the auth core checks passwords, against the account database.
    let accounts: Option<Arc<dyn account_directory::AccountDirectory>> = match &config.account_sql {
        Some(endpoint) if config.role == service_config::ServiceRole::Auth => {
            let directory = account_directory::SqlAccountDirectory::connect(endpoint).await?;
            info!(host = %endpoint.host, database = %endpoint.database, "connected to the account database");
            Some(Arc::new(directory))
        }
        _ => None,
    };
    // Every core needs the map layout to tell clients where their characters stand; the auth core does not host maps.
    let regions = if config.role == service_config::ServiceRole::GameChannelCore {
        let regions = map_regions::MapRegions::load(&config.map_dir)?;
        info!(maps = regions.len(), dir = %config.map_dir.display(), "map layout loaded");
        regions
    } else {
        map_regions::MapRegions::default()
    };
    let locations = Arc::new(map_locations::MapLocations::default());
    let tables: Arc<boot_tables::BootTableStore> = Arc::default();
    // The random base bonuses (`docs/plans/apply-random.md`): a channel core does not start without its table, and
    // stops when the item table of the db service rolls from a group the table does not have (`db_link`).
    if config.role == service_config::ServiceRole::GameChannelCore {
        let path = config.group_dir.join(item_apply_random::ITEM_APPLY_RANDOM_FILE_NAME);
        let text = std::fs::read_to_string(&path).map_err(|error| anyhow::anyhow!("cannot read {}: {error}", path.display()))?;
        let table = item_apply_random::ItemApplyRandomTable::parse(&text)?;
        info!(groups = table.group_count(), "random bonus table loaded");
        tables.set_item_apply_random(table);
        // The dragon soul stones: as in the original, no core without their numbers.
        let path = config.group_dir.join(dragon_soul_table::DRAGON_SOUL_TABLE_FILE_NAME);
        let bytes = std::fs::read(&path).map_err(|error| anyhow::anyhow!("cannot read {}: {error}", path.display()))?;
        let table = dragon_soul_table::DragonSoulTable::parse(&bytes)?;
        info!(stone_types = table.type_count(), "dragon soul table loaded");
        tables.set_dragon_soul(table);
    }
    let item_ids: Arc<item_ids::ItemIdAllocator> = Arc::default();
    // The quests run on a thread of their own (the Lua state is single threaded). Without the quest files the
    // game still runs, only without quests.
    let quests = if config.role == service_config::ServiceRole::GameChannelCore {
        match quest::host::QuestHost::start(quest::engine::QuestPaths { locale_directory: config.group_dir.clone() }) {
            Ok((host, report)) => {
                info!(quests = report.quest_count, scripts = report.script_count, "quests loaded");
                for warning in &report.warnings {
                    warn!(%warning, "quest loading");
                }
                Some(host)
            }
            Err(error) => {
                warn!(%error, "quests are off: the quest files did not load");
                None
            }
        }
    } else {
        None
    };
    let parties: Arc<std::sync::Mutex<party::PartyRegistry>> = Arc::default();
    let context = Arc::new(service_context::ServiceContext {
        role: config.role,
        channel: config.channel,
        proxy_address: config.public_ip.parse::<std::net::Ipv4Addr>().ok().map(|address| address.octets()),
        db: db_client,
        accounts,
        sessions: Arc::default(),
        regions: Arc::new(regions),
        locations,
        map_instances: Arc::new(std::sync::Mutex::new(map_instances::MapInstances::new(config.allowed_maps.iter().copied()))),
        dungeon_runs: Arc::default(),
        dungeons: Arc::default(),
        tables,
        commands: Arc::default(),
        emotions: Arc::new(emotions::EmotionStage::new(config.is_emotion_mask_required)),
        world: Arc::default(),
        item_ids,
        population: Arc::new(std::sync::Mutex::new(population::Population::default().with_parties(Arc::clone(&parties)))),
        item_uses: Arc::default(),
        ground_items: Arc::default(),
        trades: Arc::default(),
        parties,
        drop_tables: Arc::default(),
        treasure_chests: Arc::default(),
        quests,
        vid_counter: Default::default(),
    });
    info!(db_address = %config.db_address, db_port = config.db_port, "connected to db service");

    // Monsters and NPCs of this core's maps appear once the mob tables are there.
    if config.role == service_config::ServiceRole::GameChannelCore {
        // Without their elements the monsters would silently take and do the wrong damage: no core without the table.
        let path = config.group_dir.join(mob_elements::MOB_ELEMENTS_FILE_NAME);
        let text = std::fs::read_to_string(&path).map_err(|error| anyhow::anyhow!("cannot read {}: {error}", path.display()))?;
        let elements = mob_elements::MobElementTable::parse(&text)?;
        info!(monsters = elements.monster_count(), "monster elements loaded");
        context.population.lock().expect("population poisoned").set_elements(elements);
        tokio::spawn(world_population::run_population(Arc::clone(&context), config.map_dir.clone(), config.group_dir.clone(), config.data_dir.clone(), config.allowed_maps.clone()));
    }

    let client_listener = TcpListener::bind(("0.0.0.0", config.client_port)).await?;
    let peer_listener = TcpListener::bind(("0.0.0.0", config.peer_port)).await?;
    info!(config.client_port, config.peer_port, "listening");

    let link_context = Arc::clone(&context);

    // Any of these ending is fatal for this container: the restart policy brings it back.
    tokio::select! {
        result = db_link::run_db_link(db_stream, &config, &link_context, db_outbound) => result?,
        _ = serve_clients(client_listener, context) => {},
        _ = accept_and_drop("peer", peer_listener) => {},
        _ = shutdown::wait_for_shutdown_signal() => info!("shutdown signal received"),
    }
    Ok(())
}

/// Accepts game clients; every connection runs its own task (handshake, then the phase of its role).
async fn serve_clients(listener: TcpListener, context: Arc<service_context::ServiceContext>) {
    loop {
        match listener.accept().await {
            Ok((stream, address)) => {
                let _ = stream.set_nodelay(true);
                info!(%address, "client connected");
                let context = Arc::clone(&context);
                tokio::spawn(async move {
                    if let Err(error) = connection::ClientConnection::new(stream, context, address.ip().to_string()).run().await {
                        warn!(%address, %error, "client connection ended with an error");
                    }
                    info!(%address, "client disconnected");
                });
            }
            Err(error) => warn!(%error, "accept failed"),
        }
    }
}

/// Placeholder accept loop: connections are logged and closed until the real handshake exists.
async fn accept_and_drop(label: &'static str, listener: TcpListener) {
    loop {
        match listener.accept().await {
            Ok((_stream, address)) => info!(listener = label, %address, "connection accepted (protocol not ported yet)"),
            Err(error) => warn!(listener = label, %error, "accept failed"),
        }
    }
}
