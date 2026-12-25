//! Built-in bounded HTTP server for a local resource pack.
//!
//! The server runs as a separate Tokio task on its own listening port so
//! serving a resource pack zip never touches the 20 TPS tick loop. Concurrency
//! and request/response lifetimes are strictly bounded:
//!
//! * at most [`RESOURCE_PACK_CONCURRENCY_LIMIT`] connections are handled at
//!   once (a semaphore gates `accept`),
//! * request heads are capped at [`MAX_REQUEST_HEAD_BYTES`] and read with a
//!   timeout,
//! * every response is `Connection: close` and streamed in fixed-size chunks
//!   with a write timeout,
//! * only `GET`/`HEAD` for the exact `/resourcepacks/<file>` route is served.

use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{watch, OwnedSemaphorePermit, Semaphore};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::timeout;
use tracing::{debug, warn};

use crate::content::ResolvedResourcePack;
use crate::error::ServerError;

/// Maximum simultaneous resource pack HTTP connections.
pub const RESOURCE_PACK_CONCURRENCY_LIMIT: usize = 16;
/// Maximum size of an HTTP request head (request line + headers).
pub const MAX_REQUEST_HEAD_BYTES: usize = 8 * 1024;
/// Maximum time allowed to read one request head.
pub const REQUEST_HEAD_TIMEOUT: Duration = Duration::from_secs(10);
/// Maximum time allowed to write a complete response.
pub const RESPONSE_WRITE_TIMEOUT: Duration = Duration::from_secs(30);
/// Grace period for the accept loop and in-flight handlers during shutdown.
pub const SHUTDOWN_GRACE: Duration = Duration::from_secs(2);
/// Streaming buffer size for file chunks (stack-free fixed allocation).
const STREAM_BUFFER_BYTES: usize = 64 * 1024;
/// Accept error backoff to avoid a hot loop on descriptor exhaustion.
const ACCEPT_ERROR_BACKOFF: Duration = Duration::from_millis(50);

/// Route prefix exposed by the resource pack HTTP server.
pub const RESOURCE_PACK_ROUTE_PREFIX: &str = "/resourcepacks/";

/// Running bounded resource-pack HTTP server.
#[derive(Debug)]
pub struct ResourceHttpServer {
    local_addr: SocketAddr,
    shutdown_tx: watch::Sender<bool>,
    task: Option<JoinHandle<()>>,
}

impl ResourceHttpServer {
    /// Bind `bind_addr` (port `0` picks an ephemeral port) and start serving
    /// `pack` at `/resourcepacks/<file_name>`.
    pub async fn bind(
        bind_addr: SocketAddr,
        pack: ResolvedResourcePack,
    ) -> Result<Self, ServerError> {
        let listener = TcpListener::bind(bind_addr).await?;
        let local_addr = listener.local_addr()?;
        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        let task = tokio::spawn(serve_loop(listener, pack, shutdown_rx));
        Ok(Self {
            local_addr,
            shutdown_tx,
            task: Some(task),
        })
    }

    /// Actual bound address (useful when binding port `0`).
    #[must_use]
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Signal the accept loop to stop and wait up to [`SHUTDOWN_GRACE`] for it
    /// and in-flight handlers to finish.
    pub async fn shutdown(mut self) {
        let _ = self.shutdown_tx.send(true);
        if let Some(mut task) = self.task.take() {
            tokio::select! {
                _ = &mut task => {}
                _ = tokio::time::sleep(SHUTDOWN_GRACE) => {
                    task.abort();
                    let _ = task.await;
                }
            }
        }
    }
}

impl Drop for ResourceHttpServer {
    fn drop(&mut self) {
        let _ = self.shutdown_tx.send(true);
    }
}

async fn serve_loop(
    listener: TcpListener,
    pack: ResolvedResourcePack,
    mut shutdown: watch::Receiver<bool>,
) {
    let semaphore = Arc::new(Semaphore::new(RESOURCE_PACK_CONCURRENCY_LIMIT));
    let mut handlers: JoinSet<()> = JoinSet::new();
    loop {
        tokio::select! {
            biased;
            _ = shutdown.changed() => break,
            Some(_) = handlers.join_next(), if !handlers.is_empty() => {}
            permit = Arc::clone(&semaphore).acquire_owned() => {
                let Ok(permit) = permit else { break; };
                let accepted = tokio::select! {
                    biased;
                    _ = shutdown.changed() => break,
                    result = listener.accept() => result,
                };
                match accepted {
                    Ok((stream, peer)) => {
                        debug!(%peer, "resource pack HTTP connection");
                        let pack = pack.clone();
                        handlers.spawn(async move {
                            handle_connection(stream, pack, permit).await;
                        });
                    }
                    Err(err) => {
                        warn!(error = %err, "resource pack HTTP accept failed");
                        tokio::time::sleep(ACCEPT_ERROR_BACKOFF).await;
                    }
                }
            }
        }
    }
    handlers.abort_all();
    while handlers.join_next().await.is_some() {}
}

async fn handle_connection(
    mut stream: TcpStream,
    pack: ResolvedResourcePack,
    _permit: OwnedSemaphorePermit,
) {
    let head = match timeout(REQUEST_HEAD_TIMEOUT, read_request_head(&mut stream)).await {
        Ok(Ok(Some(head))) => head,
        Ok(Ok(None)) => return,
        Ok(Err(err)) => {
            debug!(error = %err, "resource pack HTTP request read failed");
            return;
        }
        Err(_) => {
            let _ = timeout(
                RESPONSE_WRITE_TIMEOUT,
                write_simple_response(&mut stream, "408 Request Timeout", "", "timeout\n", false),
            )
            .await;
            return;
        }
    };

    let response = classify_request(&head, &pack.file_name);
    let result = match response {
        RequestOutcome::BadRequest => {
            timeout(
                RESPONSE_WRITE_TIMEOUT,
                write_simple_response(&mut stream, "400 Bad Request", "", "bad request\n", false),
            )
            .await
        }
        RequestOutcome::MethodNotAllowed => {
            timeout(
                RESPONSE_WRITE_TIMEOUT,
                write_simple_response(
                    &mut stream,
                    "405 Method Not Allowed",
                    "Allow: GET, HEAD\r\n",
                    "method not allowed\n",
                    response_is_head(&head),
                ),
            )
            .await
        }
        RequestOutcome::NotFound => {
            timeout(
                RESPONSE_WRITE_TIMEOUT,
                write_simple_response(
                    &mut stream,
                    "404 Not Found",
                    "",
                    "not found\n",
                    response_is_head(&head),
                ),
            )
            .await
        }
        RequestOutcome::Serve { head_only } => {
            timeout(
                RESPONSE_WRITE_TIMEOUT,
                serve_pack(&mut stream, &pack, head_only),
            )
            .await
        }
    };
    if let Err(err) = result {
        debug!(error = %err, "resource pack HTTP write timed out");
    }
}

/// Read until the end of the HTTP request head, returning `None` on a clean
/// EOF before any bytes arrived.
async fn read_request_head(stream: &mut TcpStream) -> io::Result<Option<Vec<u8>>> {
    let mut buffer = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    loop {
        if contains_head_terminator(&buffer) {
            return Ok(Some(buffer));
        }
        if buffer.len() >= MAX_REQUEST_HEAD_BYTES {
            return Ok(Some(buffer));
        }
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            return if buffer.is_empty() {
                Ok(None)
            } else {
                Ok(Some(buffer))
            };
        }
        let take = read.min(MAX_REQUEST_HEAD_BYTES.saturating_sub(buffer.len()));
        if let Some(bytes) = chunk.get(..take) {
            buffer.extend_from_slice(bytes);
        }
        if take < read {
            return Ok(Some(buffer));
        }
    }
}

fn contains_head_terminator(buffer: &[u8]) -> bool {
    buffer.windows(4).any(|window| window == b"\r\n\r\n")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RequestOutcome {
    Serve { head_only: bool },
    BadRequest,
    MethodNotAllowed,
    NotFound,
}

/// Parse the request line and decide whether to serve the requested pack.
fn classify_request(head: &[u8], expected_file_name: &str) -> RequestOutcome {
    let Ok(text) = std::str::from_utf8(head) else {
        return RequestOutcome::BadRequest;
    };
    let Some(head_only_text) = text.split("\r\n\r\n").next() else {
        return RequestOutcome::BadRequest;
    };
    let Some(request_line) = head_only_text.lines().next() else {
        return RequestOutcome::BadRequest;
    };
    let mut parts = request_line.split_whitespace();
    let (Some(method), Some(target), Some(version), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return RequestOutcome::BadRequest;
    };
    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return RequestOutcome::BadRequest;
    }
    let head_only = match method {
        "GET" => false,
        "HEAD" => true,
        _ => return RequestOutcome::MethodNotAllowed,
    };
    let expected = format!("{RESOURCE_PACK_ROUTE_PREFIX}{expected_file_name}");
    if target == expected {
        RequestOutcome::Serve { head_only }
    } else {
        RequestOutcome::NotFound
    }
}

fn response_is_head(head: &[u8]) -> bool {
    std::str::from_utf8(head)
        .ok()
        .and_then(|text| text.lines().next())
        .and_then(|line| line.split_whitespace().next())
        .is_some_and(|method| method == "HEAD")
}

async fn serve_pack(
    stream: &mut TcpStream,
    pack: &ResolvedResourcePack,
    head_only: bool,
) -> io::Result<()> {
    let mut file = match tokio::fs::File::open(&pack.canonical_path).await {
        Ok(file) => file,
        Err(err) => {
            warn!(error = %err, path = %pack.canonical_path.display(), "resource pack disappeared while serving");
            write_simple_response(stream, "404 Not Found", "", "not found\n", head_only).await?;
            return Ok(());
        }
    };
    let headers = format!(
        "HTTP/1.1 200 OK\r\n\
         Content-Type: application/zip\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\
         Cache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\n\
         \r\n",
        pack.bytes
    );
    stream.write_all(headers.as_bytes()).await?;
    if head_only {
        stream.shutdown().await?;
        return Ok(());
    }
    let mut buffer = vec![0u8; STREAM_BUFFER_BYTES];
    let mut sent: u64 = 0;
    loop {
        let read = file.read(&mut buffer).await?;
        if read == 0 {
            break;
        }
        let Some(chunk) = buffer.get(..read) else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "resource pack read buffer overflow",
            ));
        };
        stream.write_all(chunk).await?;
        sent = sent.saturating_add(u64::try_from(read).unwrap_or(0));
    }
    if sent != pack.bytes {
        warn!(
            expected = pack.bytes,
            sent, "resource pack size changed while serving"
        );
    }
    stream.shutdown().await?;
    Ok(())
}

async fn write_simple_response(
    stream: &mut TcpStream,
    status: &str,
    extra_headers: &str,
    body: &str,
    head_only: bool,
) -> io::Result<()> {
    let headers = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\
         X-Content-Type-Options: nosniff\r\n\
         {extra_headers}\r\n",
        body.len()
    );
    stream.write_all(headers.as_bytes()).await?;
    if !head_only {
        stream.write_all(body.as_bytes()).await?;
    }
    stream.shutdown().await?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn request(method: &str, target: &str) -> Vec<u8> {
        format!("{method} {target} HTTP/1.1\r\nHost: localhost\r\n\r\n").into_bytes()
    }

    #[test]
    fn classifies_get_head_and_rejects_other_requests() {
        assert_eq!(
            classify_request(&request("GET", "/resourcepacks/Test.zip"), "Test.zip"),
            RequestOutcome::Serve { head_only: false }
        );
        assert_eq!(
            classify_request(&request("HEAD", "/resourcepacks/Test.zip"), "Test.zip"),
            RequestOutcome::Serve { head_only: true }
        );
        assert_eq!(
            classify_request(&request("POST", "/resourcepacks/Test.zip"), "Test.zip"),
            RequestOutcome::MethodNotAllowed
        );
        assert_eq!(
            classify_request(&request("GET", "/resourcepacks/Other.zip"), "Test.zip"),
            RequestOutcome::NotFound
        );
        assert_eq!(
            classify_request(
                &request("GET", "/resourcepacks/../resourcepacks/Test.zip"),
                "Test.zip"
            ),
            RequestOutcome::NotFound
        );
        assert_eq!(
            classify_request(&request("GET", "/resourcepacks/Test.zip?x=1"), "Test.zip"),
            RequestOutcome::NotFound
        );
        assert_eq!(
            classify_request(&request("GET", "/resourcepacks/Test.zip"), "Test.zip"),
            RequestOutcome::Serve { head_only: false }
        );
        assert_eq!(
            classify_request(b"GET /resourcepacks/Test.zip HTTP/2.0\r\n\r\n", "Test.zip"),
            RequestOutcome::BadRequest
        );
        assert_eq!(
            classify_request(b"garbage", "Test.zip"),
            RequestOutcome::BadRequest
        );
        assert_eq!(
            classify_request(
                b"GET /resourcepacks/Test.zip HTTP/1.1 extra\r\n\r\n",
                "Test.zip"
            ),
            RequestOutcome::BadRequest
        );
    }
}
