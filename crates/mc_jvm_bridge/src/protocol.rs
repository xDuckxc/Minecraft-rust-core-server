//! Binary event/command payloads exchanged over the shared `DirectByteBuffer`
//! ring buffers (Milestone 4.2).
//!
//! All integers are encoded little-endian so Rust and Java's `ByteBuffer`
//! (`ByteOrder.LITTLE_ENDIAN`) agree without extra byte-swapping overhead.

use uuid::Uuid;

use crate::error::JvmError;

pub const EVENT_PLAYER_JOIN: u16 = 1;
pub const EVENT_PLAYER_QUIT: u16 = 2;
pub const EVENT_ASYNC_PLAYER_CHAT: u16 = 3;
pub const EVENT_BLOCK_BREAK: u16 = 4;
pub const EVENT_COMMAND: u16 = 5;

pub const CMD_SEND_MESSAGE: u16 = 1;
pub const CMD_BROADCAST: u16 = 2;
pub const CMD_CANCEL_BLOCK_BREAK: u16 = 3;
pub const CMD_LOG: u16 = 4;
pub const CMD_SET_BLOCK: u16 = 5;

/// Maximum UTF-8 byte length for a single string field inside an IPC record.
pub const MAX_IPC_STRING_BYTES: usize = 4096;

/// Events pushed from Rust (producer) to Java (consumer).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JvmEvent {
    PlayerJoin {
        uuid: Uuid,
        username: String,
    },
    PlayerQuit {
        uuid: Uuid,
    },
    AsyncPlayerChat {
        uuid: Uuid,
        username: String,
        message: String,
    },
    BlockBreak {
        uuid: Uuid,
        x: i32,
        y: i32,
        z: i32,
    },
    Command {
        uuid: Uuid,
        command: String,
    },
}

/// Commands pushed from Java (producer) to Rust (consumer).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JvmCommand {
    SendMessage {
        uuid: Uuid,
        message: String,
    },
    Broadcast {
        message: String,
    },
    CancelBlockBreak {
        uuid: Uuid,
        x: i32,
        y: i32,
        z: i32,
    },
    Log {
        level: u8,
        message: String,
    },
    SetBlock {
        x: i32,
        y: i32,
        z: i32,
        block_state: i32,
    },
}

fn push_uuid(buf: &mut Vec<u8>, uuid: Uuid) {
    let (msb, lsb) = uuid.as_u64_pair();
    buf.extend_from_slice(&msb.to_le_bytes());
    buf.extend_from_slice(&lsb.to_le_bytes());
}

fn read_uuid(data: &[u8], offset: &mut usize) -> Result<Uuid, JvmError> {
    let msb = read_u64(data, offset)?;
    let lsb = read_u64(data, offset)?;
    Ok(Uuid::from_u64_pair(msb, lsb))
}

fn read_u8(data: &[u8], offset: &mut usize) -> Result<u8, JvmError> {
    let byte = *data
        .get(*offset)
        .ok_or_else(|| JvmError::Protocol("truncated u8".into()))?;
    *offset += 1;
    Ok(byte)
}

fn read_u16(data: &[u8], offset: &mut usize) -> Result<u16, JvmError> {
    let end = offset
        .checked_add(2)
        .ok_or_else(|| JvmError::Protocol("offset overflow".into()))?;
    let slice = data
        .get(*offset..end)
        .ok_or_else(|| JvmError::Protocol("truncated u16".into()))?;
    let mut bytes = [0u8; 2];
    bytes.copy_from_slice(slice);
    *offset = end;
    Ok(u16::from_le_bytes(bytes))
}

fn read_i32(data: &[u8], offset: &mut usize) -> Result<i32, JvmError> {
    let end = offset
        .checked_add(4)
        .ok_or_else(|| JvmError::Protocol("offset overflow".into()))?;
    let slice = data
        .get(*offset..end)
        .ok_or_else(|| JvmError::Protocol("truncated i32".into()))?;
    let mut bytes = [0u8; 4];
    bytes.copy_from_slice(slice);
    *offset = end;
    Ok(i32::from_le_bytes(bytes))
}

fn read_u64(data: &[u8], offset: &mut usize) -> Result<u64, JvmError> {
    let end = offset
        .checked_add(8)
        .ok_or_else(|| JvmError::Protocol("offset overflow".into()))?;
    let slice = data
        .get(*offset..end)
        .ok_or_else(|| JvmError::Protocol("truncated u64".into()))?;
    let mut bytes = [0u8; 8];
    bytes.copy_from_slice(slice);
    *offset = end;
    Ok(u64::from_le_bytes(bytes))
}

fn read_utf8(data: &[u8], offset: &mut usize, len: u16) -> Result<String, JvmError> {
    let len = usize::from(len);
    if len > MAX_IPC_STRING_BYTES {
        return Err(JvmError::Protocol(format!(
            "string length {len} exceeds {MAX_IPC_STRING_BYTES}"
        )));
    }
    let end = offset
        .checked_add(len)
        .ok_or_else(|| JvmError::Protocol("offset overflow".into()))?;
    let slice = data
        .get(*offset..end)
        .ok_or_else(|| JvmError::Protocol("truncated string".into()))?;
    *offset = end;
    std::str::from_utf8(slice)
        .map(str::to_owned)
        .map_err(|err| JvmError::Protocol(format!("invalid UTF-8: {err}")))
}

fn clamp_str(s: &str) -> &[u8] {
    let bytes = s.as_bytes();
    if bytes.len() <= MAX_IPC_STRING_BYTES {
        return bytes;
    }
    let mut end = MAX_IPC_STRING_BYTES;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    bytes.get(..end).unwrap_or_default()
}

impl JvmEvent {
    /// Encode into `(type_id, payload_bytes)`.
    #[must_use]
    pub fn encode(&self) -> (u16, Vec<u8>) {
        let mut buf = Vec::new();
        match self {
            Self::PlayerJoin { uuid, username } => {
                let name = clamp_str(username);
                push_uuid(&mut buf, *uuid);
                buf.extend_from_slice(&(name.len() as u16).to_le_bytes());
                buf.extend_from_slice(name);
                (EVENT_PLAYER_JOIN, buf)
            }
            Self::PlayerQuit { uuid } => {
                push_uuid(&mut buf, *uuid);
                (EVENT_PLAYER_QUIT, buf)
            }
            Self::AsyncPlayerChat {
                uuid,
                username,
                message,
            } => {
                let name = clamp_str(username);
                let msg = clamp_str(message);
                push_uuid(&mut buf, *uuid);
                buf.extend_from_slice(&(name.len() as u16).to_le_bytes());
                buf.extend_from_slice(&(msg.len() as u16).to_le_bytes());
                buf.extend_from_slice(name);
                buf.extend_from_slice(msg);
                (EVENT_ASYNC_PLAYER_CHAT, buf)
            }
            Self::BlockBreak { uuid, x, y, z } => {
                push_uuid(&mut buf, *uuid);
                buf.extend_from_slice(&x.to_le_bytes());
                buf.extend_from_slice(&y.to_le_bytes());
                buf.extend_from_slice(&z.to_le_bytes());
                (EVENT_BLOCK_BREAK, buf)
            }
            Self::Command { uuid, command } => {
                let cmd = clamp_str(command);
                push_uuid(&mut buf, *uuid);
                buf.extend_from_slice(&(cmd.len() as u16).to_le_bytes());
                buf.extend_from_slice(cmd);
                (EVENT_COMMAND, buf)
            }
        }
    }

    /// Decode from `(type_id, payload_bytes)`.
    pub fn decode(type_id: u16, payload: &[u8]) -> Result<Self, JvmError> {
        let mut offset = 0usize;
        match type_id {
            EVENT_PLAYER_JOIN => {
                let uuid = read_uuid(payload, &mut offset)?;
                let name_len = read_u16(payload, &mut offset)?;
                let username = read_utf8(payload, &mut offset, name_len)?;
                Ok(Self::PlayerJoin { uuid, username })
            }
            EVENT_PLAYER_QUIT => {
                let uuid = read_uuid(payload, &mut offset)?;
                Ok(Self::PlayerQuit { uuid })
            }
            EVENT_ASYNC_PLAYER_CHAT => {
                let uuid = read_uuid(payload, &mut offset)?;
                let name_len = read_u16(payload, &mut offset)?;
                let msg_len = read_u16(payload, &mut offset)?;
                let username = read_utf8(payload, &mut offset, name_len)?;
                let message = read_utf8(payload, &mut offset, msg_len)?;
                Ok(Self::AsyncPlayerChat {
                    uuid,
                    username,
                    message,
                })
            }
            EVENT_BLOCK_BREAK => {
                let uuid = read_uuid(payload, &mut offset)?;
                let x = read_i32(payload, &mut offset)?;
                let y = read_i32(payload, &mut offset)?;
                let z = read_i32(payload, &mut offset)?;
                Ok(Self::BlockBreak { uuid, x, y, z })
            }
            EVENT_COMMAND => {
                let uuid = read_uuid(payload, &mut offset)?;
                let cmd_len = read_u16(payload, &mut offset)?;
                let command = read_utf8(payload, &mut offset, cmd_len)?;
                Ok(Self::Command { uuid, command })
            }
            other => Err(JvmError::Protocol(format!("unknown event type {other}"))),
        }
    }
}

impl JvmCommand {
    /// Encode into `(type_id, payload_bytes)`.
    #[must_use]
    pub fn encode(&self) -> (u16, Vec<u8>) {
        let mut buf = Vec::new();
        match self {
            Self::SendMessage { uuid, message } => {
                let msg = clamp_str(message);
                push_uuid(&mut buf, *uuid);
                buf.extend_from_slice(&(msg.len() as u16).to_le_bytes());
                buf.extend_from_slice(msg);
                (CMD_SEND_MESSAGE, buf)
            }
            Self::Broadcast { message } => {
                let msg = clamp_str(message);
                buf.extend_from_slice(&(msg.len() as u16).to_le_bytes());
                buf.extend_from_slice(msg);
                (CMD_BROADCAST, buf)
            }
            Self::CancelBlockBreak { uuid, x, y, z } => {
                push_uuid(&mut buf, *uuid);
                buf.extend_from_slice(&x.to_le_bytes());
                buf.extend_from_slice(&y.to_le_bytes());
                buf.extend_from_slice(&z.to_le_bytes());
                (CMD_CANCEL_BLOCK_BREAK, buf)
            }
            Self::Log { level, message } => {
                let msg = clamp_str(message);
                buf.push(*level);
                buf.extend_from_slice(&(msg.len() as u16).to_le_bytes());
                buf.extend_from_slice(msg);
                (CMD_LOG, buf)
            }
            Self::SetBlock {
                x,
                y,
                z,
                block_state,
            } => {
                buf.extend_from_slice(&x.to_le_bytes());
                buf.extend_from_slice(&y.to_le_bytes());
                buf.extend_from_slice(&z.to_le_bytes());
                buf.extend_from_slice(&block_state.to_le_bytes());
                (CMD_SET_BLOCK, buf)
            }
        }
    }

    /// Decode from `(type_id, payload_bytes)`.
    pub fn decode(type_id: u16, payload: &[u8]) -> Result<Self, JvmError> {
        let mut offset = 0usize;
        match type_id {
            CMD_SEND_MESSAGE => {
                let uuid = read_uuid(payload, &mut offset)?;
                let len = read_u16(payload, &mut offset)?;
                let message = read_utf8(payload, &mut offset, len)?;
                Ok(Self::SendMessage { uuid, message })
            }
            CMD_BROADCAST => {
                let len = read_u16(payload, &mut offset)?;
                let message = read_utf8(payload, &mut offset, len)?;
                Ok(Self::Broadcast { message })
            }
            CMD_CANCEL_BLOCK_BREAK => {
                let uuid = read_uuid(payload, &mut offset)?;
                let x = read_i32(payload, &mut offset)?;
                let y = read_i32(payload, &mut offset)?;
                let z = read_i32(payload, &mut offset)?;
                Ok(Self::CancelBlockBreak { uuid, x, y, z })
            }
            CMD_LOG => {
                let level = read_u8(payload, &mut offset)?;
                let len = read_u16(payload, &mut offset)?;
                let message = read_utf8(payload, &mut offset, len)?;
                Ok(Self::Log { level, message })
            }
            CMD_SET_BLOCK => {
                let x = read_i32(payload, &mut offset)?;
                let y = read_i32(payload, &mut offset)?;
                let z = read_i32(payload, &mut offset)?;
                let block_state = read_i32(payload, &mut offset)?;
                Ok(Self::SetBlock {
                    x,
                    y,
                    z,
                    block_state,
                })
            }
            other => Err(JvmError::Protocol(format!("unknown command type {other}"))),
        }
    }
}
