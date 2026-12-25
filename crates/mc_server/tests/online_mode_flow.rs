#![cfg(feature = "online-mode")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
//! End-to-end tests for Mojang online-mode authentication (`online-mode` feature).

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mc_protocol::packets::configuration::{self, FinishConfiguration};
use mc_protocol::packets::handshake::{Handshake, NextState};
use mc_protocol::packets::login::{
    EncryptionRequest, EncryptionResponse, LoginAcknowledged, LoginDisconnect, LoginStart,
    LoginSuccess, SetCompression,
};
use mc_protocol::packets::split_packet;
use mc_protocol::packets::status::StatusResponse;
use mc_protocol::{decode_frame, encode_frame, parse_frame_length, GAME_VERSION, PROTOCOL_VERSION};
use mc_server::config::ServerConfig;
use mc_server::online::{server_hash, Cfb8};
use mc_server::{RunningServer, Server};
use rsa::pkcs8::DecodePublicKey;
use rsa::{Pkcs1v15Encrypt, RsaPublicKey};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio::time::timeout;
use uuid::Uuid;

const WAIT: Duration = Duration::from_secs(3);
const PROFILE_UUID: &str = "11111111-2222-3333-4444-555555555555";
const PROFILE_ID_HEX: &str = "11111111222233334444555555555555";

struct OnlineClient {
    stream: TcpStream,
    threshold: Option<usize>,
    encryptor: Option<Cfb8>,
    decryptor: Option<Cfb8>,
}

impl OnlineClient {
    async fn connect(addr: SocketAddr) -> Self {
        Self {
            stream: TcpStream::connect(addr).await.unwrap(),
            threshold: None,
            encryptor: None,
            decryptor: None,
        }
    }

    async fn send(&mut self, body: &[u8]) {
        let mut frame = encode_frame(body, self.threshold).unwrap();
        if let Some(cipher) = self.encryptor.as_mut() {
            cipher.encrypt(&mut frame);
        }
        self.stream.write_all(&frame).await.unwrap();
    }

    async fn read_raw(&mut self) -> Option<Vec<u8>> {
        let mut prefix = Vec::with_capacity(3);
        let frame_len = loop {
            let mut byte = self.stream.read_u8().await.ok()?;
            if let Some(cipher) = self.decryptor.as_mut() {
                let mut one = [byte];
                cipher.decrypt(&mut one);
                byte = one[0];
            }
            prefix.push(byte);
            if let Some((len, _)) = parse_frame_length(&prefix).ok()? {
                break len;
            }
            if prefix.len() >= 3 {
                return None;
            }
        };
        let mut raw = vec![0u8; frame_len];
        self.stream.read_exact(&mut raw).await.ok()?;
        if let Some(cipher) = self.decryptor.as_mut() {
            cipher.decrypt(&mut raw);
        }
        Some(raw)
    }

    async fn read_packet(&mut self) -> Option<(i32, Vec<u8>)> {
        let raw = timeout(WAIT, self.read_raw()).await.ok()??;
        let body = decode_frame(raw, self.threshold).unwrap();
        let (id, payload) = split_packet(&body).unwrap();
        Some((id, payload.to_vec()))
    }

    async fn expect_eof(&mut self) {
        let result = timeout(WAIT, self.stream.read_u8()).await.unwrap();
        assert!(result.is_err(), "expected EOF, got byte {result:?}");
    }

    fn enable_encryption(&mut self, shared_secret: &[u8; 16]) {
        self.encryptor = Some(Cfb8::new(shared_secret));
        self.decryptor = Some(Cfb8::new(shared_secret));
    }
}

fn mock_has_joined_response(path: &str) -> String {
    let wants_steve = path.contains("username=Steve&");
    if wants_steve {
        let body = format!(
            "{{\"id\":\"{PROFILE_ID_HEX}\",\"name\":\"Steve\",\"properties\":[{{\"name\":\"textures\",\"value\":\"dGV4dHVyZXM=\",\"signature\":\"c2ln\"}}]}}"
        );
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    } else {
        "HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_owned()
    }
}

async fn start_mock_session_server() -> (String, Arc<Mutex<Vec<String>>>, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let captured = Arc::clone(&requests);
    let handle = tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let captured = Arc::clone(&captured);
            tokio::spawn(async move {
                let mut buffer = Vec::new();
                let mut chunk = [0u8; 1024];
                loop {
                    match stream.read(&mut chunk).await {
                        Ok(0) => return,
                        Ok(read) => {
                            buffer.extend_from_slice(&chunk[..read]);
                            if buffer.windows(4).any(|window| window == b"\r\n\r\n") {
                                break;
                            }
                            if buffer.len() > 16 * 1024 {
                                return;
                            }
                        }
                        Err(_) => return,
                    }
                }
                let request = String::from_utf8_lossy(&buffer);
                let path = request
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or("")
                    .to_owned();
                if let Ok(mut guard) = captured.lock() {
                    guard.push(path.clone());
                }
                let response = mock_has_joined_response(&path);
                let _ = stream.write_all(response.as_bytes()).await;
                let _ = stream.shutdown().await;
            });
        }
    });
    (format!("http://{addr}"), requests, handle)
}

async fn start_server(session_server: &str) -> (RunningServer, SocketAddr, std::path::PathBuf) {
    let data_dir = std::env::temp_dir().join(format!("hybridmc-online-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).unwrap();
    let config = ServerConfig {
        bind_addr: "127.0.0.1:0".parse().unwrap(),
        motd: "HybridMC-RS Online Test".into(),
        data_dir: data_dir.clone(),
        online_mode: true,
        session_server_url: session_server.to_owned(),
        analysis_enabled: false,
        ..Default::default()
    };
    let server = Server::new(config).bind().await.unwrap();
    let addr = server.local_addr();
    (server, addr, data_dir)
}

async fn send_handshake_and_login_start(client: &mut OnlineClient, username: &str) {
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
}

async fn respond_with_valid_encryption(
    client: &mut OnlineClient,
    request: &EncryptionRequest,
) -> [u8; 16] {
    let public_key = RsaPublicKey::from_public_key_der(&request.public_key).unwrap();
    let shared_secret: [u8; 16] = rand::random();
    let mut rng = rand::thread_rng();
    let response = EncryptionResponse {
        shared_secret: public_key
            .encrypt(&mut rng, Pkcs1v15Encrypt, &shared_secret)
            .unwrap(),
        verify_token: public_key
            .encrypt(&mut rng, Pkcs1v15Encrypt, &request.verify_token)
            .unwrap(),
    };
    client.send(&response.encode()).await;
    client.enable_encryption(&shared_secret);
    shared_secret
}

async fn complete_configuration(client: &mut OnlineClient) {
    client.send(&LoginAcknowledged.encode()).await;
    loop {
        let (id, payload) = client.read_packet().await.unwrap();
        match id {
            configuration::clientbound::SELECT_KNOWN_PACKS => {
                let offer = configuration::SelectKnownPacks::decode(&payload).unwrap();
                assert!(offer.contains_core());
                client
                    .send(&configuration::SelectKnownPacks::core().encode_serverbound())
                    .await;
            }
            configuration::clientbound::FEATURE_FLAGS => {
                configuration::FeatureFlags::decode(&payload).unwrap();
            }
            configuration::clientbound::CUSTOM_PAYLOAD => {
                configuration::CustomPayload::decode(&payload).unwrap();
            }
            configuration::clientbound::REGISTRY_DATA => {
                configuration::RegistryData::decode(&payload).unwrap();
            }
            configuration::clientbound::TAGS => {
                configuration::UpdateTags::decode(&payload).unwrap();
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

#[tokio::test]
async fn online_login_authenticates_and_enables_encryption() {
    let (session_url, requests, mock_task) = start_mock_session_server().await;
    let (server, addr, data_dir) = start_server(&session_url).await;

    let mut client = OnlineClient::connect(addr).await;
    send_handshake_and_login_start(&mut client, "Steve").await;

    let (id, payload) = client.read_packet().await.unwrap();
    assert_eq!(id, EncryptionRequest::ID);
    let request = EncryptionRequest::decode(&payload).unwrap();
    assert_eq!(request.server_id, "");
    assert!(request.should_authenticate);
    assert_eq!(request.verify_token.len(), 4);
    assert!(request.public_key.len() <= 512);

    let shared_secret = respond_with_valid_encryption(&mut client, &request).await;

    // Encryption is active before Set Compression and Login Success.
    let (id, payload) = client.read_packet().await.unwrap();
    assert_eq!(id, SetCompression::ID);
    let compression = SetCompression::decode(&payload).unwrap();
    assert_eq!(compression.threshold, 256);
    client.threshold = Some(compression.threshold as usize);

    let (id, payload) = client.read_packet().await.unwrap();
    assert_eq!(id, LoginSuccess::ID);
    let success = LoginSuccess::decode(&payload).unwrap();
    assert_eq!(success.uuid, Uuid::parse_str(PROFILE_UUID).unwrap());
    assert_eq!(success.username, "Steve");
    assert_eq!(success.properties.len(), 1);
    assert_eq!(success.properties[0].name, "textures");
    assert_eq!(success.properties[0].value, "dGV4dHVyZXM=");
    assert_eq!(success.properties[0].signature.as_deref(), Some("c2ln"));

    // The server hash in the hasJoined query matches Minecraft's algorithm.
    let expected_hash = server_hash("", &shared_secret, &request.public_key);
    let captured = requests.lock().unwrap().clone();
    assert_eq!(captured.len(), 1);
    assert!(
        captured[0].contains(&format!("username=Steve&serverId={expected_hash}")),
        "unexpected hasJoined request path: {}",
        captured[0]
    );

    complete_configuration(&mut client).await;
    tokio::time::sleep(Duration::from_millis(80)).await;

    // Player is in Play state and visible to status pings.
    let mut pinger = OnlineClient::connect(addr).await;
    pinger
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
    pinger
        .send(&mc_protocol::packets::status::StatusRequest.encode())
        .await;
    let (id, payload) = pinger.read_packet().await.unwrap();
    assert_eq!(id, StatusResponse::ID);
    let json: serde_json::Value =
        serde_json::from_str(&StatusResponse::decode(&payload).unwrap().json).unwrap();
    assert_eq!(json["version"]["name"], GAME_VERSION);
    assert_eq!(json["players"]["online"], 1);

    drop(client);
    drop(pinger);
    server.shutdown().await.unwrap();
    mock_task.abort();
    let _ = std::fs::remove_dir_all(&data_dir);
}

#[tokio::test]
async fn online_login_rejects_wrong_verify_token() {
    let (session_url, requests, mock_task) = start_mock_session_server().await;
    let (server, addr, data_dir) = start_server(&session_url).await;

    let mut client = OnlineClient::connect(addr).await;
    send_handshake_and_login_start(&mut client, "Steve").await;
    let (id, payload) = client.read_packet().await.unwrap();
    assert_eq!(id, EncryptionRequest::ID);
    let request = EncryptionRequest::decode(&payload).unwrap();
    let public_key = RsaPublicKey::from_public_key_der(&request.public_key).unwrap();
    let shared_secret: [u8; 16] = rand::random();
    let mut rng = rand::thread_rng();
    let response = EncryptionResponse {
        shared_secret: public_key
            .encrypt(&mut rng, Pkcs1v15Encrypt, &shared_secret)
            .unwrap(),
        verify_token: public_key
            .encrypt(&mut rng, Pkcs1v15Encrypt, b"nope")
            .unwrap(),
    };
    client.send(&response.encode()).await;

    // Decryption failed, so encryption is never enabled and the disconnect is
    // sent in plaintext.
    let (id, payload) = client.read_packet().await.unwrap();
    assert_eq!(id, LoginDisconnect::ID);
    let disconnect = LoginDisconnect::decode(&payload).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&disconnect.reason_json).unwrap();
    let text = parsed["text"].as_str().unwrap();
    assert!(
        text.contains("Encryption failed"),
        "unexpected disconnect: {text}"
    );
    client.expect_eof().await;
    assert!(requests.lock().unwrap().is_empty());

    server.shutdown().await.unwrap();
    mock_task.abort();
    let _ = std::fs::remove_dir_all(&data_dir);
}

#[tokio::test]
async fn online_login_rejects_unverified_profile_with_encrypted_disconnect() {
    let (session_url, requests, mock_task) = start_mock_session_server().await;
    let (server, addr, data_dir) = start_server(&session_url).await;

    let mut client = OnlineClient::connect(addr).await;
    send_handshake_and_login_start(&mut client, "Reject").await;
    let (id, payload) = client.read_packet().await.unwrap();
    assert_eq!(id, EncryptionRequest::ID);
    let request = EncryptionRequest::decode(&payload).unwrap();
    let _ = respond_with_valid_encryption(&mut client, &request).await;

    // Encryption was established before Mojang verification, so the failure
    // disconnect is encrypted (and no compression was negotiated).
    let (id, payload) = client.read_packet().await.unwrap();
    assert_eq!(id, LoginDisconnect::ID);
    let disconnect = LoginDisconnect::decode(&payload).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&disconnect.reason_json).unwrap();
    assert_eq!(parsed["text"], "Failed to verify username!");
    client.expect_eof().await;

    let captured = requests.lock().unwrap().clone();
    assert_eq!(captured.len(), 1);
    assert!(captured[0].contains("username=Reject&"));

    server.shutdown().await.unwrap();
    mock_task.abort();
    let _ = std::fs::remove_dir_all(&data_dir);
}
