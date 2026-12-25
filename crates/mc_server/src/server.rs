//! Server lifecycle: accept loop, bounded control channel and the 20 TPS tick loop.

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicI32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use mc_jvm_bridge::{JvmBridge, JvmCommand, JvmConfig, JvmEvent};
use mc_protocol::block_properties_1_21_4::parse_block_state;
use mc_protocol::packets::play;
use mc_world::ChunkPos;
use tokio::net::TcpListener;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::{sleep_until, Instant};
use tracing::{debug, info, warn};

use crate::analysis::{analysis_loop, memory_monitor_loop};
use crate::chunk_view::ChunkView;
use crate::config::ServerConfig;
use crate::content::resolve_local_resource_pack;
use crate::datapack::DatapackState;
use crate::error::ServerError;
use crate::metrics::{ServerMetrics, TICK_SAMPLE_CHANNEL_CAPACITY};
use crate::network::{
    reader_task, writer_task, ClientId, ConnectionGuard, InboundEvent, NewConnection, Outbound,
    CHANNEL_CAPACITY,
};
use crate::resource_http::ResourceHttpServer;
use crate::scaling::{StandbyController, StandbyTransition, ThrottleController, ThrottleLevel};
use crate::session::{Flow, PlayEvent, Session};
use crate::world::{flush_dirty_chunks, initial_chunk_positions_around, WorldRuntime};

/// Fixed simulation rate (20 TPS, 50 ms budget per tick).
pub const TICK_RATE_HZ: u64 = 20;
const TICK_PERIOD: Duration = Duration::from_millis(1000 / TICK_RATE_HZ);
/// Standby hibernation tick rate (1 TPS) while zero players are online.
pub const STANDBY_TICK_RATE_HZ: u64 = 1;
const STANDBY_TICK_PERIOD: Duration = Duration::from_secs(1000 / STANDBY_TICK_RATE_HZ);

/// Fairness bound: at most this many inbound events per client per tick.
const MAX_EVENTS_PER_CLIENT_PER_TICK: usize = 64;

/// Bound of the accept-loop → tick-loop registration channel.
const CONTROL_CHANNEL_CAPACITY: usize = 256;

/// Upper bound on the per-player chunk streaming radius. Keeps per-player
/// memory and outbound bandwidth bounded even with a large `VIEW_DISTANCE`.
pub const MAX_STREAMING_RADIUS: i32 = 4;
/// Bound of the tick-loop → chunk-worker job channel.
const CHUNK_JOB_CHANNEL_CAPACITY: usize = 64;
/// Bound of the chunk-worker → tick-loop result channel.
const CHUNK_RESULT_CHANNEL_CAPACITY: usize = 128;
/// Maximum chunks enqueued per player per tick while streaming.
const MAX_CHUNKS_PER_TICK: usize = 16;
/// Maximum commands executed by one `/function` invocation.
const MAX_FUNCTION_COMMANDS_PER_CALL: usize = 4096;
/// Maximum nested `/function` call depth.
const MAX_FUNCTION_DEPTH: usize = 8;

/// One chunk streaming job processed off the tick loop.
#[derive(Debug)]
struct ChunkJob {
    client_id: ClientId,
    positions: Vec<ChunkPos>,
}

/// Encoded chunk batch returned by the chunk worker.
#[derive(Debug)]
struct ChunkResult {
    client_id: ClientId,
    positions: Vec<ChunkPos>,
    packets: Vec<Vec<u8>>,
}

/// Per-player chunk streaming bookkeeping owned by the tick loop.
#[derive(Debug)]
struct ClientChunks {
    view: ChunkView,
    /// Effective client view distance last announced with `update_view_distance`.
    sent_view_distance: u8,
    initial_batch_done: bool,
    teleported: bool,
    spawn: (i32, i32, i32),
    sent: HashSet<ChunkPos>,
    pending: HashSet<ChunkPos>,
}

/// Configured, not-yet-bound server.
#[derive(Debug, Clone)]
pub struct Server {
    config: ServerConfig,
}

/// Bound server with accept and tick tasks running.
#[derive(Debug)]
pub struct RunningServer {
    local_addr: SocketAddr,
    shutdown_tx: watch::Sender<bool>,
    accept_task: Option<JoinHandle<()>>,
    tick_task: Option<JoinHandle<()>>,
    analysis_task: Option<JoinHandle<()>>,
    memory_task: Option<JoinHandle<()>>,
    resource_http: Option<ResourceHttpServer>,
    resource_http_addr: Option<SocketAddr>,
}

impl Server {
    /// Wrap a configuration.
    #[must_use]
    pub fn new(config: ServerConfig) -> Self {
        Self { config }
    }

    /// Bind the TCP listener and start accepting connections and ticking.
    pub async fn bind(mut self) -> Result<RunningServer, ServerError> {
        #[cfg(not(feature = "online-mode"))]
        if self.config.online_mode {
            return Err(ServerError::OnlineModeUnsupported);
        }
        let auth = build_auth(&self.config).await?;
        let jvm = build_jvm(&self.config).await?;

        // Load the world runtime (spawn point from level.dat) and datapacks off
        // the async runtime before starting the tick loop.
        let world_dir = self.config.world_dir();
        let capacity_bytes = self
            .config
            .chunk_cache_mb
            .max(1)
            .saturating_mul(1024 * 1024);
        let load_dir = world_dir.clone();
        let (world, datapacks) = tokio::task::spawn_blocking(move || {
            let world = WorldRuntime::with_world_dir(&load_dir, capacity_bytes)
                .map_err(|err| ServerError::Config(format!("world runtime: {err}")))?;
            let datapacks = DatapackState::load(&load_dir);
            Ok::<_, ServerError>((Arc::new(world), datapacks))
        })
        .await??;
        info!(
            packs = datapacks.packs.len(),
            functions = datapacks.function_count(),
            "loaded datapacks"
        );
        self.config.datapacks = Arc::new(RwLock::new(datapacks));

        let listener = TcpListener::bind(self.config.bind_addr).await?;
        let local_addr = listener.local_addr()?;
        let resource_http = build_resource_http(&self.config).await?;
        let resource_http_addr = resource_http.as_ref().map(ResourceHttpServer::local_addr);
        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        let (control_tx, control_rx) = mpsc::channel::<NewConnection>(CONTROL_CHANNEL_CAPACITY);
        let active = Arc::new(AtomicUsize::new(0));
        let next_client_id = Arc::new(AtomicU64::new(1));
        let metrics = Arc::new(ServerMetrics::new());
        let config = Arc::new(self.config);

        // Bounded tick-sample channel; the tick loop only ever uses `try_send`.
        let (tick_sample_tx, analysis_task) = if config.analysis_enabled {
            let (tick_tx, tick_rx) = mpsc::channel::<u64>(TICK_SAMPLE_CHANNEL_CAPACITY);
            let task = tokio::spawn(analysis_loop(
                Arc::clone(&config),
                Arc::clone(&metrics),
                tick_rx,
                shutdown_rx.clone(),
            ));
            (Some(tick_tx), Some(task))
        } else {
            (None, None)
        };

        let memory_task = tokio::spawn(memory_monitor_loop(
            Arc::clone(&metrics),
            config.rss_sample_interval,
            shutdown_rx.clone(),
        ));
        let accept_task = tokio::spawn(accept_loop(
            listener,
            Arc::clone(&config),
            shutdown_rx.clone(),
            control_tx,
            active,
            next_client_id,
            Arc::clone(&metrics),
            auth,
        ));
        let tick_task = tokio::spawn(tick_loop(
            config,
            control_rx,
            shutdown_rx,
            metrics,
            tick_sample_tx,
            jvm,
            world,
        ));

        Ok(RunningServer {
            local_addr,
            shutdown_tx,
            accept_task: Some(accept_task),
            tick_task: Some(tick_task),
            analysis_task,
            memory_task: Some(memory_task),
            resource_http,
            resource_http_addr,
        })
    }
}

impl RunningServer {
    /// Actual bound address (useful with port `0` in tests).
    #[must_use]
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Address of the built-in resource pack HTTP server, when active.
    #[must_use]
    pub fn resource_http_addr(&self) -> Option<SocketAddr> {
        self.resource_http_addr
    }

    /// Signal both loops to stop and wait for them to finish.
    pub async fn shutdown(mut self) -> Result<(), ServerError> {
        let _ = self.shutdown_tx.send(true);
        if let Some(http) = self.resource_http.take() {
            http.shutdown().await;
        }
        if let Some(task) = self.accept_task.take() {
            task.await?;
        }
        if let Some(task) = self.tick_task.take() {
            task.await?;
        }
        if let Some(task) = self.analysis_task.take() {
            task.await?;
        }
        if let Some(task) = self.memory_task.take() {
            task.await?;
        }
        Ok(())
    }
}

impl Drop for RunningServer {
    fn drop(&mut self) {
        let _ = self.shutdown_tx.send(true);
    }
}

/// Verify a configured local resource pack off the async runtime and, when
/// the HTTP port is non-zero, start the bounded pack HTTP server.
async fn build_resource_http(
    config: &ServerConfig,
) -> Result<Option<ResourceHttpServer>, ServerError> {
    let Some(relative_path) = config.resource_pack_path.clone() else {
        return Ok(None);
    };
    let Some(pack_config) = config.resource_pack.clone() else {
        return Err(ServerError::Config(
            "RESOURCE_PACK_PATH requires a validated resource pack configuration".into(),
        ));
    };
    let data_dir = config.data_dir.clone();
    let expected_sha1 = pack_config.sha1.clone();
    let resolved = tokio::task::spawn_blocking(move || {
        resolve_local_resource_pack(&data_dir, &relative_path, &expected_sha1)
    })
    .await?
    .map_err(|err| ServerError::Config(format!("local resource pack: {err}")))?;
    if config.resource_pack_http_bind.port() == 0 {
        info!(
            path = %resolved.canonical_path.display(),
            bytes = resolved.bytes,
            "local resource pack verified; built-in HTTP server disabled"
        );
        return Ok(None);
    }
    let server = ResourceHttpServer::bind(config.resource_pack_http_bind, resolved).await?;
    info!(
        addr = %server.local_addr(),
        url = pack_config.url,
        "serving local resource pack"
    );
    Ok(Some(server))
}

async fn build_jvm(config: &ServerConfig) -> Result<Option<Arc<JvmBridge>>, ServerError> {
    if !config.jvm_enabled {
        return Ok(None);
    }
    let jvm_cfg = JvmConfig {
        java_home: std::env::var_os("JAVA_HOME").map(std::path::PathBuf::from),
        shim_jar: config.shim_jar_path.clone(),
        data_dir: config.data_dir.clone(),
        min_heap: config.min_jvm_heap.clone(),
        max_heap: config.max_jvm_heap.clone(),
        jvm_opts: config.jvm_opts.clone(),
        ..JvmConfig::default()
    };
    let data_dir = config.data_dir.clone();
    let bridge = tokio::task::spawn_blocking(move || {
        let bridge = JvmBridge::start(&jvm_cfg)?;
        let loaded = bridge.load_plugins(&data_dir)?;
        info!(plugins = loaded, "loaded Bukkit shim plugins");
        Ok::<_, mc_jvm_bridge::JvmError>(bridge)
    })
    .await??;
    Ok(Some(Arc::new(bridge)))
}

async fn build_auth(config: &ServerConfig) -> Result<crate::SharedAuth, ServerError> {
    #[cfg(feature = "online-mode")]
    {
        if !config.online_mode {
            return Ok(None);
        }
        let auth = tokio::task::spawn_blocking(crate::online::AuthContext::generate)
            .await
            .map_err(|err| {
                ServerError::OnlineAuth(format!("RSA key generation task failed: {err}"))
            })?
            .map_err(ServerError::OnlineAuth)?;
        Ok(Some(Arc::new(auth)))
    }
    #[cfg(not(feature = "online-mode"))]
    {
        let _ = config;
        Ok(crate::OfflineAuth)
    }
}

#[allow(clippy::too_many_arguments)]
async fn accept_loop(
    listener: TcpListener,
    config: Arc<ServerConfig>,
    mut shutdown: watch::Receiver<bool>,
    control_tx: mpsc::Sender<NewConnection>,
    active: Arc<AtomicUsize>,
    next_client_id: Arc<AtomicU64>,
    metrics: Arc<ServerMetrics>,
    auth: crate::SharedAuth,
) {
    loop {
        let (stream, peer_addr) = tokio::select! {
            _ = shutdown.changed() => break,
            accepted = listener.accept() => match accepted {
                Ok(pair) => pair,
                Err(err) => {
                    warn!(error = %err, "accept failed");
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    continue;
                }
            },
        };

        // Reserve a connection slot atomically; reject beyond MAX_CONNECTIONS.
        let mut current = active.load(Ordering::Acquire);
        let admitted = loop {
            if current >= config.max_connections {
                break false;
            }
            match active.compare_exchange_weak(
                current,
                current.saturating_add(1),
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => break true,
                Err(actual) => current = actual,
            }
        };
        if !admitted {
            metrics.connection_rejected();
            warn!(%peer_addr, max = config.max_connections, "connection limit reached; rejecting");
            drop(stream);
            continue;
        }
        let guard = ConnectionGuard::new(Arc::clone(&active), Arc::clone(&metrics));
        let client_id = next_client_id.fetch_add(1, Ordering::Relaxed);
        if let Err(err) = stream.set_nodelay(true) {
            debug!(client_id, error = %err, "failed to set TCP_NODELAY");
        }

        let (read_half, write_half) = stream.into_split();
        let (outbound_tx, outbound_rx) = mpsc::channel::<Outbound>(CHANNEL_CAPACITY);
        let (inbound_tx, inbound_rx) = mpsc::channel::<InboundEvent>(CHANNEL_CAPACITY);
        let compression = Arc::new(AtomicI32::new(-1));
        let encryption = Arc::new(crate::network::EncryptionGate::new());

        tokio::spawn(writer_task(
            write_half,
            outbound_rx,
            Arc::clone(&compression),
            client_id,
            Arc::clone(&metrics),
        ));

        let registration = NewConnection {
            client_id,
            peer_addr,
            outbound_tx,
            inbound_rx,
            auth: auth.clone(),
            encryption: Arc::clone(&encryption),
        };
        let registered = tokio::select! {
            _ = shutdown.changed() => false,
            sent = control_tx.send(registration) => sent.is_ok(),
        };
        if !registered {
            drop(guard);
            break;
        }

        // Reader starts only after registration is queued, so the tick loop
        // always learns about the client before any of its packets.
        tokio::spawn(reader_task(
            read_half,
            inbound_tx,
            compression,
            client_id,
            Arc::clone(&metrics),
            auth.clone(),
            encryption,
            guard,
        ));
        debug!(client_id, %peer_addr, "accepted connection");
    }
}

#[allow(clippy::too_many_arguments)]
async fn tick_loop(
    config: Arc<ServerConfig>,
    mut control_rx: mpsc::Receiver<NewConnection>,
    mut shutdown: watch::Receiver<bool>,
    metrics: Arc<ServerMetrics>,
    tick_sample_tx: Option<mpsc::Sender<u64>>,
    jvm: Option<Arc<JvmBridge>>,
    world: Arc<WorldRuntime>,
) {
    let mut sessions: HashMap<ClientId, Session> = HashMap::with_capacity(config.max_connections);
    let mut chunk_views: HashMap<ClientId, ClientChunks> = HashMap::new();
    let (chunk_job_tx, chunk_job_rx) = mpsc::channel::<ChunkJob>(CHUNK_JOB_CHANNEL_CAPACITY);
    let (chunk_result_tx, mut chunk_result_rx) =
        mpsc::channel::<ChunkResult>(CHUNK_RESULT_CHANNEL_CAPACITY);
    let chunk_worker = tokio::spawn(chunk_worker(
        Arc::clone(&world),
        chunk_job_rx,
        chunk_result_tx,
    ));
    let (reload_tx, mut reload_rx) = mpsc::channel::<DatapackState>(4);
    let mut reload_pending = false;
    let mut standby = StandbyController::new(config.standby_idle);
    let mut throttle = ThrottleController::new(config.view_distance, config.hard_rss_limit_mb);
    metrics.set_view_distance(config.view_distance);
    metrics.set_throttle_level(ThrottleLevel::Normal as u8);
    metrics.set_hibernating(false);

    let mut next_tick = Instant::now() + TICK_PERIOD;
    loop {
        tokio::select! {
            biased;
            _ = shutdown.changed() => break,
            incoming = control_rx.recv() => {
                let Some(connection) = incoming else { break; };
                register_session(&mut sessions, connection, &config, Instant::now(), &metrics);
                while let Ok(extra) = control_rx.try_recv() {
                    register_session(&mut sessions, extra, &config, Instant::now(), &metrics);
                }
                // A new connection needs prompt handshake/login ticks even when
                // the server was sleeping at 1 TPS.
                if standby.wake() == StandbyTransition::Wake {
                    metrics.set_hibernating(false);
                    info!("incoming connection woke server from standby hibernation");
                }
                let prompt = Instant::now() + TICK_PERIOD;
                if prompt < next_tick {
                    next_tick = prompt;
                }
            }
            _ = sleep_until(next_tick) => {
                let tick_start = Instant::now();

                // 1. Register newly accepted connections.
                loop {
                    match control_rx.try_recv() {
                        Ok(connection) => register_session(
                            &mut sessions,
                            connection,
                            &config,
                            tick_start,
                            &metrics,
                        ),
                        Err(mpsc::error::TryRecvError::Empty) => break,
                        Err(mpsc::error::TryRecvError::Disconnected) => break,
                    }
                }

                // 2. Drain inbound events (bounded per client per tick).
                let now = Instant::now();
                let online_players = sessions.values().filter(|s| s.state.is_playing()).count();
                let mut removed: Vec<(ClientId, String)> = Vec::new();
                let mut play_events: Vec<PlayEvent> = Vec::new();
                for (&client_id, session) in sessions.iter_mut() {
                    for _ in 0..MAX_EVENTS_PER_CLIENT_PER_TICK {
                        let event = match session.inbound.try_recv() {
                            Ok(event) => event,
                            Err(mpsc::error::TryRecvError::Empty) => break,
                            Err(mpsc::error::TryRecvError::Disconnected) => {
                                removed.push((client_id, "reader task ended".into()));
                                break;
                            }
                        };
                        if let Flow::Remove { reason } =
                            session.handle_event(event, &config, online_players, now)
                        {
                            removed.push((client_id, reason));
                            break;
                        }
                    }
                    play_events.extend(session.drain_play_events());
                }
                for (client_id, reason) in removed {
                    if let Some(session) = sessions.remove(&client_id) {
                        chunk_views.remove(&client_id);
                        if let (Some(bridge), Some(uuid)) = (&jvm, session.uuid) {
                            if session.state.is_playing() {
                                bridge.enqueue_event(&JvmEvent::PlayerQuit { uuid });
                            }
                        }
                        log_removed(&session, &reason);
                    }
                }

                // 2b. Apply and broadcast entity/block/chat sync events (Milestone 2.4).
                let current_tick = metrics.ticks_total.load(Ordering::Relaxed);
                let mut broadcast_removed: Vec<(ClientId, String)> = Vec::new();
                for event in play_events {
                    match event {
                        PlayEvent::PlayerJoined {
                            client_id,
                            uuid,
                            username,
                        } => {
                            let spawn = world.spawn_block();
                            let spawn_chunk = world.spawn_chunk();
                            world.touch_chunk(spawn_chunk, current_tick);
                            if let Some(session) = sessions.get_mut(&client_id) {
                                if session.state.is_playing() {
                                    session.transform.x = f64::from(spawn.0) + 0.5;
                                    session.transform.y = f64::from(spawn.1);
                                    session.transform.z = f64::from(spawn.2) + 0.5;
                                    let view_distance = i32::from(
                                        session.effective_view_distance(config.view_distance),
                                    );
                                    let join_packets = build_join_packets(
                                        session.entity_id,
                                        config.max_players,
                                        view_distance,
                                        spawn_chunk,
                                    );
                                    let mut failed = None;
                                    for packet in join_packets {
                                        if let Err(Flow::Remove { reason }) =
                                            session.try_send_packet(packet)
                                        {
                                            failed = Some(reason);
                                            break;
                                        }
                                    }
                                    if let Some(reason) = failed {
                                        broadcast_removed.push((client_id, reason));
                                    } else {
                                        let radius = i32::from(
                                            session.effective_view_distance(config.view_distance),
                                        )
                                        .clamp(1, MAX_STREAMING_RADIUS) as u8;
                                        chunk_views.insert(
                                            client_id,
                                            ClientChunks {
                                                view: ChunkView::new(spawn_chunk, radius),
                                                sent_view_distance: u8::try_from(view_distance)
                                                    .unwrap_or(32),
                                                initial_batch_done: false,
                                                teleported: false,
                                                spawn,
                                                sent: HashSet::new(),
                                                pending: HashSet::new(),
                                            },
                                        );
                                    }
                                }
                            }
                            if let Some(bridge) = &jvm {
                                bridge.enqueue_event(&JvmEvent::PlayerJoin { uuid, username });
                            }
                        }
                        PlayEvent::PlayerMoved {
                            client_id: sender,
                            packet,
                            chunk_x,
                            chunk_z,
                            ..
                        } => {
                            let chunk_pos = ChunkPos { x: chunk_x, z: chunk_z };
                            world.touch_chunk(chunk_pos, current_tick);
                            broadcast_play_packet(
                                &sessions,
                                Some(sender),
                                &packet,
                                &mut broadcast_removed,
                            );
                        }
                        PlayEvent::BlockBroken { uuid, x, y, z, .. } => {
                            if world.set_block(x, y, z, 0).is_some() {
                                let packet = play::BlockUpdate {
                                    location: play::BlockPos { x, y, z },
                                    block_state: 0,
                                }
                                .encode();
                                broadcast_play_packet(
                                    &sessions,
                                    None,
                                    &packet,
                                    &mut broadcast_removed,
                                );
                                if let Some(bridge) = &jvm {
                                    bridge.enqueue_event(&JvmEvent::BlockBreak { uuid, x, y, z });
                                }
                            }
                        }
                        PlayEvent::BlockPlaced {
                            x,
                            y,
                            z,
                            block_state,
                            ..
                        } => {
                            if world.set_block(x, y, z, block_state).is_some() {
                                let packet = play::BlockUpdate {
                                    location: play::BlockPos { x, y, z },
                                    block_state: block_state as i32,
                                }
                                .encode();
                                broadcast_play_packet(
                                    &sessions,
                                    None,
                                    &packet,
                                    &mut broadcast_removed,
                                );
                            }
                        }
                        PlayEvent::Chat {
                            client_id,
                            uuid,
                            username,
                            message,
                        } => {
                            let handled = handle_builtin_command(
                                &message,
                                client_id,
                                &sessions,
                                &world,
                                &config,
                                &mut broadcast_removed,
                                &mut reload_pending,
                                &reload_tx,
                            );
                            if handled {
                                continue;
                            }
                            if let Some(bridge) = &jvm {
                                if message.starts_with('/') {
                                    bridge.enqueue_event(&JvmEvent::Command {
                                        uuid,
                                        command: message.clone(),
                                    });
                                } else {
                                    bridge.enqueue_event(&JvmEvent::AsyncPlayerChat {
                                        uuid,
                                        username: username.clone(),
                                        message: message.clone(),
                                    });
                                }
                            }
                            if !message.starts_with('/') {
                                let packet = play::SystemChat {
                                    message: format!("<{username}> {message}"),
                                    overlay: false,
                                }
                                .encode();
                                broadcast_play_packet(
                                    &sessions,
                                    None,
                                    &packet,
                                    &mut broadcast_removed,
                                );
                            }
                        }
                    }
                }
                // 2c. Single JNI crossing per tick (Rule 3.1): flush queued events
                //     to Java and apply any returned commands.
                if let Some(bridge) = &jvm {
                    match bridge.flush_tick() {
                        Ok(commands) => {
                            apply_jvm_commands(
                                commands,
                                &sessions,
                                &world,
                                &mut broadcast_removed,
                            );
                        }
                        Err(err) => {
                            warn!(error = %err, "JVM flush_tick failed");
                        }
                    }
                }
                for (client_id, reason) in broadcast_removed.drain(..) {
                    if let Some(session) = sessions.remove(&client_id) {
                        chunk_views.remove(&client_id);
                        log_removed(&session, &reason);
                    }
                }

                // 2d. Deliver completed chunk batches and stream chunks around players.
                let mut chunk_removed: Vec<(ClientId, String)> = Vec::new();
                while let Ok(result) = chunk_result_rx.try_recv() {
                    let Some(session) = sessions.get(&result.client_id) else {
                        continue;
                    };
                    if !session.state.is_playing() {
                        continue;
                    }
                    let Some(view) = chunk_views.get_mut(&result.client_id) else {
                        continue;
                    };
                    let mut deliver: Vec<(ChunkPos, Vec<u8>)> = Vec::new();
                    for (pos, packet) in result.positions.into_iter().zip(result.packets) {
                        // Cancelled (player moved away or shrank view) or duplicate.
                        if !view.pending.remove(&pos) {
                            continue;
                        }
                        if !view.view.contains(pos) || view.sent.contains(&pos) {
                            continue;
                        }
                        deliver.push((pos, packet));
                    }
                    if deliver.is_empty() {
                        continue;
                    }
                    let mut batch = Vec::with_capacity(deliver.len() + 2);
                    batch.push(play::ChunkBatchStart.encode());
                    batch.extend(deliver.iter().map(|(_, packet)| packet.clone()));
                    let batch_size = i32::try_from(deliver.len()).unwrap_or(i32::MAX);
                    batch.push(play::ChunkBatchFinished { batch_size }.encode());
                    if let Err(Flow::Remove { reason }) = try_send_all(session, &batch) {
                        chunk_removed.push((result.client_id, reason));
                        continue;
                    }
                    for (pos, _) in deliver {
                        view.sent.insert(pos);
                    }
                }
                for (client_id, reason) in chunk_removed.drain(..) {
                    if let Some(session) = sessions.remove(&client_id) {
                        chunk_views.remove(&client_id);
                        log_removed(&session, &reason);
                    }
                }
                let playing_ids: Vec<ClientId> = sessions
                    .iter()
                    .filter(|(_, session)| session.state.is_playing())
                    .map(|(&id, _)| id)
                    .collect();
                for client_id in playing_ids {
                    let Some(session) = sessions.get(&client_id) else {
                        continue;
                    };
                    if !session.state.is_playing() {
                        continue;
                    }
                    let Some(view_state) = chunk_views.get_mut(&client_id) else {
                        continue;
                    };

                    let center = ChunkPos {
                        x: (session.transform.x.floor() as i32).div_euclid(16),
                        z: (session.transform.z.floor() as i32).div_euclid(16),
                    };
                    let effective = session.effective_view_distance(config.view_distance);
                    let radius = streaming_radius(&config, &sessions, client_id) as u8;
                    let new_view = ChunkView::new(center, radius);
                    let mut outbound: Vec<Vec<u8>> = Vec::new();
                    if effective != view_state.sent_view_distance {
                        outbound.push(
                            play::UpdateViewDistance {
                                view_distance: i32::from(effective),
                            }
                            .encode(),
                        );
                        view_state.sent_view_distance = effective;
                    }
                    if new_view.center() != view_state.view.center() {
                        outbound.push(
                            play::UpdateViewPosition {
                                chunk_x: center.x,
                                chunk_z: center.z,
                            }
                            .encode(),
                        );
                    }
                    if new_view != view_state.view {
                        view_state.view = new_view;
                        let leaving: Vec<ChunkPos> = view_state
                            .sent
                            .iter()
                            .copied()
                            .filter(|pos| !new_view.contains(*pos))
                            .collect();
                        for pos in leaving {
                            view_state.sent.remove(&pos);
                            outbound.push(
                                play::UnloadChunk {
                                    chunk_x: pos.x,
                                    chunk_z: pos.z,
                                }
                                .encode(),
                            );
                        }
                        view_state.pending.retain(|pos| new_view.contains(*pos));
                    }
                    if !outbound.is_empty() {
                        if let Err(Flow::Remove { reason }) =
                            try_send_all(session, &outbound)
                        {
                            chunk_removed.push((client_id, reason));
                            continue;
                        }
                    }

                    if !view_state.initial_batch_done {
                        let desired = initial_chunk_positions_around(view_state.view.center());
                        let missing: Vec<ChunkPos> = desired
                            .into_iter()
                            .filter(|pos| {
                                !view_state.sent.contains(pos)
                                    && !view_state.pending.contains(pos)
                            })
                            .collect();
                        if missing.is_empty() && view_state.pending.is_empty() {
                            view_state.initial_batch_done = true;
                        } else if !missing.is_empty()
                            && chunk_job_tx
                                .try_send(ChunkJob {
                                    client_id,
                                    positions: missing.clone(),
                                })
                                .is_ok()
                        {
                            view_state.pending.extend(missing);
                        }
                        if view_state.initial_batch_done && !view_state.teleported {
                            // Valence sends position + spawn only after the
                            // initial chunks, so the client cannot fall
                            // through unloaded terrain.
                            let packets = build_teleport_packets(view_state.spawn);
                            if let Err(Flow::Remove { reason }) =
                                try_send_all(session, &packets)
                            {
                                chunk_removed.push((client_id, reason));
                                continue;
                            }
                            view_state.teleported = true;
                        }
                        if !view_state.initial_batch_done {
                            continue;
                        }
                    }

                    let mut missing = Vec::new();
                    for pos in view_state.view.positions() {
                        if view_state.sent.contains(&pos) || view_state.pending.contains(&pos) {
                            continue;
                        }
                        missing.push(pos);
                        if missing.len() >= MAX_CHUNKS_PER_TICK {
                            break;
                        }
                    }
                    if !missing.is_empty()
                        && chunk_job_tx
                            .try_send(ChunkJob {
                                client_id,
                                positions: missing.clone(),
                            })
                            .is_ok()
                    {
                        view_state.pending.extend(missing);
                    }
                }
                for (client_id, reason) in chunk_removed.drain(..) {
                    if let Some(session) = sessions.remove(&client_id) {
                        chunk_views.remove(&client_id);
                        log_removed(&session, &reason);
                    }
                }

                // 2e. Poll datapack reload results and broadcast updated tags.
                while let Ok(state) = reload_rx.try_recv() {
                    reload_pending = false;
                    let packs = state.packs.len();
                    let functions = state.function_count();
                    let tags_packet = state.tags.encode_play();
                    *config
                        .datapacks
                        .write()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()) = state;
                    broadcast_play_packet(&sessions, None, &tags_packet, &mut broadcast_removed);
                    let message = format!("Reloaded {packs} datapack(s), {functions} function(s)");
                    let packet = play::SystemChat {
                        message,
                        overlay: false,
                    }
                    .encode();
                    broadcast_play_packet(&sessions, None, &packet, &mut broadcast_removed);
                }
                for (client_id, reason) in broadcast_removed.drain(..) {
                    if let Some(session) = sessions.remove(&client_id) {
                        chunk_views.remove(&client_id);
                        log_removed(&session, &reason);
                    }
                }

                // 3. Timeouts and KeepAlive scheduling.
                let now = Instant::now();
                let mut removed: Vec<(ClientId, String)> = Vec::new();
                for (&client_id, session) in sessions.iter_mut() {
                    if let Flow::Remove { reason } = session.on_tick(&config, now) {
                        removed.push((client_id, reason));
                    }
                }
                for (client_id, reason) in removed {
                    if let Some(session) = sessions.remove(&client_id) {
                        chunk_views.remove(&client_id);
                        log_removed(&session, &reason);
                    }
                }

                let online_now = sessions.values().filter(|s| s.state.is_playing()).count();
                metrics.set_online_players(online_now);

                // 4. Standby hibernation: 1 TPS, flush dirty chunks, evict
                //    every non-spawn chunk after the zero-player idle window.
                match standby.update(tick_start, online_now) {
                    StandbyTransition::Enter => {
                        metrics.set_hibernating(true);
                        metrics.record_standby_entry();
                        let world = Arc::clone(&world);
                        tokio::spawn(async move {
                            let outcome = match tokio::task::spawn_blocking(move || {
                                world.enter_standby()
                            })
                            .await
                            {
                                Ok(outcome) => outcome,
                                Err(err) => {
                                    warn!(error = %err, "standby snapshot task failed");
                                    return;
                                }
                            };
                            let dirty_count = outcome.dirty_chunks.len();
                            if !outcome.dirty_chunks.is_empty() {
                                match flush_dirty_chunks(
                                    outcome.world_dir,
                                    outcome.dirty_chunks,
                                )
                                .await
                                {
                                    Ok(written) => info!(
                                        chunks = written,
                                        "standby dirty-chunk flush completed"
                                    ),
                                    Err(err) => warn!(
                                        error = %err,
                                        "standby dirty-chunk flush failed"
                                    ),
                                }
                            }
                            info!(
                                evicted_chunks = outcome.evicted_chunks,
                                dirty_chunks = dirty_count,
                                "standby snapshot and eviction completed"
                            );
                        });
                        info!("entering standby hibernation (1 TPS)");
                    }
                    StandbyTransition::Wake => {
                        metrics.set_hibernating(false);
                        info!("leaving standby hibernation (20 TPS)");
                    }
                    StandbyTransition::None => {}
                }

                // 5. RSS soft throttling and emergency LRU eviction.
                if let Some(change) = throttle.update(metrics.rss_bytes()) {
                    metrics.set_view_distance(change.view_distance);
                    metrics.set_throttle_level(change.level as u8);
                    let rss_mb = metrics
                        .rss_bytes()
                        .map(|bytes| bytes as f64 / (1024.0 * 1024.0))
                        .unwrap_or(0.0);
                    if change.evict_emergency {
                        let evicted = world.emergency_evict();
                        metrics.record_emergency_eviction(evicted);
                        warn!(
                            level = change.level.as_str(),
                            rss_mb,
                            view_distance = change.view_distance,
                            evicted_chunks = evicted,
                            "emergency RSS throttling: view distance reduced and LRU eviction triggered"
                        );
                    } else if change.level == ThrottleLevel::Normal {
                        info!(
                            rss_mb,
                            view_distance = change.view_distance,
                            "RSS throttling cleared; view distance restored"
                        );
                    } else {
                        warn!(
                            level = change.level.as_str(),
                            rss_mb,
                            view_distance = change.view_distance,
                            "soft RSS throttling: view distance reduced"
                        );
                    }
                }

                // 6. MSPT observability: warn if a tick overruns its 50 ms budget.
                let elapsed = tick_start.elapsed();
                metrics.ticks_total.fetch_add(1, Ordering::Relaxed);
                if elapsed > TICK_PERIOD {
                    metrics.tick_overruns_total.fetch_add(1, Ordering::Relaxed);
                    warn!(
                        mspt_ms = elapsed.as_secs_f64() * 1000.0,
                        sessions = sessions.len(),
                        "tick exceeded the 50 ms budget"
                    );
                }
                if let Some(tx) = &tick_sample_tx {
                    let elapsed_ns = u64::try_from(elapsed.as_nanos()).unwrap_or(u64::MAX);
                    if let Err(mpsc::error::TrySendError::Full(_)) = tx.try_send(elapsed_ns) {
                        metrics
                            .tick_samples_dropped_total
                            .fetch_add(1, Ordering::Relaxed);
                    }
                }

                let period = if standby.is_hibernating() {
                    STANDBY_TICK_PERIOD
                } else {
                    TICK_PERIOD
                };
                next_tick = tick_start + period;
                let after_tick = Instant::now();
                if next_tick <= after_tick {
                    next_tick = after_tick + period;
                }
            }
        }
    }

    // Graceful shutdown: ask every writer to flush and close, then stop JVM plugins.
    let count = sessions.len();
    for session in sessions.into_values() {
        session.request_close();
    }
    chunk_worker.abort();
    // Persist dirty chunks off the tick loop before exiting.
    let flush_world = Arc::clone(&world);
    let dirty =
        match tokio::task::spawn_blocking(move || flush_world.snapshot_dirty_for_flush()).await {
            Ok(chunks) => chunks,
            Err(err) => {
                warn!(error = %err, "shutdown dirty-chunk snapshot failed");
                Vec::new()
            }
        };
    if !dirty.is_empty() {
        let world_dir = world.world_dir().to_path_buf();
        match flush_dirty_chunks(world_dir, dirty).await {
            Ok(written) => info!(chunks = written, "shutdown dirty-chunk flush completed"),
            Err(err) => warn!(error = %err, "shutdown dirty-chunk flush failed"),
        }
    }
    if let Some(bridge) = jvm {
        bridge.shutdown();
    }
    if count > 0 {
        info!(
            connections = count,
            "tick loop stopped; closing connections"
        );
    }
}

/// Build the static play-state join packets sent right after configuration.
///
/// Following Valence's join ordering, only the login/state packets and the
/// view center are sent here; `spawn_position` and the initial `player_position`
/// teleport are deferred until the first chunk batch has been delivered.
fn build_join_packets(
    entity_id: i32,
    max_players: usize,
    view_distance: i32,
    spawn_chunk: ChunkPos,
) -> Vec<Vec<u8>> {
    let max_players = i32::try_from(max_players).unwrap_or(i32::MAX);
    vec![
        play::Login::flat_overworld(entity_id, max_players, view_distance).encode(),
        play::Difficulty::normal_unlocked().encode(),
        play::PlayerAbilities::defaults().encode(),
        play::UpdateViewPosition {
            chunk_x: spawn_chunk.x,
            chunk_z: spawn_chunk.z,
        }
        .encode(),
        play::HeldItemSlot { slot: 0 }.encode(),
    ]
}

/// Spawn position + initial teleport, sent after the initial chunk batch.
fn build_teleport_packets(spawn: (i32, i32, i32)) -> Vec<Vec<u8>> {
    vec![
        play::SpawnPosition {
            location: play::BlockPos {
                x: spawn.0,
                y: spawn.1,
                z: spawn.2,
            },
            angle: 0.0,
        }
        .encode(),
        play::PlayerPosition {
            teleport_id: 1,
            x: f64::from(spawn.0) + 0.5,
            y: f64::from(spawn.1),
            z: f64::from(spawn.2) + 0.5,
            dx: 0.0,
            dy: 0.0,
            dz: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            flags: 0,
        }
        .encode(),
    ]
}

/// Send a list of encoded packets, stopping at the first queue failure.
fn try_send_all(session: &Session, packets: &[Vec<u8>]) -> Result<(), Flow> {
    for packet in packets {
        session.try_send_packet(packet.clone())?;
    }
    Ok(())
}

fn streaming_radius(
    config: &ServerConfig,
    sessions: &HashMap<ClientId, Session>,
    client_id: ClientId,
) -> i32 {
    let base = sessions
        .get(&client_id)
        .map_or(config.view_distance, |session| {
            session.effective_view_distance(config.view_distance)
        });
    i32::from(base).clamp(1, MAX_STREAMING_RADIUS)
}

/// Background chunk worker: loads Anvil chunks and encodes `map_chunk` batches
/// on Tokio's blocking pool, keeping the tick loop free of I/O and compression.
async fn chunk_worker(
    world: Arc<WorldRuntime>,
    mut jobs: mpsc::Receiver<ChunkJob>,
    results: mpsc::Sender<ChunkResult>,
) {
    while let Some(job) = jobs.recv().await {
        let world = Arc::clone(&world);
        let client_id = job.client_id;
        let positions = job.positions;
        let built = tokio::task::spawn_blocking(move || {
            for pos in &positions {
                // Try loading from disk first; if chunk doesn't exist on disk,
                // the flat terrain will be used (auto-generated).
                // In production, integrate terrain generation here.
                world.load_chunk_from_disk(*pos);
            }
            // Batch framing is added by the tick loop after stale positions
            // are filtered out against the player's current chunk view.
            let packets = positions
                .iter()
                .map(|pos| world.build_chunk_packet(*pos))
                .collect();
            ChunkResult {
                client_id,
                positions,
                packets,
            }
        })
        .await;
        match built {
            Ok(result) => {
                if results.send(result).await.is_err() {
                    break;
                }
            }
            Err(err) => warn!(error = %err, "chunk worker task failed"),
        }
    }
}

fn send_system_chat(
    sessions: &HashMap<ClientId, Session>,
    client_id: ClientId,
    message: String,
    removed: &mut Vec<(ClientId, String)>,
) {
    let Some(session) = sessions.get(&client_id) else {
        return;
    };
    let packet = play::SystemChat {
        message,
        overlay: false,
    }
    .encode();
    if let Err(Flow::Remove { reason }) = session.try_send_packet(packet) {
        if !removed.iter().any(|(id, _)| *id == client_id) {
            removed.push((client_id, reason));
        }
    }
}

/// Execute built-in slash commands (`/reload`, `/function`, `/say`, `/help`).
/// Returns `true` when the command was handled and must not be forwarded.
#[allow(clippy::too_many_arguments)]
fn handle_builtin_command(
    message: &str,
    sender: ClientId,
    sessions: &HashMap<ClientId, Session>,
    world: &WorldRuntime,
    config: &ServerConfig,
    removed: &mut Vec<(ClientId, String)>,
    reload_pending: &mut bool,
    reload_tx: &mpsc::Sender<DatapackState>,
) -> bool {
    let Some(command_line) = message.strip_prefix('/') else {
        return false;
    };
    let (command, args) = match command_line.split_once(char::is_whitespace) {
        Some((command, args)) => (command, args.trim()),
        None => (command_line.trim(), ""),
    };
    let command = command.strip_prefix("minecraft:").unwrap_or(command);
    match command {
        "reload" => {
            if *reload_pending {
                send_system_chat(
                    sessions,
                    sender,
                    "Datapack reload is already in progress".to_owned(),
                    removed,
                );
            } else {
                *reload_pending = true;
                let world_dir = config.world_dir();
                let tx = reload_tx.clone();
                tokio::task::spawn_blocking(move || {
                    let state = DatapackState::load(&world_dir);
                    let _ = tx.blocking_send(state);
                });
                send_system_chat(
                    sessions,
                    sender,
                    "Reloading datapacks...".to_owned(),
                    removed,
                );
            }
            true
        }
        "say" => {
            let packet = play::SystemChat {
                message: format!("[Server] {args}"),
                overlay: false,
            }
            .encode();
            broadcast_play_packet(sessions, None, &packet, removed);
            true
        }
        "function" => {
            if args.is_empty() {
                send_system_chat(
                    sessions,
                    sender,
                    "Usage: /function <namespace:name>".to_owned(),
                    removed,
                );
            } else {
                execute_function(args, 0, sender, sessions, world, config, removed);
            }
            true
        }
        "help" => {
            send_system_chat(
                sessions,
                sender,
                "Commands: /reload, /function <id>, /say <message>".to_owned(),
                removed,
            );
            true
        }
        _ => false,
    }
}

fn execute_function(
    id: &str,
    depth: usize,
    sender: ClientId,
    sessions: &HashMap<ClientId, Session>,
    world: &WorldRuntime,
    config: &ServerConfig,
    removed: &mut Vec<(ClientId, String)>,
) {
    if depth > MAX_FUNCTION_DEPTH {
        send_system_chat(
            sessions,
            sender,
            format!("Function recursion limit reached at {id}"),
            removed,
        );
        return;
    }
    let commands = {
        let guard = config
            .datapacks
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.function(id).map(<[String]>::to_vec)
    };
    let Some(commands) = commands else {
        send_system_chat(sessions, sender, format!("Unknown function: {id}"), removed);
        return;
    };
    for line in commands.iter().take(MAX_FUNCTION_COMMANDS_PER_CALL) {
        let line = line.trim();
        let line = line.strip_prefix('/').unwrap_or(line);
        let (command, args) = match line.split_once(char::is_whitespace) {
            Some((command, args)) => (command, args.trim()),
            None => (line, ""),
        };
        let command = command.strip_prefix("minecraft:").unwrap_or(command);
        match command {
            "say" => {
                let packet = play::SystemChat {
                    message: args.to_owned(),
                    overlay: false,
                }
                .encode();
                broadcast_play_packet(sessions, None, &packet, removed);
            }
            "setblock" => {
                let mut parts = args.split_whitespace();
                let (Some(x), Some(y), Some(z), Some(block)) =
                    (parts.next(), parts.next(), parts.next(), parts.next())
                else {
                    debug!(function = %id, "ignoring malformed setblock in function");
                    continue;
                };
                let (Ok(x), Ok(y), Ok(z)) = (x.parse::<i32>(), y.parse::<i32>(), z.parse::<i32>())
                else {
                    debug!(function = %id, "ignoring non-integer setblock coordinates");
                    continue;
                };
                let Some(state) = parse_block_state(block) else {
                    debug!(function = %id, block = %block, "unknown block in function");
                    continue;
                };
                if world.set_block(x, y, z, state).is_some() {
                    let packet = play::BlockUpdate {
                        location: play::BlockPos { x, y, z },
                        block_state: state as i32,
                    }
                    .encode();
                    broadcast_play_packet(sessions, None, &packet, removed);
                }
            }
            "function" => {
                if !args.is_empty() {
                    execute_function(args, depth + 1, sender, sessions, world, config, removed);
                }
            }
            other => {
                debug!(function = %id, command = %other, "ignoring unsupported function command");
            }
        }
    }
}

fn register_session(
    sessions: &mut HashMap<ClientId, Session>,
    connection: NewConnection,
    config: &ServerConfig,
    now: Instant,
    metrics: &Arc<ServerMetrics>,
) {
    let client_id = connection.client_id;
    let peer_addr = connection.peer_addr;
    if sessions.len() >= config.max_connections || sessions.contains_key(&client_id) {
        metrics.connection_rejected();
        let _ = connection.outbound_tx.try_send(Outbound::Close);
        warn!(client_id, %peer_addr, "rejecting session: capacity reached");
        return;
    }
    sessions.insert(
        client_id,
        Session::new(connection, now, Arc::clone(metrics)),
    );
    debug!(client_id, %peer_addr, "session registered");
}

fn apply_jvm_commands(
    commands: Vec<JvmCommand>,
    sessions: &HashMap<ClientId, Session>,
    world: &WorldRuntime,
    removed: &mut Vec<(ClientId, String)>,
) {
    for cmd in commands {
        match cmd {
            JvmCommand::SendMessage { uuid, message } => {
                let packet = play::SystemChat {
                    message,
                    overlay: false,
                }
                .encode();
                for (&client_id, session) in sessions {
                    if session.state.is_playing() && session.uuid == Some(uuid) {
                        if let Err(Flow::Remove { reason }) =
                            session.try_send_packet(packet.clone())
                        {
                            if !removed.iter().any(|(id, _)| *id == client_id) {
                                removed.push((client_id, reason));
                            }
                        }
                    }
                }
            }
            JvmCommand::Broadcast { message } => {
                let packet = play::SystemChat {
                    message,
                    overlay: false,
                }
                .encode();
                broadcast_play_packet(sessions, None, &packet, removed);
            }
            JvmCommand::CancelBlockBreak { x, y, z, .. } => {
                let restored = crate::world::DEFAULT_PLACED_BLOCK_STATE;
                if world.set_block(x, y, z, restored).is_some() {
                    let packet = play::BlockUpdate {
                        location: play::BlockPos { x, y, z },
                        block_state: restored as i32,
                    }
                    .encode();
                    broadcast_play_packet(sessions, None, &packet, removed);
                }
            }
            JvmCommand::SetBlock {
                x,
                y,
                z,
                block_state,
            } => {
                if block_state >= 0 && world.set_block(x, y, z, block_state as u32).is_some() {
                    let packet = play::BlockUpdate {
                        location: play::BlockPos { x, y, z },
                        block_state,
                    }
                    .encode();
                    broadcast_play_packet(sessions, None, &packet, removed);
                }
            }
            JvmCommand::Log { level, message } => match level {
                0..=1 => info!(source = "jvm", "{message}"),
                2 => warn!(source = "jvm", "{message}"),
                _ => tracing::error!(source = "jvm", "{message}"),
            },
        }
    }
}

fn broadcast_play_packet(
    sessions: &HashMap<ClientId, Session>,
    exclude: Option<ClientId>,
    packet: &[u8],
    removed: &mut Vec<(ClientId, String)>,
) {
    for (&client_id, session) in sessions {
        if !session.state.is_playing() || exclude == Some(client_id) {
            continue;
        }
        if let Err(Flow::Remove { reason }) = session.try_send_packet(packet.to_vec()) {
            if !removed.iter().any(|(id, _)| *id == client_id) {
                removed.push((client_id, reason));
            }
        }
    }
}

fn log_removed(session: &Session, reason: &str) {
    match session.username.as_deref() {
        Some(player) if session.state.is_playing() => {
            info!(
                client_id = session.id,
                player, reason, "player disconnected"
            );
        }
        Some(player) => {
            debug!(client_id = session.id, player, reason, "session removed");
        }
        None => {
            debug!(client_id = session.id, peer = %session.peer_addr, reason, "session removed");
        }
    }
}
