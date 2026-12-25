//! Per-connection I/O tasks: framed reader, framed writer and bounded channels.
//!
//! Each client gets two `mpsc::channel(256)` queues:
//! * **inbound** (reader task → tick loop), and
//! * **outbound** (tick loop → writer task).
//!
//! The reader applies TCP backpressure via `send().await` when its inbound queue
//! is full. The tick loop never awaits a client: it uses `try_send` on outbound
//! queues and drops slow consumers when a queue is full.

use std::io::ErrorKind;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicUsize, Ordering};
use std::sync::Arc;

#[cfg(feature = "online-mode")]
use mc_protocol::packets::split_packet;
use mc_protocol::{
    decode_frame, encode_frame, parse_frame_length, ProtocolError, MAX_FRAME_LENGTH_BYTES,
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader, BufWriter};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::sync::mpsc;
use tracing::{debug, warn};

use crate::metrics::ServerMetrics;

/// Identifier assigned monotonically by the accept loop.
pub type ClientId = u64;

/// Capacity of every per-client channel (`TODO.md` §1.5).
pub const CHANNEL_CAPACITY: usize = 256;

/// Message from the tick loop to a client's writer task.
#[derive(Debug)]
pub enum Outbound {
    /// Complete packet body (id + payload), framed with the current compression.
    Packet(Vec<u8>),
    /// Send the uncompressed `Set Compression` packet, then enable compression
    /// (including for the reader) for every following packet.
    SetCompression { threshold: i32, body: Vec<u8> },
    /// Enable AES/CFB8 encryption for every following outbound frame.
    SetEncryption { key: [u8; 16] },
    /// Flush and half-close the connection.
    Close,
}

#[cfg(feature = "online-mode")]
pub(crate) use crate::online::Cfb8 as StreamCipher;

#[cfg(not(feature = "online-mode"))]
#[derive(Debug)]
#[allow(dead_code)]
pub(crate) struct StreamCipher;

#[cfg(not(feature = "online-mode"))]
#[allow(dead_code)]
impl StreamCipher {
    pub(crate) fn new(_key: &[u8; 16]) -> Self {
        Self
    }

    pub(crate) fn encrypt(&mut self, _data: &mut [u8]) {}

    pub(crate) fn decrypt(&mut self, _data: &mut [u8]) {}
}

/// Per-session handshake flag shared by the tick loop (writer) and reader task.
///
/// The reader intercepts login Encryption Response while `awaiting` is set so
/// the decryption stream starts at exactly the byte after that plaintext frame.
#[derive(Debug, Default)]
pub struct EncryptionGate {
    awaiting: AtomicBool,
    token: AtomicU32,
}

impl EncryptionGate {
    /// Create a gate in the plaintext state.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Record the verify token expected in the next login Encryption Response.
    pub fn expect_response(&self, token: [u8; 4]) {
        self.token
            .store(u32::from_be_bytes(token), Ordering::Release);
        self.awaiting.store(true, Ordering::Release);
    }

    /// `true` while the reader should decrypt an incoming Encryption Response.
    #[must_use]
    pub fn is_awaiting(&self) -> bool {
        self.awaiting.load(Ordering::Acquire)
    }

    /// Consume and return the expected verify token exactly once.
    #[must_use]
    pub fn take_token(&self) -> Option<[u8; 4]> {
        if self.awaiting.swap(false, Ordering::AcqRel) {
            Some(self.token.load(Ordering::Acquire).to_be_bytes())
        } else {
            None
        }
    }
}

/// Event from a client's reader task to the tick loop.
#[derive(Debug)]
pub enum InboundEvent {
    /// Decoded packet body (id + payload).
    Packet(Vec<u8>),
    /// Login Encryption Response was decrypted and verified; reader is now
    /// decrypting all following frames with `shared_secret`.
    EncryptionEstablished {
        shared_secret: [u8; 16],
        server_hash: String,
    },
    /// Login Encryption Response was invalid or failed verification.
    EncryptionRejected { reason: String },
    /// Reader ended (clean EOF, protocol error, or oversize packet).
    Closed { reason: Option<String> },
}

/// Registration message sent from the accept loop to the tick loop.
#[derive(Debug)]
pub struct NewConnection {
    pub client_id: ClientId,
    pub peer_addr: SocketAddr,
    pub outbound_tx: mpsc::Sender<Outbound>,
    pub inbound_rx: mpsc::Receiver<InboundEvent>,
    pub auth: crate::SharedAuth,
    pub encryption: Arc<EncryptionGate>,
}

/// Decrements the active-connection counter and updates metrics when a reader
/// task ends.
#[derive(Debug)]
pub struct ConnectionGuard {
    active: Arc<AtomicUsize>,
    metrics: Arc<ServerMetrics>,
}

impl ConnectionGuard {
    /// Create a guard for a newly admitted connection.
    #[must_use]
    pub fn new(active: Arc<AtomicUsize>, metrics: Arc<ServerMetrics>) -> Self {
        metrics.connection_opened();
        Self { active, metrics }
    }
}

impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        self.active.fetch_sub(1, Ordering::AcqRel);
        self.metrics.connection_closed();
    }
}

/// Read one raw frame (outer length prefix stripped) from `reader`.
///
/// Returns `Ok(None)` on a clean EOF at a frame boundary, otherwise the frame
/// payload and its wire size (prefix + payload). The length is validated by
/// [`parse_frame_length`] *before* the payload buffer is allocated.
async fn read_raw_frame<R>(
    reader: &mut R,
    mut cipher: Option<&mut StreamCipher>,
) -> Result<Option<(Vec<u8>, usize)>, ProtocolError>
where
    R: AsyncRead + Unpin,
{
    let mut prefix = [0u8; MAX_FRAME_LENGTH_BYTES];
    let mut prefix_len = 0usize;
    let frame_len = loop {
        if prefix_len >= MAX_FRAME_LENGTH_BYTES {
            return Err(ProtocolError::FrameLengthTooWide);
        }
        let mut byte = match reader.read_u8().await {
            Ok(byte) => byte,
            Err(err) if err.kind() == ErrorKind::UnexpectedEof => {
                if prefix_len == 0 {
                    return Ok(None);
                }
                return Err(ProtocolError::UnexpectedEof {
                    needed: 1,
                    remaining: 0,
                });
            }
            Err(err) => return Err(ProtocolError::Io(err)),
        };
        if let Some(cipher) = cipher.as_deref_mut() {
            let mut one = [byte];
            cipher.decrypt(&mut one);
            byte = one.first().copied().unwrap_or(byte);
        }
        if let Some(slot) = prefix.get_mut(prefix_len) {
            *slot = byte;
        }
        prefix_len = prefix_len.saturating_add(1);
        let view = prefix.get(..prefix_len).unwrap_or_default();
        if let Some((len, used)) = parse_frame_length(view)? {
            if used != prefix_len {
                return Err(ProtocolError::FrameLengthTooWide);
            }
            break len;
        }
    };

    let mut frame = vec![0u8; frame_len];
    reader.read_exact(&mut frame).await.map_err(|err| {
        if err.kind() == ErrorKind::UnexpectedEof {
            ProtocolError::UnexpectedEof {
                needed: frame_len,
                remaining: 0,
            }
        } else {
            ProtocolError::Io(err)
        }
    })?;
    if let Some(cipher) = cipher {
        cipher.decrypt(&mut frame);
    }
    let wire_len = prefix_len.saturating_add(frame_len);
    Ok(Some((frame, wire_len)))
}

/// Reader task: frames bytes, decodes compression, feeds the bounded inbound queue.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn reader_task(
    read_half: OwnedReadHalf,
    inbound_tx: mpsc::Sender<InboundEvent>,
    compression: Arc<AtomicI32>,
    client_id: ClientId,
    metrics: Arc<ServerMetrics>,
    auth: crate::SharedAuth,
    encryption: Arc<EncryptionGate>,
    _guard: ConnectionGuard,
) {
    let mut reader = BufReader::new(read_half);
    let mut decryptor: Option<StreamCipher> = None;
    loop {
        let (raw, wire_len) = match read_raw_frame(&mut reader, decryptor.as_mut()).await {
            Ok(Some(frame)) => frame,
            Ok(None) => {
                let _ = inbound_tx.send(InboundEvent::Closed { reason: None }).await;
                break;
            }
            Err(err) => {
                metrics.protocol_error();
                debug!(client_id, error = %err, "reader closing connection");
                let _ = inbound_tx
                    .send(InboundEvent::Closed {
                        reason: Some(err.to_string()),
                    })
                    .await;
                break;
            }
        };

        // Snapshot compression *after* the frame arrived: `Set Compression` may
        // have been enabled while this read was pending on the socket.
        let raw_threshold = compression.load(Ordering::Acquire);
        let threshold = if raw_threshold < 0 {
            None
        } else {
            Some(raw_threshold as usize)
        };
        match decode_frame(raw, threshold) {
            Ok(body) => {
                metrics.record_inbound(wire_len as u64);
                #[cfg(feature = "online-mode")]
                if encryption.is_awaiting() {
                    if let Ok((id, payload)) = split_packet(&body) {
                        if id == mc_protocol::packets::login::EncryptionResponse::ID {
                            let outcome =
                                decrypt_login_response(payload, &encryption, auth.as_ref());
                            match outcome {
                                Ok((verified, cipher)) => {
                                    decryptor = Some(cipher);
                                    if inbound_tx
                                        .send(InboundEvent::EncryptionEstablished {
                                            shared_secret: verified.shared_secret,
                                            server_hash: verified.server_hash,
                                        })
                                        .await
                                        .is_err()
                                    {
                                        break;
                                    }
                                    continue;
                                }
                                Err(reason) => {
                                    metrics.protocol_error();
                                    let _ = inbound_tx
                                        .send(InboundEvent::EncryptionRejected { reason })
                                        .await;
                                    break;
                                }
                            }
                        }
                    }
                }
                #[cfg(not(feature = "online-mode"))]
                let _ = (&auth, &encryption);
                if inbound_tx.send(InboundEvent::Packet(body)).await.is_err() {
                    break; // tick loop dropped this session
                }
            }
            Err(err) => {
                metrics.protocol_error();
                debug!(client_id, error = %err, "protocol error; closing connection");
                let _ = inbound_tx
                    .send(InboundEvent::Closed {
                        reason: Some(err.to_string()),
                    })
                    .await;
                break;
            }
        }
    }
}

#[cfg(feature = "online-mode")]
fn decrypt_login_response(
    payload: &[u8],
    encryption: &EncryptionGate,
    auth: Option<&Arc<crate::online::AuthContext>>,
) -> Result<(crate::online::VerifiedEncryption, StreamCipher), String> {
    let response = mc_protocol::packets::login::EncryptionResponse::decode(payload)
        .map_err(|err| format!("invalid encryption response: {err}"))?;
    let token = encryption
        .take_token()
        .ok_or_else(|| "unexpected encryption response".to_owned())?;
    let auth = auth.ok_or_else(|| "online mode is not enabled".to_owned())?;
    let verified = auth.decrypt_response(&token, &response)?;
    let cipher = StreamCipher::new(&verified.shared_secret);
    Ok((verified, cipher))
}

async fn write_encoded_frame<W>(
    writer: &mut W,
    mut frame: Vec<u8>,
    cipher: Option<&mut StreamCipher>,
    metrics: &ServerMetrics,
) -> std::io::Result<()>
where
    W: AsyncWrite + Unpin,
{
    if let Some(cipher) = cipher {
        cipher.encrypt(&mut frame);
    }
    writer.write_all(&frame).await?;
    metrics.record_outbound(frame.len() as u64);
    Ok(())
}

/// Writer task: consumes the bounded outbound queue and writes framed packets.
pub(crate) async fn writer_task(
    write_half: OwnedWriteHalf,
    mut rx: mpsc::Receiver<Outbound>,
    compression_shared: Arc<AtomicI32>,
    client_id: ClientId,
    metrics: Arc<ServerMetrics>,
) {
    let mut writer = BufWriter::new(write_half);
    let mut compression: Option<usize> = None;
    let mut encryptor: Option<StreamCipher> = None;

    'outer: loop {
        let Some(mut msg) = rx.recv().await else {
            break;
        };
        loop {
            match msg {
                Outbound::Packet(body) => match encode_frame(&body, compression) {
                    Ok(frame) => {
                        if write_encoded_frame(&mut writer, frame, encryptor.as_mut(), &metrics)
                            .await
                            .is_err()
                        {
                            break 'outer;
                        }
                    }
                    Err(err) => {
                        warn!(client_id, error = %err, "cannot encode outbound packet; closing");
                        break 'outer;
                    }
                },
                Outbound::SetCompression { threshold, body } => {
                    match encode_frame(&body, compression) {
                        Ok(frame) => {
                            if write_encoded_frame(&mut writer, frame, encryptor.as_mut(), &metrics)
                                .await
                                .is_err()
                            {
                                break 'outer;
                            }
                        }
                        Err(err) => {
                            warn!(client_id, error = %err, "cannot encode Set Compression; closing");
                            break 'outer;
                        }
                    }
                    // The Set Compression frame itself uses the previous framing;
                    // every following packet (both directions) uses the new one.
                    compression = if threshold < 0 {
                        None
                    } else {
                        Some(threshold as usize)
                    };
                    compression_shared.store(threshold, Ordering::Release);
                }
                Outbound::SetEncryption { key } => {
                    #[cfg(feature = "online-mode")]
                    {
                        encryptor = Some(StreamCipher::new(&key));
                    }
                    #[cfg(not(feature = "online-mode"))]
                    {
                        let _ = key;
                        warn!(
                            client_id,
                            "ignoring encryption command in an offline-mode build"
                        );
                        break 'outer;
                    }
                }
                Outbound::Close => {
                    let _ = writer.flush().await;
                    let _ = writer.shutdown().await;
                    return;
                }
            }

            match rx.try_recv() {
                Ok(next) => msg = next,
                Err(mpsc::error::TryRecvError::Empty) => {
                    if writer.flush().await.is_err() {
                        break 'outer;
                    }
                    break;
                }
                Err(mpsc::error::TryRecvError::Disconnected) => {
                    let _ = writer.flush().await;
                    break 'outer;
                }
            }
        }
    }

    let _ = writer.flush().await;
    let _ = writer.shutdown().await;
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use mc_protocol::encode_frame;
    use std::sync::atomic::AtomicUsize;
    use tokio::io::duplex;
    use tokio::net::TcpStream;

    #[test]
    fn channel_capacity_is_256() {
        assert_eq!(CHANNEL_CAPACITY, 256);
    }

    #[tokio::test]
    async fn read_raw_frame_handles_eof_and_partial_frames() {
        let (mut client, server) = duplex(64);
        let body = vec![0x01, 0x02, 0x03];
        let frame = encode_frame(&body, None).unwrap();
        client.write_all(&frame).await.unwrap();
        client.shutdown().await.unwrap();

        let mut reader = BufReader::new(server);
        let (raw, wire_len) = read_raw_frame(&mut reader, None).await.unwrap().unwrap();
        assert_eq!(wire_len, frame.len());
        let decoded = decode_frame(raw, None).unwrap();
        assert_eq!(decoded, body);
        assert!(read_raw_frame(&mut reader, None).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn read_raw_frame_rejects_oversize_length_before_allocation() {
        let (mut client, server) = duplex(64);
        // 2_097_153 fits in 4 VarInt bytes; first 3 bytes have continuation -> too wide.
        // Use a value representable in 3 bytes but > cap? 3-byte max is 2_097_151 < cap,
        // so an oversized frame must use 4 bytes, rejected as FrameLengthTooWide.
        let oversize = mc_protocol::MAX_PACKET_SIZE + 1;
        let mut prefix = Vec::new();
        mc_protocol::buf::write_varint(&mut prefix, oversize as i32);
        client.write_all(&prefix).await.unwrap();

        let mut reader = BufReader::new(server);
        let err = read_raw_frame(&mut reader, None).await.unwrap_err();
        assert!(matches!(err, ProtocolError::FrameLengthTooWide));
    }

    #[tokio::test]
    async fn read_raw_frame_rejects_truncated_payload() {
        let (mut client, server) = duplex(64);
        // Declare 10 bytes, send only 2, then close.
        client.write_all(&[10u8, 1, 2]).await.unwrap();
        client.shutdown().await.unwrap();
        let mut reader = BufReader::new(server);
        let err = read_raw_frame(&mut reader, None).await.unwrap_err();
        assert!(matches!(err, ProtocolError::UnexpectedEof { .. }));
    }

    #[tokio::test]
    async fn guard_decrements_active_count_on_drop() {
        let active = Arc::new(AtomicUsize::new(1));
        let metrics = Arc::new(ServerMetrics::new());
        {
            let _guard = ConnectionGuard::new(Arc::clone(&active), Arc::clone(&metrics));
            assert_eq!(active.load(Ordering::Acquire), 1);
            let snap = metrics.snapshot();
            assert_eq!(snap.connections_active, 1);
            assert_eq!(snap.connections_accepted_total, 1);
        }
        assert_eq!(active.load(Ordering::Acquire), 0);
        let snap = metrics.snapshot();
        assert_eq!(snap.connections_active, 0);
        assert_eq!(snap.connections_closed_total, 1);
    }

    #[tokio::test]
    async fn writer_applies_compression_after_set_compression() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let accept = tokio::spawn(async move { listener.accept().await.unwrap().0 });
        let client = TcpStream::connect(addr).await.unwrap();
        let server = accept.await.unwrap();
        let (read_half, write_half) = server.into_split();

        let (tx, rx) = mpsc::channel::<Outbound>(CHANNEL_CAPACITY);
        let shared = Arc::new(AtomicI32::new(-1));
        let metrics = Arc::new(ServerMetrics::new());
        let writer = tokio::spawn(writer_task(
            write_half,
            rx,
            Arc::clone(&shared),
            ClientId::default(),
            Arc::clone(&metrics),
        ));

        let set_compression =
            mc_protocol::packets::login::SetCompression { threshold: 16 }.encode();
        let big_body = vec![7u8; 512];
        tx.send(Outbound::SetCompression {
            threshold: 16,
            body: set_compression,
        })
        .await
        .unwrap();
        tx.send(Outbound::Packet(big_body.clone())).await.unwrap();
        tx.send(Outbound::Close).await.unwrap();
        drop(tx);
        writer.await.unwrap();

        let _ = read_half;
        assert_eq!(shared.load(Ordering::Acquire), 16);
        let snap = metrics.snapshot();
        assert_eq!(snap.packets_out_total, 2);
        assert!(snap.bytes_out_total > 0);

        // Client side: first frame is uncompressed Set Compression, next is compressed.
        let mut client = BufReader::new(client);
        let (first, _) = read_raw_frame(&mut client, None).await.unwrap().unwrap();
        let decoded = decode_frame(first, None).unwrap();
        let (id, payload) = mc_protocol::packets::split_packet(&decoded).unwrap();
        assert_eq!(id, mc_protocol::packets::login::SetCompression::ID);
        assert_eq!(
            mc_protocol::packets::login::SetCompression::decode(payload).unwrap(),
            mc_protocol::packets::login::SetCompression { threshold: 16 }
        );

        let (second, _) = read_raw_frame(&mut client, None).await.unwrap().unwrap();
        let decoded = decode_frame(second, Some(16)).unwrap();
        assert_eq!(decoded, big_body);
        assert!(read_raw_frame(&mut client, None).await.unwrap().is_none());
    }
}
