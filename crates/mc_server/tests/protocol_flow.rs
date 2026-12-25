#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
//! End-to-end tests for Milestone 1: status ping, offline login, keep-alive,
//! timeouts, bounded queues and malformed-input resilience.

use std::net::SocketAddr;
use std::time::Duration;

use mc_protocol::packets::configuration::{self, FinishConfiguration};
use mc_protocol::packets::handshake::{Handshake, NextState};
use mc_protocol::packets::login::{
    LoginAcknowledged, LoginDisconnect, LoginStart, LoginSuccess, SetCompression,
};
use mc_protocol::packets::play;
use mc_protocol::packets::split_packet;
use mc_protocol::packets::status::{PingRequest, PongResponse, StatusRequest, StatusResponse};
use mc_protocol::{decode_frame, encode_frame, parse_frame_length, PROTOCOL_VERSION};
use mc_server::config::ResourcePackConfig;
use mc_server::identity::offline_uuid;
use mc_server::{RunningServer, Server, ServerConfig};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;
use uuid::Uuid;

const WAIT: Duration = Duration::from_secs(2);

struct TestClient {
    stream: TcpStream,
    threshold: Option<usize>,
}

impl TestClient {
    async fn connect(addr: SocketAddr) -> Self {
        let stream = TcpStream::connect(addr).await.unwrap();
        Self {
            stream,
            threshold: None,
        }
    }

    async fn send(&mut self, body: &[u8]) {
        let frame = encode_frame(body, self.threshold).unwrap();
        self.stream.write_all(&frame).await.unwrap();
    }

    async fn send_raw(&mut self, bytes: &[u8]) {
        self.stream.write_all(bytes).await.unwrap();
    }

    async fn read_raw(&mut self) -> Option<Vec<u8>> {
        let mut prefix = Vec::with_capacity(3);
        let frame_len = loop {
            match self.stream.read_u8().await {
                Ok(byte) => {
                    prefix.push(byte);
                    if let Some((len, _)) = parse_frame_length(&prefix).ok()? {
                        break len;
                    }
                    if prefix.len() >= 3 {
                        return None;
                    }
                }
                Err(_) => return None,
            }
        };
        let mut raw = vec![0u8; frame_len];
        self.stream.read_exact(&mut raw).await.ok()?;
        Some(raw)
    }

    /// Read, decode (with client-side compression state) and split a packet.
    async fn read_packet(&mut self) -> Option<(i32, Vec<u8>)> {
        let raw = self.read_raw().await?;
        let body = decode_frame(raw, self.threshold).unwrap();
        let (id, payload) = split_packet(&body).unwrap();
        Some((id, payload.to_vec()))
    }

    /// Read the next play packet, skipping background chunk streaming traffic.
    async fn read_play_packet_skipping_chunks(&mut self) -> Option<(i32, Vec<u8>)> {
        loop {
            let (id, payload) = self.read_packet().await?;
            if matches!(
                id,
                play::clientbound::CHUNK_BATCH_START
                    | play::clientbound::MAP_CHUNK
                    | play::clientbound::CHUNK_BATCH_FINISHED
                    | play::clientbound::UPDATE_LIGHT
                    | play::clientbound::UPDATE_VIEW_POSITION
                    | play::clientbound::UPDATE_VIEW_DISTANCE
                    | play::clientbound::UNLOAD_CHUNK
            ) {
                continue;
            }
            return Some((id, payload));
        }
    }

    async fn expect_eof(&mut self) {
        let result = timeout(WAIT, self.stream.read_u8()).await.unwrap();
        assert!(result.is_err(), "expected EOF, got byte {result:?}");
    }

    async fn status(&mut self, protocol: i32, intent: NextState) -> Option<(i32, Vec<u8>)> {
        self.send(
            &Handshake {
                protocol_version: protocol,
                server_address: "localhost".into(),
                server_port: 25565,
                next_state: intent,
            }
            .encode(),
        )
        .await;
        if intent == NextState::Status {
            self.send(&StatusRequest.encode()).await;
        }
        self.read_packet().await
    }
}

async fn start_server(configure: impl FnOnce(&mut ServerConfig)) -> (RunningServer, SocketAddr) {
    let mut config = ServerConfig {
        bind_addr: "127.0.0.1:0".parse().unwrap(),
        motd: "HybridMC-RS Test".into(),
        ..Default::default()
    };
    configure(&mut config);
    let server = Server::new(config).bind().await.unwrap();
    let addr = server.local_addr();
    (server, addr)
}

/// Drive the vanilla configuration exchange: answer `select_known_packs`,
/// consume registry data / feature flags / brand / tags, and acknowledge
/// `finish_configuration`.
async fn complete_configuration(client: &mut TestClient) {
    loop {
        let (id, payload) = timeout(WAIT, client.read_packet()).await.unwrap().unwrap();
        match id {
            configuration::clientbound::SELECT_KNOWN_PACKS => {
                let offer = configuration::SelectKnownPacks::decode(&payload).unwrap();
                assert!(offer.contains_core());
                client
                    .send(&configuration::SelectKnownPacks::core().encode_serverbound())
                    .await;
            }
            configuration::clientbound::FEATURE_FLAGS => {
                let flags = configuration::FeatureFlags::decode(&payload).unwrap();
                assert_eq!(flags.features, vec!["minecraft:vanilla".to_owned()]);
            }
            configuration::clientbound::CUSTOM_PAYLOAD => {
                let brand = configuration::CustomPayload::decode(&payload).unwrap();
                assert_eq!(brand.channel, "minecraft:brand");
                assert!(!brand.data.is_empty());
            }
            configuration::clientbound::REGISTRY_DATA => {
                configuration::RegistryData::decode(&payload).unwrap();
            }
            configuration::clientbound::TAGS => {
                configuration::UpdateTags::decode(&payload).unwrap();
            }
            configuration::clientbound::ADD_RESOURCE_PACK => {
                configuration::ResourcePackPush::decode(&payload).unwrap();
            }
            configuration::clientbound::KEEP_ALIVE => {
                let keep_alive = configuration::KeepAlive::decode(&payload).unwrap();
                client
                    .send(&configuration::KeepAlive { id: keep_alive.id }.encode())
                    .await;
            }
            configuration::clientbound::FINISH_CONFIGURATION => {
                FinishConfiguration::decode(&payload).unwrap();
                client.send(&FinishConfiguration.encode()).await;
                break;
            }
            other => panic!("unexpected configuration packet 0x{other:02x}"),
        }
    }
}

/// Captured join sequence details for assertions about spawn/view setup.
struct JoinInfo {
    spawn: play::SpawnPosition,
    position: play::PlayerPosition,
    view_chunk: (i32, i32),
    first_chunk: Option<(i32, i32)>,
}

/// Drain the play-state join sequence: static state packets and view center,
/// the initial 3x3 chunk batch, then the deferred spawn position and teleport.
async fn drain_join_sequence(client: &mut TestClient) -> JoinInfo {
    let mut saw_login = false;
    let mut chunks = 0usize;
    let mut batch_finished = false;
    let mut view_chunk = None;
    let mut first_chunk = None;
    loop {
        let (id, payload) = timeout(WAIT, client.read_packet()).await.unwrap().unwrap();
        match id {
            play::clientbound::LOGIN => {
                assert!(!batch_finished, "login must arrive before chunks");
                play::Login::decode(&payload).unwrap();
                assert!(!saw_login, "duplicate login packet");
                saw_login = true;
            }
            play::clientbound::DIFFICULTY => {
                play::Difficulty::decode(&payload).unwrap();
            }
            play::clientbound::ABILITIES => {
                play::PlayerAbilities::decode(&payload).unwrap();
            }
            play::clientbound::UPDATE_VIEW_POSITION => {
                let update = play::UpdateViewPosition::decode(&payload).unwrap();
                view_chunk = Some((update.chunk_x, update.chunk_z));
            }
            play::clientbound::HELD_ITEM_SLOT => {
                play::HeldItemSlot::decode(&payload).unwrap();
            }
            play::clientbound::CHUNK_BATCH_START => {
                play::ChunkBatchStart::decode(&payload).unwrap();
            }
            play::clientbound::MAP_CHUNK => {
                assert!(saw_login, "chunks must arrive after login");
                let chunk = play::MapChunk::decode(&payload).unwrap();
                if first_chunk.is_none() {
                    first_chunk = Some((chunk.x, chunk.z));
                }
                chunks += 1;
            }
            play::clientbound::CHUNK_BATCH_FINISHED => {
                let finished = play::ChunkBatchFinished::decode(&payload).unwrap();
                assert_eq!(finished.batch_size as usize, chunks);
                batch_finished = true;
                break;
            }
            play::clientbound::KEEP_ALIVE => {
                let keep_alive = play::KeepAlive::decode(&payload).unwrap();
                client
                    .send(&play::KeepAlive { id: keep_alive.id }.encode_serverbound())
                    .await;
            }
            other => panic!("unexpected play join packet 0x{other:02x}"),
        }
    }
    assert!(saw_login, "join game packet missing");
    assert!(batch_finished, "initial chunk batch should finish");
    assert_eq!(chunks, 9, "initial chunk batch should contain 9 chunks");

    // Valence ordering: position/spawn are sent only after the initial chunks.
    let (id, payload) = timeout(WAIT, client.read_packet()).await.unwrap().unwrap();
    assert_eq!(id, play::clientbound::SPAWN_POSITION);
    let spawn = play::SpawnPosition::decode(&payload).unwrap();
    let (id, payload) = timeout(WAIT, client.read_packet()).await.unwrap().unwrap();
    assert_eq!(id, play::clientbound::PLAYER_POSITION);
    let position = play::PlayerPosition::decode(&payload).unwrap();
    JoinInfo {
        spawn,
        position,
        view_chunk: view_chunk.expect("update_view_position missing"),
        first_chunk,
    }
}

async fn login_to_play(client: &mut TestClient, username: &str) -> JoinInfo {
    client
        .send(
            &Handshake {
                protocol_version: PROTOCOL_VERSION,
                server_address: "localhost".into(),
                server_port: 25565,
                next_state: NextState::Login,
            }
            .encode(),
        )
        .await;
    client
        .send(
            &LoginStart {
                username: username.into(),
                uuid: Uuid::nil(),
            }
            .encode(),
        )
        .await;

    // Set Compression is sent before compression is enabled (uncompressed framing).
    let raw = timeout(WAIT, client.read_raw()).await.unwrap().unwrap();
    let body = decode_frame(raw, None).unwrap();
    let (id, payload) = split_packet(&body).unwrap();
    assert_eq!(id, SetCompression::ID);
    let sc = SetCompression::decode(payload).unwrap();
    assert_eq!(sc.threshold, 256);
    client.threshold = Some(sc.threshold as usize);

    // Login Success uses compressed framing (data_length = 0 for small bodies).
    let (id, payload) = timeout(WAIT, client.read_packet()).await.unwrap().unwrap();
    assert_eq!(id, LoginSuccess::ID);
    let success = LoginSuccess::decode(&payload).unwrap();
    assert_eq!(success.username, username);
    assert_eq!(success.uuid, offline_uuid(username));
    assert!(success.properties.is_empty());

    client.send(&LoginAcknowledged.encode()).await;
    complete_configuration(client).await;
    drain_join_sequence(client).await
}

#[tokio::test]
async fn status_request_and_ping_round_trip() {
    let (server, addr) = start_server(|_| {}).await;

    let mut client = TestClient::connect(addr).await;
    let (id, payload) = client
        .status(PROTOCOL_VERSION, NextState::Status)
        .await
        .unwrap();
    assert_eq!(id, StatusResponse::ID);
    assert_eq!(id, StatusRequest::ID);
    let response = StatusResponse::decode(&payload).unwrap();
    let json: serde_json::Value = serde_json::from_str(&response.json).unwrap();
    assert_eq!(json["version"]["protocol"], PROTOCOL_VERSION);
    assert_eq!(json["version"]["name"], "1.21.4");
    assert_eq!(json["players"]["max"], 60);
    assert_eq!(json["players"]["online"], 0);
    assert_eq!(json["description"]["text"], "HybridMC-RS Test");

    let time = 0x0102_0304_0506_0708_i64;
    client.send(&PingRequest { time }.encode()).await;
    let (id, payload) = timeout(WAIT, client.read_packet()).await.unwrap().unwrap();
    assert_eq!(id, PongResponse::ID);
    assert_eq!(PongResponse::decode(&payload).unwrap().time, time);

    drop(client);
    server.shutdown().await.unwrap();
}

#[tokio::test]
async fn offline_login_reaches_play_and_answers_keepalive() {
    let (server, addr) = start_server(|cfg| {
        cfg.keepalive_interval = Duration::from_millis(80);
        cfg.keepalive_timeout = Duration::from_secs(2);
    })
    .await;

    let mut client = TestClient::connect(addr).await;
    login_to_play(&mut client, "Steve").await;

    // First KeepAlive arrives after the configured interval.
    let (id, payload) = timeout(WAIT, client.read_play_packet_skipping_chunks())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(id, play::clientbound::KEEP_ALIVE);
    let keepalive = play::KeepAlive::decode(&payload).unwrap();

    // While the player is online, status ping reports 1 player.
    let mut pinger = TestClient::connect(addr).await;
    let (id, payload) = pinger
        .status(PROTOCOL_VERSION, NextState::Status)
        .await
        .unwrap();
    assert_eq!(id, StatusResponse::ID);
    let json: serde_json::Value =
        serde_json::from_str(&StatusResponse::decode(&payload).unwrap().json).unwrap();
    assert_eq!(json["players"]["online"], 1);

    // Answer the keep-alive and receive the next one.
    client
        .send(&play::KeepAlive { id: keepalive.id }.encode_serverbound())
        .await;
    let (id, payload) = timeout(WAIT, client.read_play_packet_skipping_chunks())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(id, play::clientbound::KEEP_ALIVE);
    let next = play::KeepAlive::decode(&payload).unwrap();
    client.send(&next.encode_serverbound()).await;
    drop(pinger);
    drop(client);
    server.shutdown().await.unwrap();
}

#[tokio::test]
async fn keepalive_timeout_disconnects_player() {
    let (server, addr) = start_server(|cfg| {
        cfg.keepalive_interval = Duration::from_millis(50);
        cfg.keepalive_timeout = Duration::from_millis(120);
    })
    .await;

    let mut client = TestClient::connect(addr).await;
    login_to_play(&mut client, "Alex").await;

    let (id, _payload) = timeout(WAIT, client.read_play_packet_skipping_chunks())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(id, play::clientbound::KEEP_ALIVE);

    // Deliberately ignore the KeepAlive: expect a play Disconnect("Timed out") then EOF.
    let (id, payload) = timeout(WAIT, client.read_play_packet_skipping_chunks())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(id, play::clientbound::DISCONNECT);
    let disconnect = play::Disconnect::decode(&payload).unwrap();
    assert_eq!(disconnect.message, "Timed out");
    client.expect_eof().await;

    // Server remains healthy and online count returns to zero.
    let mut pinger = TestClient::connect(addr).await;
    let (_, payload) = pinger
        .status(PROTOCOL_VERSION, NextState::Status)
        .await
        .unwrap();
    let json: serde_json::Value =
        serde_json::from_str(&StatusResponse::decode(&payload).unwrap().json).unwrap();
    assert_eq!(json["players"]["online"], 0);
    drop(client);
    drop(pinger);
    server.shutdown().await.unwrap();
}

#[tokio::test]
async fn login_timeout_disconnects_idle_client() {
    let (server, addr) = start_server(|cfg| {
        cfg.login_timeout = Duration::from_millis(100);
    })
    .await;

    let mut client = TestClient::connect(addr).await;
    client
        .send(
            &Handshake {
                protocol_version: PROTOCOL_VERSION,
                server_address: "localhost".into(),
                server_port: 25565,
                next_state: NextState::Login,
            }
            .encode(),
        )
        .await;
    // Never send Login Start.
    let (id, payload) = timeout(WAIT, client.read_play_packet_skipping_chunks())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(id, LoginDisconnect::ID);
    let disconnect = LoginDisconnect::decode(&payload).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&disconnect.reason_json).unwrap();
    assert_eq!(parsed["text"], "Login timeout");
    client.expect_eof().await;
    server.shutdown().await.unwrap();
}

#[tokio::test]
async fn incompatible_protocol_version_is_rejected() {
    let (server, addr) = start_server(|_| {}).await;
    let mut client = TestClient::connect(addr).await;
    let (id, payload) = client.status(767, NextState::Login).await.unwrap();
    assert_eq!(id, LoginDisconnect::ID);
    let disconnect = LoginDisconnect::decode(&payload).unwrap();
    assert!(disconnect.reason_json.contains("Incompatible client"));
    client.expect_eof().await;
    server.shutdown().await.unwrap();
}

#[tokio::test]
async fn invalid_username_is_rejected() {
    let (server, addr) = start_server(|_| {}).await;
    let mut client = TestClient::connect(addr).await;
    client
        .send(
            &Handshake {
                protocol_version: PROTOCOL_VERSION,
                server_address: "localhost".into(),
                server_port: 25565,
                next_state: NextState::Login,
            }
            .encode(),
        )
        .await;
    client
        .send(
            &LoginStart {
                username: "bad name".into(),
                uuid: Uuid::nil(),
            }
            .encode(),
        )
        .await;
    let (id, payload) = timeout(WAIT, client.read_play_packet_skipping_chunks())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(id, LoginDisconnect::ID);
    let disconnect = LoginDisconnect::decode(&payload).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&disconnect.reason_json).unwrap();
    assert_eq!(parsed["text"], "Invalid username");
    client.expect_eof().await;
    server.shutdown().await.unwrap();
}

#[tokio::test]
async fn malformed_and_oversized_frames_close_only_that_connection() {
    let (server, addr) = start_server(|_| {}).await;

    // 1. Frame length wider than 3 bytes (the only way to request > 2 MiB) is
    //    rejected from the prefix alone, before any payload allocation.
    let mut oversized = TestClient::connect(addr).await;
    oversized.send_raw(&[0x81, 0x80, 0x80, 0x01]).await;
    oversized.expect_eof().await;

    // 2. Truncated frame payload followed by EOF.
    let mut truncated = TestClient::connect(addr).await;
    truncated.send_raw(&[10, 0x00, 0x01]).await;
    truncated.stream.shutdown().await.unwrap();
    truncated.expect_eof().await;

    // 3. Well-framed packet with a malformed VarInt packet id.
    let mut bad_varint = TestClient::connect(addr).await;
    bad_varint
        .send(&[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01])
        .await;
    bad_varint.expect_eof().await;

    // 4. Packet valid in framing but unexpected in the current state.
    let mut unexpected = TestClient::connect(addr).await;
    unexpected
        .send(
            &Handshake {
                protocol_version: PROTOCOL_VERSION,
                server_address: "localhost".into(),
                server_port: 25565,
                next_state: NextState::Status,
            }
            .encode(),
        )
        .await;
    unexpected.send(&[0x7f]).await;
    unexpected.expect_eof().await;

    // The server did not panic and still serves a normal status ping.
    let mut healthy = TestClient::connect(addr).await;
    let (id, payload) = healthy
        .status(PROTOCOL_VERSION, NextState::Status)
        .await
        .unwrap();
    assert_eq!(id, StatusResponse::ID);
    assert!(StatusResponse::decode(&payload).is_ok());

    drop((oversized, truncated, bad_varint, unexpected, healthy));
    server.shutdown().await.unwrap();
}

#[tokio::test]
async fn bounded_outbound_queue_drops_slow_consumer() {
    // Large MOTD => each status response is ~20 KB. A client that pipelines
    // hundreds of requests but never reads must be dropped once its 256-slot
    // outbound queue fills, without unbounded memory growth or blocking ticks.
    let (server, addr) = start_server(|cfg| {
        cfg.motd = "M".repeat(20_000);
    })
    .await;

    let mut client = TestClient::connect(addr).await;
    client
        .send(
            &Handshake {
                protocol_version: PROTOCOL_VERSION,
                server_address: "localhost".into(),
                server_port: 25565,
                next_state: NextState::Status,
            }
            .encode(),
        )
        .await;
    let request = StatusRequest.encode();
    for _ in 0..600 {
        client.send(&request).await;
    }

    // Give the tick loop time to process requests while the client is not reading.
    tokio::time::sleep(Duration::from_millis(500)).await;

    // Drain whatever was produced until the server closes the connection.
    let mut received = 0usize;
    let drain = async {
        while let Some(raw) = client.read_raw().await {
            let body = decode_frame(raw, None).unwrap();
            let (id, _) = split_packet(&body).unwrap();
            assert_eq!(id, StatusResponse::ID);
            received += 1;
        }
    };
    timeout(Duration::from_secs(5), drain).await.unwrap();
    assert!(
        received < 600,
        "slow consumer should have been dropped before all 600 responses"
    );

    // New connections still work after the slow consumer is removed.
    let mut healthy = TestClient::connect(addr).await;
    let (id, _) = healthy
        .status(PROTOCOL_VERSION, NextState::Status)
        .await
        .unwrap();
    assert_eq!(id, StatusResponse::ID);

    drop((client, healthy));
    server.shutdown().await.unwrap();
}

#[tokio::test]
async fn multiple_players_are_counted_and_removed_on_disconnect() {
    let (server, addr) = start_server(|_| {}).await;

    let mut players = Vec::new();
    for name in ["One", "Two", "Three"] {
        let mut client = TestClient::connect(addr).await;
        login_to_play(&mut client, name).await;
        players.push(client);
    }
    // Let the tick loop process the final Finish Configuration packets.
    tokio::time::sleep(Duration::from_millis(80)).await;

    let mut pinger = TestClient::connect(addr).await;
    let (_, payload) = pinger
        .status(PROTOCOL_VERSION, NextState::Status)
        .await
        .unwrap();
    let json: serde_json::Value =
        serde_json::from_str(&StatusResponse::decode(&payload).unwrap().json).unwrap();
    assert_eq!(json["players"]["online"], 3);

    // Drop one player and poll status until the tick loop notices the EOF.
    let dropped = players.pop();
    drop(dropped);
    let mut online = 3;
    for _ in 0..40 {
        tokio::time::sleep(Duration::from_millis(25)).await;
        let mut probe = TestClient::connect(addr).await;
        let (_, payload) = probe
            .status(PROTOCOL_VERSION, NextState::Status)
            .await
            .unwrap();
        let json: serde_json::Value =
            serde_json::from_str(&StatusResponse::decode(&payload).unwrap().json).unwrap();
        online = json["players"]["online"].as_u64().unwrap();
        if online == 2 {
            break;
        }
    }
    assert_eq!(online, 2);

    drop(players);
    drop(pinger);
    server.shutdown().await.unwrap();
}

#[tokio::test]
async fn connection_limit_rejects_excess_connections() {
    let (server, addr) = start_server(|cfg| {
        cfg.max_players = 1;
        cfg.max_connections = 1;
    })
    .await;

    let _first = TestClient::connect(addr).await;
    // Let the accept loop register the first connection.
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut second = TestClient::connect(addr).await;
    // The server drops the excess connection immediately: no response, then EOF.
    second.send(&StatusRequest.encode()).await;
    second.expect_eof().await;

    server.shutdown().await.unwrap();
}

#[tokio::test]
async fn analysis_report_is_written_and_reflects_traffic_and_ticks() {
    let data_dir = std::env::temp_dir().join(format!("hybridmc-analysis-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).unwrap();
    let (server, addr) = start_server(|cfg| {
        cfg.data_dir = data_dir.clone();
        cfg.analysis_enabled = true;
        cfg.analysis_interval = Duration::from_millis(100);
    })
    .await;

    let mut client = TestClient::connect(addr).await;
    client
        .send(
            &Handshake {
                protocol_version: PROTOCOL_VERSION,
                server_address: "localhost".into(),
                server_port: 25565,
                next_state: NextState::Status,
            }
            .encode(),
        )
        .await;
    client.send(&StatusRequest.encode()).await;
    let (id, _) = timeout(WAIT, client.read_play_packet_skipping_chunks())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(id, StatusResponse::ID);

    let report_path = data_dir.join("analysis").join("latest.json");
    let mut parsed: Option<serde_json::Value> = None;
    for _ in 0..80 {
        if let Ok(text) = std::fs::read_to_string(&report_path) {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
                let ticks = value["ticks"]["total_ticks"].as_u64().unwrap_or(0);
                let packets_in = value["traffic"]["packets_in_total"].as_u64().unwrap_or(0);
                if ticks > 0 && packets_in >= 2 {
                    parsed = Some(value);
                    break;
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let report = parsed.expect("analysis report was not written in time");
    assert_eq!(report["schema_version"], 1);
    assert_eq!(report["health"], "healthy");
    assert!(report["uptime_secs"].as_f64().unwrap() > 0.0);
    assert_eq!(report["report_interval_secs"].as_f64(), Some(0.1));
    assert!(report["ticks"]["total_ticks"].as_u64().unwrap() >= 1);
    assert!(report["ticks"]["window_samples"].as_u64().unwrap() >= 1);
    assert!(report["ticks"]["observed_rate_hz"].as_f64().unwrap() > 0.0);
    assert!(report["ticks"]["mspt_mean"].as_f64().unwrap() >= 0.0);
    assert!(
        report["traffic"]["connections_accepted_total"]
            .as_u64()
            .unwrap()
            >= 1
    );
    assert!(report["traffic"]["packets_in_total"].as_u64().unwrap() >= 2);
    assert!(report["traffic"]["packets_out_total"].as_u64().unwrap() >= 1);
    assert!(report["traffic"]["bytes_in_total"].as_u64().unwrap() > 0);
    assert!(report["traffic"]["bytes_out_total"].as_u64().unwrap() > 0);
    assert!(report["memory"]["rss_bytes"].as_u64().is_some());
    assert!(report["memory"]["peak_rss_bytes"].as_u64().is_some());

    drop(client);
    server.shutdown().await.unwrap();
    let _ = std::fs::remove_dir_all(&data_dir);
}

#[tokio::test]
async fn analysis_disabled_writes_no_report() {
    let data_dir = std::env::temp_dir().join(format!("hybridmc-no-analysis-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).unwrap();
    let (server, addr) = start_server(|cfg| {
        cfg.data_dir = data_dir.clone();
        cfg.analysis_enabled = false;
        cfg.analysis_interval = Duration::from_millis(50);
    })
    .await;

    let mut client = TestClient::connect(addr).await;
    let (id, _) = client
        .status(PROTOCOL_VERSION, NextState::Status)
        .await
        .unwrap();
    assert_eq!(id, StatusResponse::ID);
    tokio::time::sleep(Duration::from_millis(200)).await;

    drop(client);
    server.shutdown().await.unwrap();
    assert!(!data_dir.join("analysis").exists());
    let _ = std::fs::remove_dir_all(&data_dir);
}

#[tokio::test]
async fn resource_pack_push_is_sent_before_finish_configuration() {
    let pack = ResourcePackConfig {
        url: "https://example.com/pack.zip".into(),
        sha1: "a".repeat(40),
        required: true,
        prompt: Some("Install the pack".into()),
    };
    let (server, addr) = start_server(|cfg| {
        cfg.resource_pack = Some(pack.clone());
    })
    .await;

    let mut client = TestClient::connect(addr).await;
    client
        .send(
            &Handshake {
                protocol_version: PROTOCOL_VERSION,
                server_address: "localhost".into(),
                server_port: 25565,
                next_state: NextState::Login,
            }
            .encode(),
        )
        .await;
    client
        .send(
            &LoginStart {
                username: "Packer".into(),
                uuid: Uuid::nil(),
            }
            .encode(),
        )
        .await;
    let raw = timeout(WAIT, client.read_raw()).await.unwrap().unwrap();
    let body = decode_frame(raw, None).unwrap();
    let (id, payload) = split_packet(&body).unwrap();
    assert_eq!(id, SetCompression::ID);
    let sc = SetCompression::decode(payload).unwrap();
    client.threshold = Some(sc.threshold as usize);

    let (id, payload) = timeout(WAIT, client.read_play_packet_skipping_chunks())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(id, LoginSuccess::ID);
    LoginSuccess::decode(&payload).unwrap();
    client.send(&LoginAcknowledged.encode()).await;

    let (id, payload) = timeout(WAIT, client.read_play_packet_skipping_chunks())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        id,
        mc_protocol::packets::configuration::clientbound::ADD_RESOURCE_PACK
    );
    let push = mc_protocol::packets::configuration::ResourcePackPush::decode(&payload).unwrap();
    assert_ne!(push.uuid, Uuid::nil());
    assert_eq!(push.url, pack.url);
    assert_eq!(push.hash, pack.sha1);
    assert!(push.required);
    assert_eq!(push.prompt.as_deref(), Some("Install the pack"));

    // The resource pack is pushed before config negotiation begins.
    complete_configuration(&mut client).await;

    drop(client);
    server.shutdown().await.unwrap();
}

#[tokio::test]
async fn standby_hibernation_lowers_tick_rate_and_wakes_on_login() {
    let data_dir = std::env::temp_dir().join(format!("hybridmc-standby-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).unwrap();
    let (server, addr) = start_server(|cfg| {
        cfg.data_dir = data_dir.clone();
        cfg.standby_idle = Duration::from_millis(120);
        cfg.analysis_enabled = true;
        cfg.analysis_interval = Duration::from_millis(100);
    })
    .await;
    let report_path = data_dir.join("analysis").join("latest.json");

    async fn ticks(report_path: &std::path::Path) -> u64 {
        for _ in 0..50 {
            if let Ok(text) = std::fs::read_to_string(report_path) {
                if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
                    if let Some(total) = value["ticks"]["total_ticks"].as_u64() {
                        return total;
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("analysis report was not readable");
    }

    // Let the server enter standby (zero players for > 120 ms).
    tokio::time::sleep(Duration::from_millis(500)).await;
    let before = ticks(&report_path).await;
    tokio::time::sleep(Duration::from_millis(1_200)).await;
    let after = ticks(&report_path).await;
    let delta = after.saturating_sub(before);
    assert!(
        delta <= 4,
        "hibernating server should tick at ~1 TPS, observed {delta} ticks in 1.2 s"
    );

    // A new login wakes the loop immediately and completes the full flow.
    let mut client = TestClient::connect(addr).await;
    timeout(WAIT, login_to_play(&mut client, "Waker"))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(80)).await;

    drop(client);
    server.shutdown().await.unwrap();
    let _ = std::fs::remove_dir_all(&data_dir);
}

#[tokio::test]
async fn entity_block_and_chat_sync_broadcasts_to_players() {
    let (server, addr) = start_server(|_| {}).await;
    let mut alice = TestClient::connect(addr).await;
    let mut bob = TestClient::connect(addr).await;
    timeout(WAIT, login_to_play(&mut alice, "Alice"))
        .await
        .unwrap();
    timeout(WAIT, login_to_play(&mut bob, "Bob")).await.unwrap();

    // 1. Movement delta broadcast (Alice -> Bob).
    alice
        .send(
            &play::MovePlayerPosRot {
                x: 1.0,
                y: 64.0,
                z: -0.5,
                yaw: 90.0,
                pitch: 0.0,
                flags: play::MOVE_FLAG_ON_GROUND,
            }
            .encode(),
        )
        .await;
    let (id, payload) = timeout(WAIT, bob.read_play_packet_skipping_chunks())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(id, play::clientbound::MOVE_ENTITY_POS_ROT);
    let moved = play::MoveEntityPosRot::decode(&payload).unwrap();
    assert_eq!(moved.delta_x, 2048);
    assert_eq!(moved.delta_y, 0);
    assert_eq!(moved.delta_z, -4096);
    assert!(moved.on_ground);

    // 2. Block break broadcast (Alice -> both Alice and Bob).
    alice
        .send(
            &play::PlayerAction {
                status: play::ACTION_FINISH_DIGGING,
                location: play::BlockPos { x: 2, y: 63, z: 3 },
                face: 1,
                sequence: 1,
            }
            .encode(),
        )
        .await;
    for client in [&mut alice, &mut bob] {
        let (id, payload) = timeout(WAIT, client.read_play_packet_skipping_chunks())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(id, play::clientbound::BLOCK_UPDATE);
        let update = play::BlockUpdate::decode(&payload).unwrap();
        assert_eq!(update.location, play::BlockPos { x: 2, y: 63, z: 3 });
        assert_eq!(update.block_state, 0);
    }

    // 3. Block place broadcast (Bob -> both Alice and Bob).
    bob.send(
        &play::UseItemOn {
            hand: 0,
            location: play::BlockPos { x: 2, y: 63, z: 3 },
            face: 1,
            cursor_x: 0.5,
            cursor_y: 1.0,
            cursor_z: 0.5,
            inside_block: false,
            world_border_hit: false,
            sequence: 2,
        }
        .encode(),
    )
    .await;
    for client in [&mut alice, &mut bob] {
        let (id, payload) = timeout(WAIT, client.read_play_packet_skipping_chunks())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(id, play::clientbound::BLOCK_UPDATE);
        let update = play::BlockUpdate::decode(&payload).unwrap();
        assert_eq!(update.location, play::BlockPos { x: 2, y: 64, z: 3 });
        assert_eq!(update.block_state, 1);
    }

    // 4. Global chat broadcast (Alice -> both Alice and Bob).
    let mut w = mc_protocol::Writer::new();
    w.varint(play::serverbound::CHAT_MESSAGE);
    w.string("hello world");
    alice.send(w.as_slice()).await;
    for client in [&mut alice, &mut bob] {
        let (id, payload) = timeout(WAIT, client.read_play_packet_skipping_chunks())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(id, play::clientbound::SYSTEM_CHAT);
        let chat = play::SystemChat::decode(&payload).unwrap();
        assert_eq!(chat.message, "<Alice> hello world");
        assert!(!chat.overlay);
    }

    drop(alice);
    drop(bob);
    server.shutdown().await.unwrap();
}

fn chunk_circle(center: (i32, i32), radius: i32) -> std::collections::HashSet<(i32, i32)> {
    let mut positions = std::collections::HashSet::new();
    for dz in -radius..=radius {
        for dx in -radius..=radius {
            if dx * dx + dz * dz <= radius * radius {
                positions.insert((center.0 + dx, center.1 + dz));
            }
        }
    }
    positions
}

#[tokio::test]
async fn chunk_view_streams_unloads_and_tracks_view_distance_changes() {
    let (server, addr) = start_server(|cfg| {
        cfg.view_distance = 10;
    })
    .await;
    let mut client = TestClient::connect(addr).await;
    login_to_play(&mut client, "Viewer").await;

    // Initial 3x3 batch is already in `seen`; streaming fills the circular
    // radius-4 view (clamped from server view distance 10) in batches.
    let expected = chunk_circle((0, 0), 4);
    assert_eq!(expected.len(), 49);
    let mut seen: std::collections::HashSet<(i32, i32)> = (-1..=1)
        .flat_map(|dz| (-1..=1).map(move |dx| (dx, dz)))
        .collect();
    while seen.len() < expected.len() {
        let (id, payload) = timeout(WAIT, client.read_packet()).await.unwrap().unwrap();
        match id {
            play::clientbound::MAP_CHUNK => {
                let chunk = play::MapChunk::decode(&payload).unwrap();
                assert!(
                    expected.contains(&(chunk.x, chunk.z)),
                    "streamed chunk ({}, {}) outside view",
                    chunk.x,
                    chunk.z
                );
                seen.insert((chunk.x, chunk.z));
            }
            play::clientbound::CHUNK_BATCH_START | play::clientbound::CHUNK_BATCH_FINISHED => {}
            play::clientbound::KEEP_ALIVE => {
                let keep_alive = play::KeepAlive::decode(&payload).unwrap();
                client
                    .send(&play::KeepAlive { id: keep_alive.id }.encode_serverbound())
                    .await;
            }
            other => panic!("unexpected packet 0x{other:02x} while streaming chunks"),
        }
    }
    assert_eq!(seen, expected);

    // Play-state client settings shrink the view distance to 2: the server
    // announces the new distance and unloads every chunk outside the circle.
    client
        .send(
            &play::ClientSettings {
                locale: "en_us".into(),
                view_distance: 2,
                chat_flags: 0,
                chat_colors: true,
                skin_parts: 0x7f,
                main_hand: 1,
                enable_text_filtering: false,
                enable_server_listing: true,
                particle_status: 0,
            }
            .encode(),
        )
        .await;
    let shrunk = chunk_circle((0, 0), 2);
    assert_eq!(shrunk.len(), 13);
    let leaving: std::collections::HashSet<(i32, i32)> =
        expected.difference(&shrunk).copied().collect();
    let mut unloaded = std::collections::HashSet::new();
    let mut saw_distance = false;
    while !(saw_distance && unloaded.len() == leaving.len()) {
        let (id, payload) = timeout(WAIT, client.read_packet()).await.unwrap().unwrap();
        match id {
            play::clientbound::UPDATE_VIEW_DISTANCE => {
                assert_eq!(
                    play::UpdateViewDistance::decode(&payload)
                        .unwrap()
                        .view_distance,
                    2
                );
                saw_distance = true;
            }
            play::clientbound::UNLOAD_CHUNK => {
                let chunk = play::UnloadChunk::decode(&payload).unwrap();
                let pos = (chunk.chunk_x, chunk.chunk_z);
                assert!(
                    leaving.contains(&pos),
                    "unloaded {pos:?} which is still visible"
                );
                unloaded.insert(pos);
            }
            play::clientbound::KEEP_ALIVE => {
                let keep_alive = play::KeepAlive::decode(&payload).unwrap();
                client
                    .send(&play::KeepAlive { id: keep_alive.id }.encode_serverbound())
                    .await;
            }
            play::clientbound::CHUNK_BATCH_START
            | play::clientbound::CHUNK_BATCH_FINISHED
            | play::clientbound::MAP_CHUNK => {}
            other => panic!("unexpected packet 0x{other:02x} after view distance change"),
        }
    }
    assert_eq!(unloaded, leaving);

    // Moving 16 chunks east changes the view center: `update_view_position`
    // is sent, the old chunks are unloaded, and only the new circle streams.
    client
        .send(
            &play::MovePlayerPos {
                x: 16.0 * 16.0 + 8.0,
                y: 64.0,
                z: 8.0,
                flags: play::MOVE_FLAG_ON_GROUND,
            }
            .encode(),
        )
        .await;
    let next = chunk_circle((16, 0), 2);
    assert!(shrunk.is_disjoint(&next));
    let mut saw_view_position = false;
    let mut unloaded = std::collections::HashSet::new();
    let mut loaded = std::collections::HashSet::new();
    while !(saw_view_position && unloaded.len() == shrunk.len() && loaded.len() == next.len()) {
        let (id, payload) = timeout(WAIT, client.read_packet()).await.unwrap().unwrap();
        match id {
            play::clientbound::UPDATE_VIEW_POSITION => {
                let update = play::UpdateViewPosition::decode(&payload).unwrap();
                assert_eq!((update.chunk_x, update.chunk_z), (16, 0));
                saw_view_position = true;
            }
            play::clientbound::UNLOAD_CHUNK => {
                assert!(saw_view_position, "unload must follow view position update");
                let chunk = play::UnloadChunk::decode(&payload).unwrap();
                let pos = (chunk.chunk_x, chunk.chunk_z);
                assert!(shrunk.contains(&pos), "unexpected unload {pos:?}");
                unloaded.insert(pos);
            }
            play::clientbound::MAP_CHUNK => {
                assert!(
                    saw_view_position,
                    "new chunks must follow view position update"
                );
                let chunk = play::MapChunk::decode(&payload).unwrap();
                let pos = (chunk.x, chunk.z);
                assert!(next.contains(&pos), "loaded {pos:?} outside new view");
                loaded.insert(pos);
            }
            play::clientbound::CHUNK_BATCH_START | play::clientbound::CHUNK_BATCH_FINISHED => {}
            play::clientbound::KEEP_ALIVE => {
                let keep_alive = play::KeepAlive::decode(&payload).unwrap();
                client
                    .send(&play::KeepAlive { id: keep_alive.id }.encode_serverbound())
                    .await;
            }
            other => panic!("unexpected packet 0x{other:02x} after view center change"),
        }
    }
    assert_eq!(unloaded, shrunk);
    assert_eq!(loaded, next);

    drop(client);
    server.shutdown().await.unwrap();
}

async fn send_chat_message(client: &mut TestClient, message: &str) {
    let mut w = mc_protocol::Writer::new();
    w.varint(play::serverbound::CHAT_MESSAGE);
    w.string(message);
    client.send(w.as_slice()).await;
}

#[tokio::test]
async fn anvil_level_spawn_and_region_chunks_drive_join() {
    use mc_world::nbt_value::NbtWriter;
    use mc_world::{
        encode_chunk_nbt, local_index, ChunkCompression, ChunkData, ChunkPos, PalettedContainer,
        RegionFile,
    };

    let data_dir = std::env::temp_dir().join(format!("hybridmc-anvil-flow-{}", Uuid::new_v4()));
    let world_dir = data_dir.join("world");
    std::fs::create_dir_all(world_dir.join("region")).unwrap();

    // Custom spawn point in level.dat (gzip-compressed named-root NBT).
    let mut w = NbtWriter::new();
    w.begin_named_compound("");
    w.begin_compound("Data");
    w.int("SpawnX", 100);
    w.int("SpawnY", 72);
    w.int("SpawnZ", -40);
    w.end_compound();
    w.end_compound();
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(&mut gz, &w.into_bytes()).unwrap();
    std::fs::write(world_dir.join("level.dat"), gz.finish().unwrap()).unwrap();

    // Existing Anvil chunk at the spawn chunk (6, -3) region r.0.-1.mca.
    let pos = ChunkPos { x: 6, z: -3 };
    let mut section = PalettedContainer::uniform(0);
    let local = local_index(2, 8, 3).unwrap(); // block (98, 72, -45), section y=4
    section.set(local, 2997).unwrap(); // oak_stairs[facing=east,...]
    let nbt = encode_chunk_nbt(pos, &[(4, section)]);
    let region = RegionFile::for_region(&world_dir, 0, -1);
    region
        .write_chunk(
            pos.x,
            pos.z,
            ChunkData {
                compression: ChunkCompression::Zlib,
                nbt,
            },
        )
        .await
        .unwrap();

    let (server, addr) = start_server(|cfg| {
        cfg.data_dir = data_dir.clone();
    })
    .await;
    let mut client = TestClient::connect(addr).await;
    let join = timeout(WAIT, login_to_play(&mut client, "Anvil"))
        .await
        .unwrap();

    assert_eq!(
        join.spawn.location,
        play::BlockPos {
            x: 100,
            y: 72,
            z: -40
        }
    );
    assert_eq!(join.position.x, 100.5);
    assert_eq!(join.position.y, 72.0);
    assert_eq!(join.position.z, -39.5);
    assert_eq!(join.view_chunk, (6, -3));
    assert_eq!(join.first_chunk, Some((6, -3)));

    drop(client);
    server.shutdown().await.unwrap();
    let _ = std::fs::remove_dir_all(&data_dir);
}

#[tokio::test]
async fn datapack_function_properties_and_reload_work_in_play() {
    let data_dir = std::env::temp_dir().join(format!("hybridmc-datapack-flow-{}", Uuid::new_v4()));
    let world_dir = data_dir.join("world");
    let pack = world_dir.join("datapacks/demo");
    std::fs::create_dir_all(pack.join("data/demo/function")).unwrap();
    std::fs::write(pack.join("pack.mcmeta"), r#"{"pack":{"pack_format":61}}"#).unwrap();
    std::fs::write(
        pack.join("data/demo/function/place.mcfunction"),
        "say placed from function\nsetblock 2 65 3 minecraft:oak_stairs[facing=east,half=top,shape=outer_right,waterlogged=true]\n",
    )
    .unwrap();

    let (server, addr) = start_server(|cfg| {
        cfg.data_dir = data_dir.clone();
    })
    .await;
    let mut client = TestClient::connect(addr).await;
    timeout(WAIT, login_to_play(&mut client, "Builder"))
        .await
        .unwrap();

    // A function with a property-qualified setblock resolves the full state id.
    send_chat_message(&mut client, "/function demo:place").await;
    let (id, payload) = timeout(WAIT, client.read_play_packet_skipping_chunks())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(id, play::clientbound::SYSTEM_CHAT);
    assert_eq!(
        play::SystemChat::decode(&payload).unwrap().message,
        "placed from function"
    );
    let (id, payload) = timeout(WAIT, client.read_play_packet_skipping_chunks())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(id, play::clientbound::BLOCK_UPDATE);
    let update = play::BlockUpdate::decode(&payload).unwrap();
    assert_eq!(update.location, play::BlockPos { x: 2, y: 65, z: 3 });
    assert_eq!(update.block_state, 2997);

    // A pack added while the server is running is invisible until `/reload`.
    let late = world_dir.join("datapacks/late");
    std::fs::create_dir_all(late.join("data/late/function")).unwrap();
    std::fs::write(late.join("pack.mcmeta"), r#"{"pack":{"pack_format":61}}"#).unwrap();
    std::fs::write(
        late.join("data/late/function/hello.mcfunction"),
        "say late loaded\n",
    )
    .unwrap();

    send_chat_message(&mut client, "/function late:hello").await;
    let (id, payload) = timeout(WAIT, client.read_play_packet_skipping_chunks())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(id, play::clientbound::SYSTEM_CHAT);
    assert_eq!(
        play::SystemChat::decode(&payload).unwrap().message,
        "Unknown function: late:hello"
    );

    send_chat_message(&mut client, "/reload").await;
    let mut saw_reloading = false;
    let mut saw_tags = false;
    loop {
        let (id, payload) = timeout(WAIT, client.read_play_packet_skipping_chunks())
            .await
            .unwrap()
            .unwrap();
        match id {
            play::clientbound::SYSTEM_CHAT => {
                let message = play::SystemChat::decode(&payload).unwrap().message;
                if message == "Reloading datapacks..." {
                    saw_reloading = true;
                } else if message.starts_with("Reloaded ") {
                    assert_eq!(message, "Reloaded 2 datapack(s), 2 function(s)");
                    break;
                }
            }
            play::clientbound::TAGS => {
                assert!(saw_reloading, "tags must follow the reload acknowledgement");
                configuration::UpdateTags::decode(&payload).unwrap();
                saw_tags = true;
            }
            other => panic!("unexpected packet 0x{other:02x} during reload"),
        }
    }
    assert!(saw_reloading && saw_tags);

    // The newly loaded pack is now reachable.
    send_chat_message(&mut client, "/function late:hello").await;
    let (id, payload) = timeout(WAIT, client.read_play_packet_skipping_chunks())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(id, play::clientbound::SYSTEM_CHAT);
    assert_eq!(
        play::SystemChat::decode(&payload).unwrap().message,
        "late loaded"
    );

    drop(client);
    server.shutdown().await.unwrap();
    let _ = std::fs::remove_dir_all(&data_dir);
}
