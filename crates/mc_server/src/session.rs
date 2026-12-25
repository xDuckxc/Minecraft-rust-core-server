//! Per-player protocol state machine, driven by the 20 TPS tick loop.
//!
//! States: `Handshake -> Status | Login -> Configuration -> Play`.
//! Offline-mode login is complete at `Play`; `Play` currently handles
//! KeepAlive (send every 15 s, disconnect after 30 s without a response).

use std::net::SocketAddr;
use std::sync::Arc;

use mc_protocol::packets::configuration;
use mc_protocol::packets::handshake::{Handshake, NextState};
#[cfg(feature = "online-mode")]
use mc_protocol::packets::login::EncryptionRequest;
use mc_protocol::packets::login::{
    LoginAcknowledged, LoginDisconnect, LoginStart, LoginSuccess, SetCompression,
};
use mc_protocol::packets::play;
use mc_protocol::packets::split_packet;
use mc_protocol::packets::status::{PingRequest, PongResponse, StatusRequest, StatusResponse};
use mc_protocol::registries_1_21_4::SYNCED_REGISTRIES;
use mc_protocol::{GAME_VERSION, PROTOCOL_VERSION};
use tokio::sync::mpsc;
use tokio::time::Instant;
use tracing::{debug, info};
use uuid::Uuid;

use crate::config::ServerConfig;
use crate::identity::{is_valid_username, offline_uuid};
use crate::metrics::ServerMetrics;
use crate::network::{ClientId, EncryptionGate, InboundEvent, NewConnection, Outbound};
use crate::status::build_status_json;

/// Sub-phase of the login state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginPhase {
    /// Waiting for Login Start.
    Start,
    /// Encryption Request was sent; waiting for Encryption Response.
    AwaitingEncryption,
    /// Decrypted shared secret; waiting for the Mojang `hasJoined` result.
    Authenticating,
    /// Login Success was sent; waiting for Login Acknowledged.
    AwaitingAck,
}

/// Sub-phase of the configuration state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigPhase {
    /// `select_known_packs` offer sent; waiting for the client's selection.
    AwaitKnownPacks,
    /// Registry data, tags and `finish_configuration` sent; waiting for the
    /// client's `finish_configuration` acknowledgement.
    AwaitFinish,
}

/// Protocol state of one connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Waiting for the handshake packet.
    Handshake,
    /// Server list ping.
    Status,
    /// Login handshake ordered by [`LoginPhase`].
    Login(LoginPhase),
    /// Configuration state after Login Acknowledged.
    Configuration,
    /// Play state.
    Play,
}

impl State {
    /// Human-readable name used in logs and errors.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Handshake => "handshake",
            Self::Status => "status",
            Self::Login(_) => "login",
            Self::Configuration => "configuration",
            Self::Play => "play",
        }
    }

    /// `true` when the player has finished login and configuration.
    #[must_use]
    pub const fn is_playing(self) -> bool {
        matches!(self, Self::Play)
    }
}

/// What the tick loop should do with a session after an event or timer.
#[derive(Debug)]
pub enum Flow {
    /// Keep the session registered.
    Continue,
    /// Unregister the session (connection closed, timed out, or slow consumer).
    Remove { reason: String },
}

#[derive(Debug, Clone, Copy)]
struct PendingKeepAlive {
    id: i64,
    sent_at: Instant,
}

/// Play-state actions emitted by a session for the tick loop to apply and
/// broadcast (Milestone 2.4) and forward to the JVM shim (Milestone 4).
#[derive(Debug, Clone, PartialEq)]
pub enum PlayEvent {
    PlayerJoined {
        client_id: ClientId,
        uuid: Uuid,
        username: String,
    },
    PlayerMoved {
        client_id: ClientId,
        entity_id: i32,
        packet: Vec<u8>,
        chunk_x: i32,
        chunk_z: i32,
    },
    BlockBroken {
        client_id: ClientId,
        uuid: Uuid,
        x: i32,
        y: i32,
        z: i32,
    },
    BlockPlaced {
        client_id: ClientId,
        x: i32,
        y: i32,
        z: i32,
        block_state: u32,
    },
    Chat {
        client_id: ClientId,
        uuid: Uuid,
        username: String,
        message: String,
    },
}

/// Last known world-space transform of a connected player.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerTransform {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
}

impl Default for PlayerTransform {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 64.0,
            z: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            on_ground: true,
        }
    }
}

/// Upper bound of queued [`PlayEvent`] items per session per tick.
const MAX_PENDING_PLAY_EVENTS: usize = 64;

/// One connected client.
#[derive(Debug)]
pub struct Session {
    pub id: ClientId,
    pub entity_id: i32,
    pub peer_addr: SocketAddr,
    pub state: State,
    pub username: Option<String>,
    pub uuid: Option<Uuid>,
    pub transform: PlayerTransform,
    pub connected_at: Instant,
    pub last_activity: Instant,
    config_phase: ConfigPhase,
    client_view_distance: Option<u8>,
    outbound: mpsc::Sender<Outbound>,
    pub inbound: mpsc::Receiver<InboundEvent>,
    next_keepalive_at: Option<Instant>,
    pending_keepalive: Option<PendingKeepAlive>,
    pending_events: Vec<PlayEvent>,
    metrics: Arc<ServerMetrics>,
    #[cfg_attr(not(feature = "online-mode"), allow(dead_code))]
    auth: crate::SharedAuth,
    #[cfg_attr(not(feature = "online-mode"), allow(dead_code))]
    encryption: Arc<EncryptionGate>,
    #[cfg(feature = "online-mode")]
    auth_result:
        Option<tokio::sync::oneshot::Receiver<Result<crate::online::AuthenticatedProfile, String>>>,
}

impl Session {
    /// Create a session in the `Handshake` state.
    #[must_use]
    pub fn new(connection: NewConnection, now: Instant, metrics: Arc<ServerMetrics>) -> Self {
        let NewConnection {
            client_id,
            peer_addr,
            outbound_tx,
            inbound_rx,
            auth,
            encryption,
        } = connection;
        Self {
            id: client_id,
            entity_id: (client_id & 0x7fff_ffff) as i32,
            peer_addr,
            state: State::Handshake,
            username: None,
            uuid: None,
            transform: PlayerTransform::default(),
            connected_at: now,
            last_activity: now,
            config_phase: ConfigPhase::AwaitKnownPacks,
            client_view_distance: None,
            outbound: outbound_tx,
            inbound: inbound_rx,
            next_keepalive_at: None,
            pending_keepalive: None,
            pending_events: Vec::new(),
            metrics,
            auth,
            encryption,
            #[cfg(feature = "online-mode")]
            auth_result: None,
        }
    }

    /// Drain play-state events produced since the last tick.
    pub fn drain_play_events(&mut self) -> Vec<PlayEvent> {
        std::mem::take(&mut self.pending_events)
    }

    /// Effective chunk streaming radius: the smaller of the client's requested
    /// view distance and the server's base view distance, clamped to `2..=32`.
    #[must_use]
    pub fn effective_view_distance(&self, server_base: u8) -> u8 {
        let requested = self.client_view_distance.unwrap_or(server_base);
        requested.min(server_base).clamp(2, 32)
    }

    /// Push a broadcast packet to this session's bounded writer queue.
    pub fn try_send_packet(&self, body: Vec<u8>) -> Result<(), Flow> {
        self.send_packet(body)
    }

    fn push_play_event(&mut self, event: PlayEvent) {
        if self.pending_events.len() < MAX_PENDING_PLAY_EVENTS {
            self.pending_events.push(event);
        }
    }

    /// Best-effort close used during graceful server shutdown.
    pub fn request_close(&self) {
        let _ = self.outbound.try_send(Outbound::Close);
    }

    fn send_control(&self, message: Outbound) -> Result<(), Flow> {
        match self.outbound.try_send(message) {
            Ok(()) => Ok(()),
            Err(mpsc::error::TrySendError::Full(_)) => {
                self.metrics.slow_consumer_drop();
                Err(Flow::Remove {
                    reason: "slow consumer: outbound queue (256) is full".into(),
                })
            }
            Err(mpsc::error::TrySendError::Closed(_)) => Err(Flow::Remove {
                reason: "writer task closed".into(),
            }),
        }
    }

    fn send_packet(&self, body: Vec<u8>) -> Result<(), Flow> {
        self.send_control(Outbound::Packet(body))
    }

    fn send_set_compression(&self, threshold: i32) -> Result<(), Flow> {
        let body = SetCompression { threshold }.encode();
        self.send_control(Outbound::SetCompression { threshold, body })
    }

    fn disconnect(&self, packet: Option<Vec<u8>>, reason: impl Into<String>) -> Flow {
        if let Some(body) = packet {
            let _ = self.outbound.try_send(Outbound::Packet(body));
        }
        let _ = self.outbound.try_send(Outbound::Close);
        Flow::Remove {
            reason: reason.into(),
        }
    }

    fn disconnect_for_state(&self, state: State, message: &str) -> Flow {
        match state {
            State::Login(_) => {
                self.disconnect(Some(LoginDisconnect::text(message).encode()), message)
            }
            State::Configuration => self.disconnect(
                Some(
                    configuration::Disconnect {
                        message: message.to_owned(),
                    }
                    .encode(),
                ),
                message,
            ),
            State::Play => self.disconnect(
                Some(
                    play::Disconnect {
                        message: message.to_owned(),
                    }
                    .encode(),
                ),
                message,
            ),
            State::Handshake | State::Status => self.disconnect(None, message),
        }
    }

    fn violation(&self, detail: impl Into<String>) -> Flow {
        let state = self.state;
        let detail = detail.into();
        match state {
            State::Login(_) => self.disconnect_for_state(state, &format!("Login failed: {detail}")),
            _ => self.disconnect_for_state(state, &detail),
        }
    }

    /// Handle one inbound event (packet or reader-closed).
    pub fn handle_event(
        &mut self,
        event: InboundEvent,
        config: &ServerConfig,
        online_players: usize,
        now: Instant,
    ) -> Flow {
        match event {
            InboundEvent::Closed { reason } => Flow::Remove {
                reason: reason.unwrap_or_else(|| "peer closed connection".into()),
            },
            InboundEvent::Packet(body) => {
                self.last_activity = now;
                self.handle_packet(&body, config, online_players, now)
            }
            InboundEvent::EncryptionEstablished {
                shared_secret,
                server_hash,
            } => {
                self.last_activity = now;
                self.handle_encryption_established(shared_secret, server_hash, config)
            }
            InboundEvent::EncryptionRejected { reason } => {
                self.last_activity = now;
                self.handle_encryption_rejected(&reason)
            }
        }
    }

    fn handle_packet(
        &mut self,
        body: &[u8],
        config: &ServerConfig,
        online_players: usize,
        now: Instant,
    ) -> Flow {
        let (id, payload) = match split_packet(body) {
            Ok(parts) => parts,
            Err(err) => return self.violation(format!("malformed packet id: {err}")),
        };
        match self.state {
            State::Handshake => self.handle_handshake(id, payload),
            State::Status => self.handle_status(id, payload, config, online_players),
            State::Login(LoginPhase::Start) => self.handle_login_start(id, payload, config),
            State::Login(LoginPhase::AwaitingAck) => self.handle_login_ack(id, payload, config),
            State::Login(LoginPhase::AwaitingEncryption | LoginPhase::Authenticating) => self
                .disconnect_for_state(
                    self.state,
                    &format!("unexpected packet 0x{id:02x} during login"),
                ),
            State::Configuration => self.handle_configuration(id, payload, config, now),
            State::Play => self.handle_play(id, payload),
        }
    }

    fn handle_handshake(&mut self, id: i32, payload: &[u8]) -> Flow {
        if id != Handshake::ID {
            return self.disconnect(
                None,
                format!("unexpected packet 0x{id:02x} in handshake state"),
            );
        }
        let handshake = match Handshake::decode(payload) {
            Ok(hs) => hs,
            Err(err) => return self.disconnect(None, format!("invalid handshake: {err}")),
        };
        match handshake.next_state {
            NextState::Status => {
                self.state = State::Status;
                Flow::Continue
            }
            NextState::Login => {
                if handshake.protocol_version != PROTOCOL_VERSION {
                    let message = format!(
                        "Incompatible client! Please use {GAME_VERSION} (protocol {PROTOCOL_VERSION})"
                    );
                    return self
                        .disconnect(Some(LoginDisconnect::text(&message).encode()), message);
                }
                self.state = State::Login(LoginPhase::Start);
                Flow::Continue
            }
            NextState::Transfer => {
                let message = "Transfers are not supported by this server";
                self.disconnect(Some(LoginDisconnect::text(message).encode()), message)
            }
        }
    }

    fn handle_status(
        &mut self,
        id: i32,
        payload: &[u8],
        config: &ServerConfig,
        online_players: usize,
    ) -> Flow {
        match id {
            StatusRequest::ID => {
                if let Err(err) = StatusRequest::decode(payload) {
                    return self.disconnect(None, format!("invalid status request: {err}"));
                }
                let json = build_status_json(&config.motd, online_players, config.max_players, &[]);
                let body = StatusResponse { json }.encode();
                if let Err(flow) = self.send_packet(body) {
                    return flow;
                }
                Flow::Continue
            }
            PingRequest::ID => {
                let ping = match PingRequest::decode(payload) {
                    Ok(ping) => ping,
                    Err(err) => return self.disconnect(None, format!("invalid ping: {err}")),
                };
                let body = PongResponse { time: ping.time }.encode();
                if let Err(flow) = self.send_packet(body) {
                    return flow;
                }
                Flow::Continue
            }
            _ => self.disconnect(
                None,
                format!("unexpected packet 0x{id:02x} in status state"),
            ),
        }
    }

    fn handle_login_start(&mut self, id: i32, payload: &[u8], config: &ServerConfig) -> Flow {
        let state = State::Login(LoginPhase::Start);
        if id != LoginStart::ID {
            return self.disconnect_for_state(
                state,
                &format!("unexpected packet 0x{id:02x} during login"),
            );
        }
        let start = match LoginStart::decode(payload) {
            Ok(start) => start,
            Err(err) => {
                return self.disconnect_for_state(state, &format!("Invalid login start: {err}"));
            }
        };
        if !is_valid_username(&start.username) {
            return self.disconnect_for_state(state, "Invalid username");
        }

        if config.online_mode {
            #[cfg(feature = "online-mode")]
            {
                return self.begin_online_login(state, &start.username);
            }
            #[cfg(not(feature = "online-mode"))]
            {
                // Startup validation rejects this too; keep a defensive check so
                // an offline build can never silently fall back to offline auth.
                return self
                    .disconnect_for_state(state, "Online mode is not available in this build");
            }
        }

        let uuid = offline_uuid(&start.username);

        // TODO: SetCompression disabled during debug
        // if config.compression_threshold >= 0 {
        //     if let Err(flow) = self.send_set_compression(config.compression_threshold) {
        //         return flow;
        //     }
        // }
        let success = LoginSuccess {
            uuid,
            username: start.username.clone(),
            properties: Vec::new(),
        };
        if let Err(flow) = self.send_packet(success.encode()) {
            return flow;
        }

        self.username = Some(start.username);
        self.uuid = Some(uuid);
        self.state = State::Login(LoginPhase::AwaitingAck);
        Flow::Continue
    }

    #[cfg(feature = "online-mode")]
    fn begin_online_login(&mut self, state: State, username: &str) -> Flow {
        let Some(auth) = self.auth.as_ref() else {
            return self
                .disconnect_for_state(state, "Online mode is not configured on this server");
        };
        let token: [u8; 4] = rand::random();
        let request = EncryptionRequest {
            server_id: auth.server_id().to_owned(),
            public_key: auth.public_key_der().to_vec(),
            verify_token: token.to_vec(),
            should_authenticate: true,
        };
        self.encryption.expect_response(token);
        self.username = Some(username.to_owned());
        if let Err(flow) = self.send_packet(request.encode()) {
            return flow;
        }
        self.state = State::Login(LoginPhase::AwaitingEncryption);
        Flow::Continue
    }

    fn handle_encryption_established(
        &mut self,
        shared_secret: [u8; 16],
        server_hash: String,
        config: &ServerConfig,
    ) -> Flow {
        #[cfg(feature = "online-mode")]
        {
            if self.state != State::Login(LoginPhase::AwaitingEncryption) {
                return self.violation("unexpected encryption response");
            }
            if let Err(flow) = self.send_control(Outbound::SetEncryption { key: shared_secret }) {
                return flow;
            }
            let Some(username) = self.username.clone() else {
                return self.violation("missing username during encryption");
            };
            let url = config.session_server_url.clone();
            let (tx, rx) = tokio::sync::oneshot::channel();
            // Blocking DNS + HTTP runs on Tokio's blocking pool; the tick loop
            // polls only the oneshot result on subsequent ticks.
            tokio::task::spawn_blocking(move || {
                let _ = tx.send(crate::online::verify_session(&url, &username, &server_hash));
            });
            self.auth_result = Some(rx);
            self.state = State::Login(LoginPhase::Authenticating);
            Flow::Continue
        }
        #[cfg(not(feature = "online-mode"))]
        {
            let _ = (shared_secret, server_hash, config);
            self.violation("online mode is not available in this build")
        }
    }

    fn handle_encryption_rejected(&mut self, reason: &str) -> Flow {
        let message = format!("Encryption failed: {reason}");
        match self.state {
            State::Login(_) => self.disconnect_for_state(self.state, &message),
            _ => self.violation(message),
        }
    }

    fn handle_login_ack(&mut self, id: i32, payload: &[u8], config: &ServerConfig) -> Flow {
        let state = State::Login(LoginPhase::AwaitingAck);
        if id != LoginAcknowledged::ID {
            return self.disconnect_for_state(
                state,
                &format!("unexpected packet 0x{id:02x} after login success"),
            );
        }
        if let Err(err) = LoginAcknowledged::decode(payload) {
            return self.disconnect_for_state(state, &format!("invalid login acknowledged: {err}"));
        }
        if let Some(pack) = &config.resource_pack {
            let push = configuration::ResourcePackPush {
                uuid: Uuid::new_v4(),
                url: pack.url.clone(),
                hash: pack.sha1.clone(),
                required: pack.required,
                prompt: pack.prompt.clone(),
            };
            if let Err(flow) = self.send_packet(push.encode()) {
                return flow;
            }
        }
        // Vanilla configuration negotiation: offer the core known pack, then
        // wait for the client's selection before sending registry data.
        if let Err(flow) =
            self.send_packet(configuration::SelectKnownPacks::core().encode_clientbound())
        {
            return flow;
        }
        if let Err(flow) = self.send_packet(configuration::FeatureFlags::vanilla().encode()) {
            return flow;
        }
        if let Err(flow) =
            self.send_packet(configuration::CustomPayload::brand("HybridMC-RS").encode())
        {
            return flow;
        }
        self.state = State::Configuration;
        self.config_phase = ConfigPhase::AwaitKnownPacks;
        Flow::Continue
    }

    fn send_configuration_registries(&mut self, config: &ServerConfig) -> Flow {
        debug!(client_id = self.id, "sending registry entries (without data)");
        // Send registry entries with IDs only (data = None)
        // This tells client to use its local vanilla registry data
        for (registry_id, ids) in SYNCED_REGISTRIES {
            let packet = configuration::RegistryData::from_known_pack_ids(registry_id, ids);
            debug!(client_id = self.id, registry = registry_id, "sending registry");
            if let Err(flow) = self.send_packet(packet.encode()) {
                return flow;
            }
        }
        
        let tags = {
            let guard = config
                .datapacks
                .read()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.tags.clone()
        };
        debug!(client_id = self.id, "sending tags");
        if let Err(flow) = self.send_packet(tags.encode()) {
            return flow;
        }
        debug!(client_id = self.id, "sending finish configuration");
        if let Err(flow) = self.send_packet(configuration::FinishConfiguration.encode()) {
            return flow;
        }
        self.config_phase = ConfigPhase::AwaitFinish;
        Flow::Continue
    }

    fn handle_configuration(
        &mut self,
        id: i32,
        payload: &[u8],
        config: &ServerConfig,
        now: Instant,
    ) -> Flow {
        debug!(client_id = self.id, packet_id = id, "handling configuration packet");
        match id {
            configuration::serverbound::FINISH_CONFIGURATION => {
                if let Err(err) = configuration::FinishConfiguration::decode(payload) {
                    return self.disconnect_for_state(
                        State::Configuration,
                        &format!("invalid finish configuration: {err}"),
                    );
                }
                if self.config_phase != ConfigPhase::AwaitFinish {
                    return self.disconnect_for_state(
                        State::Configuration,
                        "finish configuration before known-pack negotiation",
                    );
                }
                self.state = State::Play;
                self.pending_keepalive = None;
                self.next_keepalive_at = Some(now + config.keepalive_interval);
                let username = self.username.clone().unwrap_or_else(|| "?".to_owned());
                let uuid = self.uuid.unwrap_or_else(Uuid::nil);
                info!(
                    client_id = self.id,
                    player = %username,
                    %uuid,
                    "player joined"
                );
                self.push_play_event(PlayEvent::PlayerJoined {
                    client_id: self.id,
                    uuid,
                    username,
                });
                Flow::Continue
            }
            configuration::serverbound::SELECT_KNOWN_PACKS => {
                let selection = match configuration::SelectKnownPacks::decode(payload) {
                    Ok(selection) => selection,
                    Err(err) => {
                        return self.disconnect_for_state(
                            State::Configuration,
                            &format!("invalid select known packs: {err}"),
                        );
                    }
                };
                debug!(
                    client_id = self.id,
                    core = selection.contains_core(),
                    packs = selection.packs.len(),
                    "client known-pack selection"
                );
                if self.config_phase == ConfigPhase::AwaitKnownPacks {
                    return self.send_configuration_registries(config);
                }
                Flow::Continue
            }
            configuration::serverbound::CLIENT_INFORMATION => {
                match configuration::ClientInformation::decode(payload) {
                    Ok(info) => {
                        let clamped = info.view_distance.clamp(2, 32);
                        self.client_view_distance = Some(clamped as u8);
                    }
                    Err(err) => {
                        return self.disconnect_for_state(
                            State::Configuration,
                            &format!("invalid client information: {err}"),
                        );
                    }
                }
                Flow::Continue
            }
            configuration::serverbound::KEEP_ALIVE => {
                if let Err(err) = configuration::KeepAlive::decode(payload) {
                    return self.disconnect_for_state(
                        State::Configuration,
                        &format!("invalid keep-alive: {err}"),
                    );
                }
                Flow::Continue
            }
            // Benign configuration packets we accept and ignore for now.
            configuration::serverbound::CUSTOM_PAYLOAD
            | configuration::serverbound::COOKIE_RESPONSE
            | configuration::serverbound::PONG
            | configuration::serverbound::RESOURCE_PACK_RESPONSE
            | configuration::serverbound::CUSTOM_REPORT_DETAILS
            | configuration::serverbound::SERVER_LINKS => Flow::Continue,
            _ => self.disconnect_for_state(
                State::Configuration,
                &format!("unexpected packet 0x{id:02x} in configuration state"),
            ),
        }
    }

    fn handle_play(&mut self, id: i32, payload: &[u8]) -> Flow {
        match id {
            play::serverbound::KEEP_ALIVE => {
                let keepalive = match play::KeepAlive::decode(payload) {
                    Ok(keepalive) => keepalive,
                    Err(err) => {
                        return self.disconnect_for_state(
                            State::Play,
                            &format!("Invalid keep-alive: {err}"),
                        );
                    }
                };
                match self.pending_keepalive {
                    Some(pending) if pending.id == keepalive.id => {
                        self.pending_keepalive = None;
                        Flow::Continue
                    }
                    Some(_) => {
                        self.disconnect_for_state(State::Play, "Invalid keep-alive response")
                    }
                    None => {
                        debug!(client_id = self.id, "ignoring unsolicited keep-alive");
                        Flow::Continue
                    }
                }
            }
            play::serverbound::CLIENT_SETTINGS => {
                match play::ClientSettings::decode(payload) {
                    Ok(info) => {
                        self.client_view_distance =
                            Some(i32::from(info.view_distance).clamp(2, 32) as u8);
                    }
                    Err(err) => {
                        return self.disconnect_for_state(
                            State::Play,
                            &format!("Invalid client settings: {err}"),
                        );
                    }
                }
                Flow::Continue
            }
            play::serverbound::CHAT_MESSAGE => {
                let chat = match play::ChatMessage::decode(payload) {
                    Ok(chat) => chat,
                    Err(err) => {
                        return self.disconnect_for_state(
                            State::Play,
                            &format!("Invalid chat message: {err}"),
                        );
                    }
                };
                if !chat.message.trim().is_empty() {
                    let username = self.username.clone().unwrap_or_else(|| "?".to_owned());
                    let uuid = self.uuid.unwrap_or_else(Uuid::nil);
                    self.push_play_event(PlayEvent::Chat {
                        client_id: self.id,
                        uuid,
                        username,
                        message: chat.message,
                    });
                }
                Flow::Continue
            }
            play::serverbound::MOVE_PLAYER_POS => {
                let mv = match play::MovePlayerPos::decode(payload) {
                    Ok(mv) => mv,
                    Err(err) => {
                        return self.disconnect_for_state(
                            State::Play,
                            &format!("Invalid move packet: {err}"),
                        );
                    }
                };
                if !(mv.x.is_finite() && mv.y.is_finite() && mv.z.is_finite()) {
                    return self.disconnect_for_state(State::Play, "Invalid player position");
                }
                let prev = self.transform;
                self.transform.x = mv.x;
                self.transform.y = mv.y;
                self.transform.z = mv.z;
                self.transform.on_ground = mv.on_ground();
                if let (Some(dx), Some(dy), Some(dz)) = (
                    play::encode_delta(mv.x - prev.x),
                    play::encode_delta(mv.y - prev.y),
                    play::encode_delta(mv.z - prev.z),
                ) {
                    if dx != 0 || dy != 0 || dz != 0 {
                        let packet = play::MoveEntityPos {
                            entity_id: self.entity_id,
                            delta_x: dx,
                            delta_y: dy,
                            delta_z: dz,
                            on_ground: self.transform.on_ground,
                        }
                        .encode();
                        self.push_play_event(PlayEvent::PlayerMoved {
                            client_id: self.id,
                            entity_id: self.entity_id,
                            packet,
                            chunk_x: (mv.x.floor() as i32).div_euclid(16),
                            chunk_z: (mv.z.floor() as i32).div_euclid(16),
                        });
                    }
                }
                Flow::Continue
            }
            play::serverbound::MOVE_PLAYER_POS_ROT => {
                let mv = match play::MovePlayerPosRot::decode(payload) {
                    Ok(mv) => mv,
                    Err(err) => {
                        return self.disconnect_for_state(
                            State::Play,
                            &format!("Invalid move/rot packet: {err}"),
                        );
                    }
                };
                if !(mv.x.is_finite()
                    && mv.y.is_finite()
                    && mv.z.is_finite()
                    && mv.yaw.is_finite()
                    && mv.pitch.is_finite())
                {
                    return self.disconnect_for_state(State::Play, "Invalid player position");
                }
                let prev = self.transform;
                self.transform = PlayerTransform {
                    x: mv.x,
                    y: mv.y,
                    z: mv.z,
                    yaw: mv.yaw,
                    pitch: mv.pitch,
                    on_ground: mv.on_ground(),
                };
                if let (Some(dx), Some(dy), Some(dz)) = (
                    play::encode_delta(mv.x - prev.x),
                    play::encode_delta(mv.y - prev.y),
                    play::encode_delta(mv.z - prev.z),
                ) {
                    let packet = play::MoveEntityPosRot {
                        entity_id: self.entity_id,
                        delta_x: dx,
                        delta_y: dy,
                        delta_z: dz,
                        yaw: play::angle_to_byte(mv.yaw),
                        pitch: play::angle_to_byte(mv.pitch),
                        on_ground: self.transform.on_ground,
                    }
                    .encode();
                    self.push_play_event(PlayEvent::PlayerMoved {
                        client_id: self.id,
                        entity_id: self.entity_id,
                        packet,
                        chunk_x: (mv.x.floor() as i32).div_euclid(16),
                        chunk_z: (mv.z.floor() as i32).div_euclid(16),
                    });
                }
                Flow::Continue
            }
            play::serverbound::MOVE_PLAYER_ROT => {
                let mv = match play::MovePlayerRot::decode(payload) {
                    Ok(mv) => mv,
                    Err(err) => {
                        return self.disconnect_for_state(
                            State::Play,
                            &format!("Invalid rotation packet: {err}"),
                        );
                    }
                };
                if !(mv.yaw.is_finite() && mv.pitch.is_finite()) {
                    return self.disconnect_for_state(State::Play, "Invalid player rotation");
                }
                self.transform.yaw = mv.yaw;
                self.transform.pitch = mv.pitch;
                self.transform.on_ground = mv.on_ground();
                let packet = play::MoveEntityRot {
                    entity_id: self.entity_id,
                    yaw: play::angle_to_byte(mv.yaw),
                    pitch: play::angle_to_byte(mv.pitch),
                    on_ground: self.transform.on_ground,
                }
                .encode();
                self.push_play_event(PlayEvent::PlayerMoved {
                    client_id: self.id,
                    entity_id: self.entity_id,
                    packet,
                    chunk_x: (self.transform.x.floor() as i32).div_euclid(16),
                    chunk_z: (self.transform.z.floor() as i32).div_euclid(16),
                });
                Flow::Continue
            }
            play::serverbound::BLOCK_DIG => {
                let action = match play::PlayerAction::decode(payload) {
                    Ok(action) => action,
                    Err(err) => {
                        return self.disconnect_for_state(
                            State::Play,
                            &format!("Invalid player action: {err}"),
                        );
                    }
                };
                if action.status == play::ACTION_FINISH_DIGGING {
                    let uuid = self.uuid.unwrap_or_else(Uuid::nil);
                    self.push_play_event(PlayEvent::BlockBroken {
                        client_id: self.id,
                        uuid,
                        x: action.location.x,
                        y: action.location.y,
                        z: action.location.z,
                    });
                }
                Flow::Continue
            }
            play::serverbound::BLOCK_PLACE => {
                let place = match play::UseItemOn::decode(payload) {
                    Ok(place) => place,
                    Err(err) => {
                        return self.disconnect_for_state(
                            State::Play,
                            &format!("Invalid block placement: {err}"),
                        );
                    }
                };
                if !(place.cursor_x.is_finite()
                    && place.cursor_y.is_finite()
                    && place.cursor_z.is_finite())
                {
                    return self.disconnect_for_state(State::Play, "Invalid block cursor");
                }
                if let Some(target) = place.location.offset_face(place.face) {
                    self.push_play_event(PlayEvent::BlockPlaced {
                        client_id: self.id,
                        x: target.x,
                        y: target.y,
                        z: target.z,
                        block_state: crate::world::DEFAULT_PLACED_BLOCK_STATE,
                    });
                }
                Flow::Continue
            }
            _ => {
                debug!(
                    client_id = self.id,
                    player = self.username.as_deref().unwrap_or("?"),
                    packet_id = id,
                    "ignoring unhandled play packet"
                );
                Flow::Continue
            }
        }
    }

    /// Poll the off-thread Mojang authentication result, if still pending.
    #[cfg(feature = "online-mode")]
    fn poll_auth(&mut self, config: &ServerConfig, now: Instant) -> Option<Flow> {
        let outcome = {
            let receiver = self.auth_result.as_mut()?;
            match receiver.try_recv() {
                Ok(result) => Some(result),
                Err(tokio::sync::oneshot::error::TryRecvError::Empty) => None,
                Err(tokio::sync::oneshot::error::TryRecvError::Closed) => {
                    Some(Err("authentication task cancelled".to_owned()))
                }
            }
        };
        let result = outcome?;
        self.auth_result = None;
        let profile = match result {
            Ok(profile) => profile,
            Err(reason) => {
                return Some(
                    self.disconnect_for_state(State::Login(LoginPhase::Authenticating), &reason),
                );
            }
        };

        if config.compression_threshold >= 0 {
            if let Err(flow) = self.send_set_compression(config.compression_threshold) {
                return Some(flow);
            }
        }
        let success = LoginSuccess {
            uuid: profile.uuid,
            username: profile.username.clone(),
            properties: profile.properties,
        };
        if let Err(flow) = self.send_packet(success.encode()) {
            return Some(flow);
        }
        self.username = Some(profile.username);
        self.uuid = Some(profile.uuid);
        self.state = State::Login(LoginPhase::AwaitingAck);
        self.last_activity = now;
        None
    }

    #[cfg(not(feature = "online-mode"))]
    fn poll_auth(&mut self, _config: &ServerConfig, _now: Instant) -> Option<Flow> {
        None
    }

    fn check_login_timeout(&self, config: &ServerConfig, now: Instant) -> Flow {
        if now.saturating_duration_since(self.last_activity) > config.login_timeout {
            let message = "Login timeout";
            return self.disconnect_for_state(self.state, message);
        }
        Flow::Continue
    }

    /// Per-tick timeout, authentication polling and KeepAlive scheduling.
    pub fn on_tick(&mut self, config: &ServerConfig, now: Instant) -> Flow {
        match self.state {
            State::Handshake | State::Status => {
                if now.saturating_duration_since(self.connected_at) > config.handshake_timeout {
                    return self.disconnect(None, "handshake/status timeout");
                }
                Flow::Continue
            }
            State::Login(LoginPhase::Authenticating) => {
                if let Some(flow) = self.poll_auth(config, now) {
                    return flow;
                }
                self.check_login_timeout(config, now)
            }
            State::Login(_) | State::Configuration => self.check_login_timeout(config, now),
            State::Play => {
                if let Some(pending) = self.pending_keepalive {
                    if now.saturating_duration_since(pending.sent_at) > config.keepalive_timeout {
                        return self.disconnect_for_state(State::Play, "Timed out");
                    }
                }
                if self.pending_keepalive.is_none()
                    && self.next_keepalive_at.is_some_and(|at| now >= at)
                {
                    let id = rand::random::<i64>();
                    let body = play::KeepAlive { id }.encode_clientbound();
                    if let Err(flow) = self.send_packet(body) {
                        return flow;
                    }
                    self.pending_keepalive = Some(PendingKeepAlive { id, sent_at: now });
                    self.next_keepalive_at = Some(now + config.keepalive_interval);
                }
                Flow::Continue
            }
        }
    }
}
