use std::fs::{self, File};
use std::io::Write;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use mc_server::{Server, ServerConfig, ServerError};
use sha1::{Digest, Sha1};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

const PACK_META: &[u8] = br#"{"pack":{"pack_format":15,"description":"http test"}}"#;

fn temp_data(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hybridmc-http-{label}-{}", Uuid::new_v4()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_pack(path: &Path) -> Vec<u8> {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = File::create(path).unwrap();
    let mut writer = ZipWriter::new(file);
    let options = SimpleFileOptions::default();
    writer.start_file("pack.mcmeta", options).unwrap();
    writer.write_all(PACK_META).unwrap();
    writer
        .start_file("assets/minecraft/lang/en_us.json", options)
        .unwrap();
    writer.write_all(b"{}").unwrap();
    writer.finish().unwrap();
    fs::read(path).unwrap()
}

fn sha1_hex(bytes: &[u8]) -> String {
    let digest = Sha1::digest(bytes);
    let mut out = String::new();
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn config_for(data: &Path) -> Result<ServerConfig, ServerError> {
    let data_string = data.to_string_lossy().into_owned();
    let config_path = data.join("server.env").to_string_lossy().into_owned();
    ServerConfig::load_with_lookup(|key| match key {
        "SERVER_DATA_DIR" => Some(data_string.clone()),
        "HYBRIDMC_CONFIG_FILE" => Some(config_path.clone()),
        _ => None,
    })
}

fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

fn write_server_env(data: &Path, relative_path: &str, sha1: &str, http_port: u16) {
    let text = format!(
        "SERVER_HOST=127.0.0.1\n\
         SERVER_PORT=0\n\
         RESOURCE_PACK_PATH={relative_path}\n\
         RESOURCE_PACK_SHA1={sha1}\n\
         RESOURCE_PACK_HTTP_PORT={http_port}\n\
         RESOURCE_PACK_PUBLIC_URL=http://127.0.0.1:25566\n\
         ANALYSIS_ENABLED=false\n"
    );
    fs::write(data.join("server.env"), text).unwrap();
}

async fn http_exchange(addr: SocketAddr, request: &str) -> (String, Vec<u8>) {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut response = Vec::new();
    stream.read_to_end(&mut response).await.unwrap();
    let split = response
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .expect("response head terminator");
    let head = String::from_utf8(response[..split].to_vec()).unwrap();
    let body = response[split + 4..].to_vec();
    (head, body)
}

#[tokio::test]
async fn serves_get_head_and_rejects_other_requests() {
    let data = temp_data("serve");
    let pack_path = data.join("resourcepacks/TestPack.zip");
    let pack_bytes = write_pack(&pack_path);
    let sha1 = sha1_hex(&pack_bytes);
    let http_port = free_port();
    write_server_env(&data, "resourcepacks/TestPack.zip", &sha1, http_port);

    let config = config_for(&data).unwrap();
    assert_eq!(
        config.resource_pack.as_ref().map(|pack| pack.url.as_str()),
        Some("http://127.0.0.1:25566/resourcepacks/TestPack.zip")
    );
    let server = Server::new(config).bind().await.unwrap();
    let http_addr = server.resource_http_addr().expect("resource HTTP address");
    assert_eq!(http_addr.port(), http_port);

    let (head, body) = http_exchange(
        http_addr,
        "GET /resourcepacks/TestPack.zip HTTP/1.1\r\nHost: test\r\n\r\n",
    )
    .await;
    assert!(head.starts_with("HTTP/1.1 200 OK"), "{head}");
    assert!(head.contains("Content-Type: application/zip"));
    assert!(head.contains(&format!("Content-Length: {}", pack_bytes.len())));
    assert!(head.contains("Connection: close"));
    assert_eq!(body, pack_bytes);

    let (head, body) = http_exchange(
        http_addr,
        "HEAD /resourcepacks/TestPack.zip HTTP/1.1\r\nHost: test\r\n\r\n",
    )
    .await;
    assert!(head.starts_with("HTTP/1.1 200 OK"), "{head}");
    assert!(head.contains(&format!("Content-Length: {}", pack_bytes.len())));
    assert!(body.is_empty());

    let (head, _) = http_exchange(
        http_addr,
        "GET /resourcepacks/Other.zip HTTP/1.1\r\nHost: test\r\n\r\n",
    )
    .await;
    assert!(head.starts_with("HTTP/1.1 404 Not Found"), "{head}");

    let (head, _) = http_exchange(
        http_addr,
        "GET /resourcepacks/../resourcepacks/TestPack.zip HTTP/1.1\r\nHost: test\r\n\r\n",
    )
    .await;
    assert!(head.starts_with("HTTP/1.1 404 Not Found"), "{head}");

    let (head, _) = http_exchange(
        http_addr,
        "POST /resourcepacks/TestPack.zip HTTP/1.1\r\nHost: test\r\nContent-Length: 0\r\n\r\n",
    )
    .await;
    assert!(
        head.starts_with("HTTP/1.1 405 Method Not Allowed"),
        "{head}"
    );
    assert!(head.contains("Allow: GET, HEAD"));

    let (head, _) = http_exchange(http_addr, "garbage\r\n\r\n").await;
    assert!(head.starts_with("HTTP/1.1 400 Bad Request"), "{head}");

    server.shutdown().await.unwrap();
    let _ = fs::remove_dir_all(&data);
}

#[tokio::test]
async fn refuses_to_start_when_pack_is_missing_or_hash_mismatches() {
    let data = temp_data("bad-hash");
    let pack_path = data.join("resourcepacks/TestPack.zip");
    let pack_bytes = write_pack(&pack_path);
    let wrong_sha1 = "0".repeat(40);
    write_server_env(
        &data,
        "resourcepacks/TestPack.zip",
        &wrong_sha1,
        free_port(),
    );
    let config = config_for(&data).unwrap();
    let error = Server::new(config)
        .bind()
        .await
        .expect_err("mismatched SHA-1 must fail");
    assert!(matches!(error, ServerError::Config(_)), "{error}");
    assert!(error.to_string().contains("SHA-1 mismatch"), "{error}");

    let missing = temp_data("missing-pack");
    write_server_env(
        &missing,
        "resourcepacks/Missing.zip",
        &sha1_hex(&pack_bytes),
        free_port(),
    );
    let config = config_for(&missing).unwrap();
    let error = Server::new(config)
        .bind()
        .await
        .expect_err("missing pack must fail");
    assert!(error.to_string().contains("not readable"), "{error}");

    let _ = fs::remove_dir_all(&data);
    let _ = fs::remove_dir_all(&missing);
}
