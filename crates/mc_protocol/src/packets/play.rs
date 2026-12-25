//! Play-state packets for Minecraft 1.21.4 (protocol 769):
//! join/setup, keep-alive, disconnect, chat, movement, block updates, chunk
//! streaming with paletted sections and light data.
//!
//! Packet ids are for Minecraft 1.21.4 (protocol 769) and differ by direction.

use crate::buf::{Reader, Writer};
use crate::error::{ProtocolError, Result};
use crate::nbt;
use crate::packets::ensure_finished;
use crate::packets::text::{decode_network_nbt_text, network_nbt_text};
use crate::registries_1_21_4::DIM_TYPE_OVERWORLD;

/// Maximum Java-edition chat message length accepted from a client.
pub const MAX_CHAT_MESSAGE_CHARS: usize = 256;
/// Maximum world/dimension identifier length in join packets.
pub const MAX_WORLD_NAME_CHARS: usize = 256;
/// Maximum entries accepted in join `worldNames`.
pub const MAX_WORLD_NAMES: usize = 64;
/// Maximum locale length in client settings.
pub const MAX_LOCALE_CHARS: usize = 32;
/// Maximum block entities accepted in one chunk packet.
pub const MAX_CHUNK_BLOCK_ENTITIES: usize = 4096;
/// Maximum mask longs accepted in light data.
pub const MAX_LIGHT_MASK_LONGS: usize = 64;
/// Maximum light arrays accepted in one packet.
pub const MAX_LIGHT_ARRAYS: usize = 64;
/// Size of one section's nibble light array (4096 entries / 2).
pub const LIGHT_ARRAY_BYTES: usize = 2048;
/// Overworld chunk-section count for a 384-block world.
pub const OVERWORLD_SECTION_COUNT: usize = 24;
/// Light data covers the build-height sections plus one section above/below.
pub const OVERWORLD_LIGHT_SECTION_COUNT: usize = OVERWORLD_SECTION_COUNT + 2;

/// Default difficulty (`2` = normal).
pub const DEFAULT_DIFFICULTY: u8 = 2;
/// Default flat-world sea level.
pub const DEFAULT_SEA_LEVEL: i32 = 63;
/// Default simulation distance used by join/setup packets.
pub const DEFAULT_SIMULATION_DISTANCE: i32 = 8;
/// Survival game mode id (`0`).
pub const GAME_MODE_SURVIVAL: i8 = 0;
/// Default flying speed (`0.05`).
pub const DEFAULT_FLYING_SPEED: f32 = 0.05;
/// Default walking speed (`0.1`).
pub const DEFAULT_WALKING_SPEED: f32 = 0.1;

/// Clientbound play packet ids (Minecraft 1.21.4 / protocol 769).
pub mod clientbound {
    pub const BLOCK_UPDATE: i32 = 0x09;
    pub const DIFFICULTY: i32 = 0x0b;
    pub const CHUNK_BATCH_FINISHED: i32 = 0x0c;
    pub const CHUNK_BATCH_START: i32 = 0x0d;
    pub const DISCONNECT: i32 = 0x1d;
    pub const UNLOAD_CHUNK: i32 = 0x22;
    pub const GAME_STATE_CHANGE: i32 = 0x23;
    pub const KEEP_ALIVE: i32 = 0x27;
    pub const MAP_CHUNK: i32 = 0x28;
    pub const UPDATE_LIGHT: i32 = 0x2b;
    pub const LOGIN: i32 = 0x2c;
    pub const MOVE_ENTITY_POS: i32 = 0x2e;
    pub const MOVE_ENTITY_POS_ROT: i32 = 0x2f;
    pub const MOVE_ENTITY_ROT: i32 = 0x30;
    pub const ABILITIES: i32 = 0x3a;
    pub const PLAYER_POSITION: i32 = 0x42;
    pub const UPDATE_VIEW_POSITION: i32 = 0x58;
    pub const UPDATE_VIEW_DISTANCE: i32 = 0x59;
    pub const SPAWN_POSITION: i32 = 0x5b;
    pub const HELD_ITEM_SLOT: i32 = 0x63;
    pub const SIMULATION_DISTANCE: i32 = 0x69;
    pub const SYSTEM_CHAT: i32 = 0x73;
    pub const TAGS: i32 = 0x7f;
}

/// Serverbound play packet ids (Minecraft 1.21.4 / protocol 769).
pub mod serverbound {
    pub const TELEPORT_CONFIRM: i32 = 0x00;
    pub const CHAT_MESSAGE: i32 = 0x07;
    pub const CHUNK_BATCH_RECEIVED: i32 = 0x09;
    pub const CLIENT_COMMAND: i32 = 0x0a;
    pub const TICK_END: i32 = 0x0b;
    pub const CLIENT_SETTINGS: i32 = 0x0c;
    pub const CONFIGURATION_ACKNOWLEDGED: i32 = 0x0e;
    pub const KEEP_ALIVE: i32 = 0x1a;
    pub const MOVE_PLAYER_POS: i32 = 0x1c;
    pub const MOVE_PLAYER_POS_ROT: i32 = 0x1d;
    pub const MOVE_PLAYER_ROT: i32 = 0x1e;
    pub const FLYING: i32 = 0x1f;
    pub const BLOCK_DIG: i32 = 0x27;
    pub const ENTITY_ACTION: i32 = 0x28;
    pub const PLAYER_LOADED: i32 = 0x2a;
    pub const PONG: i32 = 0x2b;
    pub const ARM_ANIMATION: i32 = 0x3a;
    pub const BLOCK_PLACE: i32 = 0x3c;
    pub const USE_ITEM: i32 = 0x3d;
}

/// Integer block coordinates encoded with Minecraft's 64-bit packed `Position`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl BlockPos {
    /// Pack `(x, y, z)` into vanilla's 64-bit network layout (26/26/12 bits).
    #[must_use]
    pub const fn to_packed(self) -> i64 {
        let x = (self.x as i64 & 0x03ff_ffff) << 38;
        let z = (self.z as i64 & 0x03ff_ffff) << 12;
        let y = self.y as i64 & 0x0fff;
        x | z | y
    }

    /// Unpack vanilla's 64-bit network layout with two's-complement sign extension.
    #[must_use]
    pub const fn from_packed(value: i64) -> Self {
        let x = (value >> 38) as i32;
        let y = ((value << 52) >> 52) as i32;
        let z = ((value << 26) >> 38) as i32;
        Self { x, y, z }
    }

    /// Offset this block position by a Minecraft block face index (`0..=5`).
    #[must_use]
    pub const fn offset_face(self, face: i32) -> Option<Self> {
        let (dx, dy, dz) = match face {
            0 => (0, -1, 0),
            1 => (0, 1, 0),
            2 => (0, 0, -1),
            3 => (0, 0, 1),
            4 => (-1, 0, 0),
            5 => (1, 0, 0),
            _ => return None,
        };
        let (Some(x), Some(y), Some(z)) = (
            self.x.checked_add(dx),
            self.y.checked_add(dy),
            self.z.checked_add(dz),
        ) else {
            return None;
        };
        Some(Self { x, y, z })
    }
}

/// Movement flags byte introduced in Minecraft 1.21.2.
pub const MOVE_FLAG_ON_GROUND: u8 = 0x01;
pub const MOVE_FLAG_HORIZONTAL_COLLISION: u8 = 0x02;

/// Convert a floating-point coordinate delta to vanilla fixed-point (`1/4096` block).
/// Returns `None` if the delta cannot fit in an `i16` (`>= 8.0` blocks).
#[must_use]
pub fn encode_delta(delta: f64) -> Option<i16> {
    if !delta.is_finite() {
        return None;
    }
    let scaled = (delta * 4096.0).round();
    if scaled < f64::from(i16::MIN) || scaled > f64::from(i16::MAX) {
        return None;
    }
    Some(scaled as i16)
}

/// Convert degrees (yaw/pitch) to vanilla's `1/256` turn angle byte.
#[must_use]
pub fn angle_to_byte(degrees: f32) -> i8 {
    let wrapped = degrees.rem_euclid(360.0);
    ((wrapped * 256.0 / 360.0).round() as i32 & 0xff) as i8
}

/// Serverbound `move_player_pos` (`0x1c`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MovePlayerPos {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub flags: u8,
}

impl MovePlayerPos {
    pub const ID: i32 = serverbound::MOVE_PLAYER_POS;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let x = r.f64()?;
        let y = r.f64()?;
        let z = r.f64()?;
        let flags = r.u8()?;
        ensure_finished(&r)?;
        Ok(Self { x, y, z, flags })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(26);
        w.varint(Self::ID);
        w.f64(self.x);
        w.f64(self.y);
        w.f64(self.z);
        w.u8(self.flags);
        w.into_bytes()
    }

    #[must_use]
    pub const fn on_ground(&self) -> bool {
        self.flags & MOVE_FLAG_ON_GROUND != 0
    }
}

/// Serverbound `move_player_pos_rot` (`0x1d`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MovePlayerPosRot {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub flags: u8,
}

impl MovePlayerPosRot {
    pub const ID: i32 = serverbound::MOVE_PLAYER_POS_ROT;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let x = r.f64()?;
        let y = r.f64()?;
        let z = r.f64()?;
        let yaw = r.f32()?;
        let pitch = r.f32()?;
        let flags = r.u8()?;
        ensure_finished(&r)?;
        Ok(Self {
            x,
            y,
            z,
            yaw,
            pitch,
            flags,
        })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(34);
        w.varint(Self::ID);
        w.f64(self.x);
        w.f64(self.y);
        w.f64(self.z);
        w.f32(self.yaw);
        w.f32(self.pitch);
        w.u8(self.flags);
        w.into_bytes()
    }

    #[must_use]
    pub const fn on_ground(&self) -> bool {
        self.flags & MOVE_FLAG_ON_GROUND != 0
    }
}

/// Serverbound `move_player_rot` (`0x1e`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MovePlayerRot {
    pub yaw: f32,
    pub pitch: f32,
    pub flags: u8,
}

impl MovePlayerRot {
    pub const ID: i32 = serverbound::MOVE_PLAYER_ROT;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let yaw = r.f32()?;
        let pitch = r.f32()?;
        let flags = r.u8()?;
        ensure_finished(&r)?;
        Ok(Self { yaw, pitch, flags })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(10);
        w.varint(Self::ID);
        w.f32(self.yaw);
        w.f32(self.pitch);
        w.u8(self.flags);
        w.into_bytes()
    }

    #[must_use]
    pub const fn on_ground(&self) -> bool {
        self.flags & MOVE_FLAG_ON_GROUND != 0
    }
}

/// Serverbound `player_action` status values used for block breaking.
pub const ACTION_START_DIGGING: i32 = 0;
pub const ACTION_CANCEL_DIGGING: i32 = 1;
pub const ACTION_FINISH_DIGGING: i32 = 2;

/// Serverbound `block_dig` (`0x27`) — also known as player action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockDig {
    pub status: i32,
    pub location: BlockPos,
    pub face: u8,
    pub sequence: i32,
}

impl BlockDig {
    pub const ID: i32 = serverbound::BLOCK_DIG;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let status = r.varint()?;
        let location = BlockPos::from_packed(r.i64()?);
        let face = r.u8()?;
        let sequence = r.varint()?;
        ensure_finished(&r)?;
        Ok(Self {
            status,
            location,
            face,
            sequence,
        })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(20);
        w.varint(Self::ID);
        w.varint(self.status);
        w.i64(self.location.to_packed());
        w.u8(self.face);
        w.varint(self.sequence);
        w.into_bytes()
    }
}

/// Backward-compatible alias for [`BlockDig`].
pub type PlayerAction = BlockDig;

/// Serverbound `block_place` (`0x3c`) — block placement / item use on block.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlockPlace {
    pub hand: i32,
    pub location: BlockPos,
    pub face: i32,
    pub cursor_x: f32,
    pub cursor_y: f32,
    pub cursor_z: f32,
    pub inside_block: bool,
    pub world_border_hit: bool,
    pub sequence: i32,
}

impl BlockPlace {
    pub const ID: i32 = serverbound::BLOCK_PLACE;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let hand = r.varint()?;
        let location = BlockPos::from_packed(r.i64()?);
        let face = r.varint()?;
        let cursor_x = r.f32()?;
        let cursor_y = r.f32()?;
        let cursor_z = r.f32()?;
        let inside_block = r.bool()?;
        let world_border_hit = r.bool()?;
        let sequence = r.varint()?;
        ensure_finished(&r)?;
        Ok(Self {
            hand,
            location,
            face,
            cursor_x,
            cursor_y,
            cursor_z,
            inside_block,
            world_border_hit,
            sequence,
        })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(38);
        w.varint(Self::ID);
        w.varint(self.hand);
        w.i64(self.location.to_packed());
        w.varint(self.face);
        w.f32(self.cursor_x);
        w.f32(self.cursor_y);
        w.f32(self.cursor_z);
        w.bool(self.inside_block);
        w.bool(self.world_border_hit);
        w.varint(self.sequence);
        w.into_bytes()
    }
}

/// Backward-compatible alias for [`BlockPlace`].
pub type UseItemOn = BlockPlace;

fn encode_empty(id: i32) -> Vec<u8> {
    let mut w = Writer::with_capacity(1);
    w.varint(id);
    w.into_bytes()
}

fn decode_empty(payload: &[u8]) -> Result<()> {
    let r = Reader::new(payload);
    ensure_finished(&r)
}

/// Serverbound `teleport_confirm` (`0x00`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TeleportConfirm {
    pub teleport_id: i32,
}

impl TeleportConfirm {
    pub const ID: i32 = serverbound::TELEPORT_CONFIRM;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let teleport_id = r.varint()?;
        ensure_finished(&r)?;
        Ok(Self { teleport_id })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(6);
        w.varint(Self::ID);
        w.varint(self.teleport_id);
        w.into_bytes()
    }
}

/// Serverbound `chunk_batch_received` (`0x09`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChunkBatchReceived {
    pub chunks_per_tick: f32,
}

impl ChunkBatchReceived {
    pub const ID: i32 = serverbound::CHUNK_BATCH_RECEIVED;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let chunks_per_tick = r.f32()?;
        ensure_finished(&r)?;
        Ok(Self { chunks_per_tick })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(5);
        w.varint(Self::ID);
        w.f32(self.chunks_per_tick);
        w.into_bytes()
    }
}

/// Serverbound `client_command` (`0x0a`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientCommand {
    pub action_id: i32,
}

impl ClientCommand {
    pub const ID: i32 = serverbound::CLIENT_COMMAND;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let action_id = r.varint()?;
        ensure_finished(&r)?;
        Ok(Self { action_id })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(6);
        w.varint(Self::ID);
        w.varint(self.action_id);
        w.into_bytes()
    }
}

/// Serverbound `client_information` / settings (`0x0c`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientSettings {
    pub locale: String,
    pub view_distance: i8,
    pub chat_flags: i32,
    pub chat_colors: bool,
    pub skin_parts: u8,
    pub main_hand: i32,
    pub enable_text_filtering: bool,
    pub enable_server_listing: bool,
    pub particle_status: i32,
}

impl ClientSettings {
    pub const ID: i32 = serverbound::CLIENT_SETTINGS;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let locale = r.string(MAX_LOCALE_CHARS)?;
        let view_distance = r.i8()?;
        let chat_flags = r.varint()?;
        let chat_colors = r.bool()?;
        let skin_parts = r.u8()?;
        let main_hand = r.varint()?;
        let enable_text_filtering = r.bool()?;
        let enable_server_listing = r.bool()?;
        let particle_status = r.varint()?;
        ensure_finished(&r)?;
        Ok(Self {
            locale,
            view_distance,
            chat_flags,
            chat_colors,
            skin_parts,
            main_hand,
            enable_text_filtering,
            enable_server_listing,
            particle_status,
        })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(self.locale.len() + 16);
        w.varint(Self::ID);
        w.string(&self.locale);
        w.i8(self.view_distance);
        w.varint(self.chat_flags);
        w.bool(self.chat_colors);
        w.u8(self.skin_parts);
        w.varint(self.main_hand);
        w.bool(self.enable_text_filtering);
        w.bool(self.enable_server_listing);
        w.varint(self.particle_status);
        w.into_bytes()
    }
}

/// Serverbound `configuration_acknowledged` (`0x0e`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ConfigurationAcknowledged;

impl ConfigurationAcknowledged {
    pub const ID: i32 = serverbound::CONFIGURATION_ACKNOWLEDGED;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        decode_empty(payload)?;
        Ok(Self)
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        encode_empty(Self::ID)
    }
}

/// Serverbound `player_loaded` (`0x2a`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlayerLoaded;

impl PlayerLoaded {
    pub const ID: i32 = serverbound::PLAYER_LOADED;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        decode_empty(payload)?;
        Ok(Self)
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        encode_empty(Self::ID)
    }
}

/// Serverbound `entity_action` (`0x28`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityAction {
    pub entity_id: i32,
    pub action_id: i32,
    pub jump_boost: i32,
}

impl EntityAction {
    pub const ID: i32 = serverbound::ENTITY_ACTION;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let entity_id = r.varint()?;
        let action_id = r.varint()?;
        let jump_boost = r.varint()?;
        ensure_finished(&r)?;
        Ok(Self {
            entity_id,
            action_id,
            jump_boost,
        })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(16);
        w.varint(Self::ID);
        w.varint(self.entity_id);
        w.varint(self.action_id);
        w.varint(self.jump_boost);
        w.into_bytes()
    }
}

/// Serverbound `use_item` (`0x3d`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UseItem {
    pub hand: i32,
    pub sequence: i32,
    pub yaw: f32,
    pub pitch: f32,
}

impl UseItem {
    pub const ID: i32 = serverbound::USE_ITEM;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let hand = r.varint()?;
        let sequence = r.varint()?;
        let yaw = r.f32()?;
        let pitch = r.f32()?;
        ensure_finished(&r)?;
        Ok(Self {
            hand,
            sequence,
            yaw,
            pitch,
        })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(14);
        w.varint(Self::ID);
        w.varint(self.hand);
        w.varint(self.sequence);
        w.f32(self.yaw);
        w.f32(self.pitch);
        w.into_bytes()
    }
}

/// Serverbound `tick_end` (`0x0b`, empty).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TickEnd;

impl TickEnd {
    pub const ID: i32 = serverbound::TICK_END;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        decode_empty(payload)?;
        Ok(Self)
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        encode_empty(Self::ID)
    }
}

/// Serverbound `arm_animation` (`0x3a`, empty flag semantics aside from hand).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArmAnimation {
    pub hand: i32,
}

impl ArmAnimation {
    pub const ID: i32 = serverbound::ARM_ANIMATION;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let hand = r.varint()?;
        ensure_finished(&r)?;
        Ok(Self { hand })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(6);
        w.varint(Self::ID);
        w.varint(self.hand);
        w.into_bytes()
    }
}

/// Serverbound `pong` (`0x2b`, play-state ping response).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pong {
    pub id: i32,
}

impl Pong {
    pub const ID: i32 = serverbound::PONG;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let id = r.i32()?;
        ensure_finished(&r)?;
        Ok(Self { id })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(5);
        w.varint(Self::ID);
        w.i32(self.id);
        w.into_bytes()
    }
}

/// Serverbound `flying` (`0x1f`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Flying {
    pub flags: u8,
}

impl Flying {
    pub const ID: i32 = serverbound::FLYING;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let flags = r.u8()?;
        ensure_finished(&r)?;
        Ok(Self { flags })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(2);
        w.varint(Self::ID);
        w.u8(self.flags);
        w.into_bytes()
    }
}

/// Clientbound `block_update` (`0x09`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockUpdate {
    pub location: BlockPos,
    pub block_state: i32,
}

impl BlockUpdate {
    pub const ID: i32 = clientbound::BLOCK_UPDATE;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let location = BlockPos::from_packed(r.i64()?);
        let block_state = r.varint()?;
        ensure_finished(&r)?;
        Ok(Self {
            location,
            block_state,
        })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(14);
        w.varint(Self::ID);
        w.i64(self.location.to_packed());
        w.varint(self.block_state);
        w.into_bytes()
    }
}

/// Clientbound `move_entity_pos` (`0x2e`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MoveEntityPos {
    pub entity_id: i32,
    pub delta_x: i16,
    pub delta_y: i16,
    pub delta_z: i16,
    pub on_ground: bool,
}

impl MoveEntityPos {
    pub const ID: i32 = clientbound::MOVE_ENTITY_POS;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let entity_id = r.varint()?;
        let delta_x = r.i16()?;
        let delta_y = r.i16()?;
        let delta_z = r.i16()?;
        let on_ground = r.bool()?;
        ensure_finished(&r)?;
        Ok(Self {
            entity_id,
            delta_x,
            delta_y,
            delta_z,
            on_ground,
        })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(13);
        w.varint(Self::ID);
        w.varint(self.entity_id);
        w.i16(self.delta_x);
        w.i16(self.delta_y);
        w.i16(self.delta_z);
        w.bool(self.on_ground);
        w.into_bytes()
    }
}

/// Clientbound `move_entity_pos_rot` (`0x2f`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MoveEntityPosRot {
    pub entity_id: i32,
    pub delta_x: i16,
    pub delta_y: i16,
    pub delta_z: i16,
    pub yaw: i8,
    pub pitch: i8,
    pub on_ground: bool,
}

impl MoveEntityPosRot {
    pub const ID: i32 = clientbound::MOVE_ENTITY_POS_ROT;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let entity_id = r.varint()?;
        let delta_x = r.i16()?;
        let delta_y = r.i16()?;
        let delta_z = r.i16()?;
        let yaw = r.i8()?;
        let pitch = r.i8()?;
        let on_ground = r.bool()?;
        ensure_finished(&r)?;
        Ok(Self {
            entity_id,
            delta_x,
            delta_y,
            delta_z,
            yaw,
            pitch,
            on_ground,
        })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(15);
        w.varint(Self::ID);
        w.varint(self.entity_id);
        w.i16(self.delta_x);
        w.i16(self.delta_y);
        w.i16(self.delta_z);
        w.i8(self.yaw);
        w.i8(self.pitch);
        w.bool(self.on_ground);
        w.into_bytes()
    }
}

/// Clientbound `move_entity_rot` (`0x30`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MoveEntityRot {
    pub entity_id: i32,
    pub yaw: i8,
    pub pitch: i8,
    pub on_ground: bool,
}

impl MoveEntityRot {
    pub const ID: i32 = clientbound::MOVE_ENTITY_ROT;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let entity_id = r.varint()?;
        let yaw = r.i8()?;
        let pitch = r.i8()?;
        let on_ground = r.bool()?;
        ensure_finished(&r)?;
        Ok(Self {
            entity_id,
            yaw,
            pitch,
            on_ground,
        })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(9);
        w.varint(Self::ID);
        w.varint(self.entity_id);
        w.i8(self.yaw);
        w.i8(self.pitch);
        w.bool(self.on_ground);
        w.into_bytes()
    }
}

/// The user-entered prefix of a serverbound chat message. The remaining signed
/// chat metadata is intentionally preserved as opaque bytes until online-mode
/// authentication/chat-signature validation is implemented.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessage {
    pub message: String,
    pub signed_metadata: Vec<u8>,
}

impl ChatMessage {
    pub const ID: i32 = serverbound::CHAT_MESSAGE;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let message = r.string(MAX_CHAT_MESSAGE_CHARS)?;
        Ok(Self {
            message,
            signed_metadata: r.rest().to_vec(),
        })
    }
}

/// Clientbound unsigned system chat. This is appropriate for offline-mode
/// server announcements and avoids fabricating a signed player-chat packet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemChat {
    pub message: String,
    pub overlay: bool,
}

impl SystemChat {
    pub const ID: i32 = clientbound::SYSTEM_CHAT;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let nbt = r.rest();
        if nbt.is_empty() {
            return Err(crate::ProtocolError::UnexpectedEof {
                needed: 1,
                remaining: 0,
            });
        }
        let split = nbt.len().saturating_sub(1);
        let (component, overlay) = nbt.split_at(split);
        Ok(Self {
            message: decode_network_nbt_text(component)?,
            overlay: overlay.first().copied().unwrap_or_default() != 0,
        })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let nbt = network_nbt_text(&self.message);
        let mut w = Writer::with_capacity(nbt.len() + 2);
        w.varint(Self::ID);
        w.bytes(&nbt);
        w.bool(self.overlay);
        w.into_bytes()
    }
}

/// `keep_alive` payload (i64), with the correct id for each direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeepAlive {
    pub id: i64,
}

impl KeepAlive {
    /// Decode the payload after the packet id (same layout in both directions).
    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let id = r.i64()?;
        ensure_finished(&r)?;
        Ok(Self { id })
    }

    /// Encode a clientbound `keep_alive` (id `0x27`).
    #[must_use]
    pub fn encode_clientbound(&self) -> Vec<u8> {
        self.encode_with_id(clientbound::KEEP_ALIVE)
    }

    /// Encode a serverbound `keep_alive` (id `0x1a`) — used by bots and tests.
    #[must_use]
    pub fn encode_serverbound(&self) -> Vec<u8> {
        self.encode_with_id(serverbound::KEEP_ALIVE)
    }

    fn encode_with_id(&self, packet_id: i32) -> Vec<u8> {
        let mut w = Writer::with_capacity(9);
        w.varint(packet_id);
        w.i64(self.id);
        w.into_bytes()
    }
}

/// Clientbound play `disconnect` (id `0x1d`, NBT text component).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disconnect {
    pub message: String,
}

impl Disconnect {
    pub const ID: i32 = clientbound::DISCONNECT;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        Ok(Self {
            message: decode_network_nbt_text(payload)?,
        })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let nbt = network_nbt_text(&self.message);
        let mut w = Writer::with_capacity(nbt.len() + 2);
        w.varint(Self::ID);
        w.bytes(&nbt);
        w.into_bytes()
    }
}

/// Optional death-screen location embedded in [`SpawnInfo`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeathLocation {
    pub dimension_name: String,
    pub location: BlockPos,
}

/// Clientbound `SpawnInfo` container inside [`Login`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnInfo {
    pub dimension: i32,
    pub name: String,
    pub hashed_seed: i64,
    pub gamemode: i8,
    pub previous_gamemode: u8,
    pub is_debug: bool,
    pub is_flat: bool,
    pub death: Option<DeathLocation>,
    pub portal_cooldown: i32,
    pub sea_level: i32,
}

impl SpawnInfo {
    /// Flat overworld spawn information matching the generated terrain.
    #[must_use]
    pub fn flat_overworld_default() -> Self {
        Self {
            dimension: DIM_TYPE_OVERWORLD,
            name: "minecraft:overworld".to_owned(),
            hashed_seed: 0,
            gamemode: GAME_MODE_SURVIVAL,
            previous_gamemode: 0xff,
            is_debug: false,
            is_flat: true,
            death: None,
            portal_cooldown: 0,
            sea_level: DEFAULT_SEA_LEVEL,
        }
    }

    fn decode_from(reader: &mut Reader<'_>) -> Result<Self> {
        let dimension = reader.varint()?;
        let name = reader.string(MAX_WORLD_NAME_CHARS)?;
        let hashed_seed = reader.i64()?;
        let gamemode = reader.i8()?;
        let previous_gamemode = reader.u8()?;
        let is_debug = reader.bool()?;
        let is_flat = reader.bool()?;
        let death = if reader.bool()? {
            Some(DeathLocation {
                dimension_name: reader.string(MAX_WORLD_NAME_CHARS)?,
                location: BlockPos::from_packed(reader.i64()?),
            })
        } else {
            None
        };
        let portal_cooldown = reader.varint()?;
        let sea_level = reader.varint()?;
        Ok(Self {
            dimension,
            name,
            hashed_seed,
            gamemode,
            previous_gamemode,
            is_debug,
            is_flat,
            death,
            portal_cooldown,
            sea_level,
        })
    }

    fn encode_into(&self, writer: &mut Writer) {
        writer.varint(self.dimension);
        writer.string(&self.name);
        writer.i64(self.hashed_seed);
        writer.i8(self.gamemode);
        writer.u8(self.previous_gamemode);
        writer.bool(self.is_debug);
        writer.bool(self.is_flat);
        match &self.death {
            Some(death) => {
                writer.bool(true);
                writer.string(&death.dimension_name);
                writer.i64(death.location.to_packed());
            }
            None => writer.bool(false),
        }
        writer.varint(self.portal_cooldown);
        writer.varint(self.sea_level);
    }
}

/// Clientbound `login` / Join Game (`0x2c`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Login {
    pub entity_id: i32,
    pub is_hardcore: bool,
    pub world_names: Vec<String>,
    pub max_players: i32,
    pub view_distance: i32,
    pub simulation_distance: i32,
    pub reduced_debug_info: bool,
    pub enable_respawn_screen: bool,
    pub do_limited_crafting: bool,
    pub world_state: SpawnInfo,
    pub enforces_secure_chat: bool,
}

impl Login {
    pub const ID: i32 = clientbound::LOGIN;

    /// Join Game packet for the flat overworld used by the runtime.
    #[must_use]
    pub fn flat_overworld(entity_id: i32, max_players: i32, view_distance: i32) -> Self {
        let view_distance = view_distance.clamp(2, 32);
        let simulation_distance = view_distance.min(DEFAULT_SIMULATION_DISTANCE);
        Self {
            entity_id,
            is_hardcore: false,
            world_names: vec!["minecraft:overworld".to_owned()],
            max_players: max_players.max(0),
            view_distance,
            simulation_distance,
            reduced_debug_info: false,
            enable_respawn_screen: true,
            do_limited_crafting: false,
            world_state: SpawnInfo::flat_overworld_default(),
            enforces_secure_chat: false,
        }
    }

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let entity_id = r.i32()?;
        let is_hardcore = r.bool()?;
        let count = r.varint()?;
        if count < 0 {
            return Err(ProtocolError::NegativeLength(count));
        }
        let count = usize::try_from(count)
            .map_err(|_| ProtocolError::InvalidPacket("world count out of range".into()))?;
        if count > MAX_WORLD_NAMES {
            return Err(ProtocolError::InvalidPacket(format!(
                "world names count {count} exceeds limit {MAX_WORLD_NAMES}"
            )));
        }
        let mut world_names = Vec::with_capacity(count);
        for _ in 0..count {
            world_names.push(r.string(MAX_WORLD_NAME_CHARS)?);
        }
        let max_players = r.varint()?;
        let view_distance = r.varint()?;
        let simulation_distance = r.varint()?;
        let reduced_debug_info = r.bool()?;
        let enable_respawn_screen = r.bool()?;
        let do_limited_crafting = r.bool()?;
        let world_state = SpawnInfo::decode_from(&mut r)?;
        let enforces_secure_chat = r.bool()?;
        ensure_finished(&r)?;
        Ok(Self {
            entity_id,
            is_hardcore,
            world_names,
            max_players,
            view_distance,
            simulation_distance,
            reduced_debug_info,
            enable_respawn_screen,
            do_limited_crafting,
            world_state,
            enforces_secure_chat,
        })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(128);
        w.varint(Self::ID);
        w.i32(self.entity_id);
        w.bool(self.is_hardcore);
        let count = i32::try_from(self.world_names.len()).unwrap_or(i32::MAX);
        w.varint(count);
        for name in &self.world_names {
            w.string(name);
        }
        w.varint(self.max_players);
        w.varint(self.view_distance);
        w.varint(self.simulation_distance);
        w.bool(self.reduced_debug_info);
        w.bool(self.enable_respawn_screen);
        w.bool(self.do_limited_crafting);
        self.world_state.encode_into(&mut w);
        w.bool(self.enforces_secure_chat);
        w.into_bytes()
    }
}

/// Clientbound `difficulty` (`0x0b`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Difficulty {
    pub difficulty: u8,
    pub difficulty_locked: bool,
}

impl Difficulty {
    pub const ID: i32 = clientbound::DIFFICULTY;

    #[must_use]
    pub const fn normal_unlocked() -> Self {
        Self {
            difficulty: DEFAULT_DIFFICULTY,
            difficulty_locked: false,
        }
    }

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let difficulty = r.u8()?;
        let difficulty_locked = r.bool()?;
        ensure_finished(&r)?;
        Ok(Self {
            difficulty,
            difficulty_locked,
        })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(4);
        w.varint(Self::ID);
        w.u8(self.difficulty);
        w.bool(self.difficulty_locked);
        w.into_bytes()
    }
}

/// Clientbound `abilities` (`0x3a`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerAbilities {
    pub flags: i8,
    pub flying_speed: f32,
    pub walking_speed: f32,
}

impl PlayerAbilities {
    pub const ID: i32 = clientbound::ABILITIES;

    #[must_use]
    pub const fn defaults() -> Self {
        Self {
            flags: 0,
            flying_speed: DEFAULT_FLYING_SPEED,
            walking_speed: DEFAULT_WALKING_SPEED,
        }
    }

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let flags = r.i8()?;
        let flying_speed = r.f32()?;
        let walking_speed = r.f32()?;
        ensure_finished(&r)?;
        Ok(Self {
            flags,
            flying_speed,
            walking_speed,
        })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(10);
        w.varint(Self::ID);
        w.i8(self.flags);
        w.f32(self.flying_speed);
        w.f32(self.walking_speed);
        w.into_bytes()
    }
}

/// Clientbound `held_item_slot` (`0x63`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeldItemSlot {
    pub slot: i32,
}

impl HeldItemSlot {
    pub const ID: i32 = clientbound::HELD_ITEM_SLOT;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let slot = r.varint()?;
        ensure_finished(&r)?;
        Ok(Self { slot })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(6);
        w.varint(Self::ID);
        w.varint(self.slot);
        w.into_bytes()
    }
}

/// Clientbound `update_view_distance` (`0x59`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpdateViewDistance {
    pub view_distance: i32,
}

impl UpdateViewDistance {
    pub const ID: i32 = clientbound::UPDATE_VIEW_DISTANCE;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let view_distance = r.varint()?;
        ensure_finished(&r)?;
        Ok(Self { view_distance })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(6);
        w.varint(Self::ID);
        w.varint(self.view_distance);
        w.into_bytes()
    }
}

/// Clientbound `unload_chunk` (`0x22`).
///
/// Wire order in 1.21.4 is `chunk_z` followed by `chunk_x`, both big-endian
/// `i32` (not varints).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnloadChunk {
    pub chunk_x: i32,
    pub chunk_z: i32,
}

impl UnloadChunk {
    pub const ID: i32 = clientbound::UNLOAD_CHUNK;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let chunk_z = r.i32()?;
        let chunk_x = r.i32()?;
        ensure_finished(&r)?;
        Ok(Self { chunk_x, chunk_z })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(10);
        w.varint(Self::ID);
        w.i32(self.chunk_z);
        w.i32(self.chunk_x);
        w.into_bytes()
    }
}

/// Clientbound `simulation_distance` (`0x69`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SimulationDistance {
    pub distance: i32,
}

impl SimulationDistance {
    pub const ID: i32 = clientbound::SIMULATION_DISTANCE;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let distance = r.varint()?;
        ensure_finished(&r)?;
        Ok(Self { distance })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(6);
        w.varint(Self::ID);
        w.varint(self.distance);
        w.into_bytes()
    }
}

/// Clientbound `spawn_position` (`0x5b`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpawnPosition {
    pub location: BlockPos,
    pub angle: f32,
}

impl SpawnPosition {
    pub const ID: i32 = clientbound::SPAWN_POSITION;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let location = BlockPos::from_packed(r.i64()?);
        let angle = r.f32()?;
        ensure_finished(&r)?;
        Ok(Self { location, angle })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(14);
        w.varint(Self::ID);
        w.i64(self.location.to_packed());
        w.f32(self.angle);
        w.into_bytes()
    }
}

/// Clientbound `update_view_position` (`0x58`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpdateViewPosition {
    pub chunk_x: i32,
    pub chunk_z: i32,
}

impl UpdateViewPosition {
    pub const ID: i32 = clientbound::UPDATE_VIEW_POSITION;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let chunk_x = r.varint()?;
        let chunk_z = r.varint()?;
        ensure_finished(&r)?;
        Ok(Self { chunk_x, chunk_z })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(12);
        w.varint(Self::ID);
        w.varint(self.chunk_x);
        w.varint(self.chunk_z);
        w.into_bytes()
    }
}

/// Clientbound `position` (`0x42`, player teleport).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerPosition {
    pub teleport_id: i32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub dx: f64,
    pub dy: f64,
    pub dz: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub flags: u32,
}

impl PlayerPosition {
    pub const ID: i32 = clientbound::PLAYER_POSITION;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let teleport_id = r.varint()?;
        let x = r.f64()?;
        let y = r.f64()?;
        let z = r.f64()?;
        let dx = r.f64()?;
        let dy = r.f64()?;
        let dz = r.f64()?;
        let yaw = r.f32()?;
        let pitch = r.f32()?;
        let flags = r.u32()?;
        ensure_finished(&r)?;
        Ok(Self {
            teleport_id,
            x,
            y,
            z,
            dx,
            dy,
            dz,
            yaw,
            pitch,
            flags,
        })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(64);
        w.varint(Self::ID);
        w.varint(self.teleport_id);
        w.f64(self.x);
        w.f64(self.y);
        w.f64(self.z);
        w.f64(self.dx);
        w.f64(self.dy);
        w.f64(self.dz);
        w.f32(self.yaw);
        w.f32(self.pitch);
        w.u32(self.flags);
        w.into_bytes()
    }
}

/// Clientbound `chunk_batch_start` (`0x0d`, empty payload).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChunkBatchStart;

impl ChunkBatchStart {
    pub const ID: i32 = clientbound::CHUNK_BATCH_START;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        decode_empty(payload)?;
        Ok(Self)
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        encode_empty(Self::ID)
    }
}

/// Clientbound `chunk_batch_finished` (`0x0c`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkBatchFinished {
    pub batch_size: i32,
}

impl ChunkBatchFinished {
    pub const ID: i32 = clientbound::CHUNK_BATCH_FINISHED;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let batch_size = r.varint()?;
        if batch_size < 0 {
            return Err(ProtocolError::NegativeLength(batch_size));
        }
        ensure_finished(&r)?;
        Ok(Self { batch_size })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(6);
        w.varint(Self::ID);
        w.varint(self.batch_size);
        w.into_bytes()
    }
}

/// Clientbound `game_state_change` (`0x23`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GameStateChange {
    pub reason: u8,
    pub value: f32,
}

impl GameStateChange {
    pub const ID: i32 = clientbound::GAME_STATE_CHANGE;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let reason = r.u8()?;
        let value = r.f32()?;
        ensure_finished(&r)?;
        Ok(Self { reason, value })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(6);
        w.varint(Self::ID);
        w.u8(self.reason);
        w.f32(self.value);
        w.into_bytes()
    }
}

/// One block entity entry inside a chunk packet.
///
/// `packed_xz` stores chunk-local `x` (high nibble) and `z` (low nibble).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkBlockEntity {
    pub packed_xz: u8,
    pub y: i16,
    pub block_type: i32,
    /// Raw anonymous NBT bytes (including root tag byte), or `None` when absent.
    pub data: Option<Vec<u8>>,
}

impl ChunkBlockEntity {
    /// Build from chunk-local coordinates (`x`/`z` masked to 4 bits).
    #[must_use]
    pub fn from_local(x: u8, z: u8, y: i16, block_type: i32, data: Option<Vec<u8>>) -> Self {
        Self {
            packed_xz: ((x & 0x0f) << 4) | (z & 0x0f),
            y,
            block_type,
            data,
        }
    }

    #[must_use]
    pub const fn local_x(&self) -> u8 {
        (self.packed_xz >> 4) & 0x0f
    }

    #[must_use]
    pub const fn local_z(&self) -> u8 {
        self.packed_xz & 0x0f
    }

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let entity = Self::decode_from(&mut r, payload)?;
        ensure_finished(&r)?;
        Ok(entity)
    }

    fn decode_from(reader: &mut Reader<'_>, payload: &[u8]) -> Result<Self> {
        let packed_xz = reader.u8()?;
        let y = reader.i16()?;
        let block_type = reader.varint()?;
        let start = reader.position();
        let present = nbt::skip_optional_anonymous_nbt(reader)?;
        let data = if present {
            Some(
                payload
                    .get(start..reader.position())
                    .unwrap_or_default()
                    .to_vec(),
            )
        } else {
            None
        };
        Ok(Self {
            packed_xz,
            y,
            block_type,
            data,
        })
    }

    fn encode_payload(&self, writer: &mut Writer) {
        writer.u8(self.packed_xz);
        writer.i16(self.y);
        writer.varint(self.block_type);
        match self.data.as_deref() {
            Some(bytes) if !bytes.is_empty() => writer.bytes(bytes),
            _ => writer.u8(nbt::TAG_END),
        }
    }
}

fn decode_light_bit_set(reader: &mut Reader<'_>) -> Result<Vec<i64>> {
    let count = reader.varint()?;
    if count < 0 {
        return Err(ProtocolError::NegativeLength(count));
    }
    let count = usize::try_from(count)
        .map_err(|_| ProtocolError::InvalidPacket("light mask count out of range".into()))?;
    if count > MAX_LIGHT_MASK_LONGS {
        return Err(ProtocolError::InvalidPacket(format!(
            "light mask length {count} exceeds limit {MAX_LIGHT_MASK_LONGS}"
        )));
    }
    let mut mask = Vec::with_capacity(count);
    for _ in 0..count {
        mask.push(reader.i64()?);
    }
    Ok(mask)
}

fn encode_light_bit_set(writer: &mut Writer, mask: &[i64]) {
    let count = i32::try_from(mask.len()).unwrap_or(i32::MAX);
    writer.varint(count);
    for &word in mask {
        writer.i64(word);
    }
}

fn decode_light_arrays(reader: &mut Reader<'_>) -> Result<Vec<Vec<u8>>> {
    let count = reader.varint()?;
    if count < 0 {
        return Err(ProtocolError::NegativeLength(count));
    }
    let count = usize::try_from(count)
        .map_err(|_| ProtocolError::InvalidPacket("light array count out of range".into()))?;
    if count > MAX_LIGHT_ARRAYS {
        return Err(ProtocolError::InvalidPacket(format!(
            "light array count {count} exceeds limit {MAX_LIGHT_ARRAYS}"
        )));
    }
    let mut arrays = Vec::with_capacity(count);
    for _ in 0..count {
        let len = reader.varint()?;
        if len < 0 {
            return Err(ProtocolError::NegativeLength(len));
        }
        let len = usize::try_from(len)
            .map_err(|_| ProtocolError::InvalidPacket("light array length out of range".into()))?;
        if len > LIGHT_ARRAY_BYTES {
            return Err(ProtocolError::InvalidPacket(format!(
                "light array of {len} bytes exceeds limit {LIGHT_ARRAY_BYTES}"
            )));
        }
        arrays.push(reader.read_bytes(len)?.to_vec());
    }
    Ok(arrays)
}

fn encode_light_arrays(writer: &mut Writer, arrays: &[Vec<u8>]) {
    let count = i32::try_from(arrays.len()).unwrap_or(i32::MAX);
    writer.varint(count);
    for array in arrays {
        let len = i32::try_from(array.len()).unwrap_or(i32::MAX);
        writer.varint(len);
        writer.bytes(array);
    }
}

/// Shared light mask/array block used by `map_chunk` and `update_light`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LightData {
    pub sky_light_mask: Vec<i64>,
    pub block_light_mask: Vec<i64>,
    pub empty_sky_light_mask: Vec<i64>,
    pub empty_block_light_mask: Vec<i64>,
    pub sky_light: Vec<Vec<u8>>,
    pub block_light: Vec<Vec<u8>>,
}

impl LightData {
    /// Fully sky-lit overworld light for 24 build-height sections. Light masks
    /// cover 26 sections (one extra below and above the build height): all sky
    /// nibbles are `0xF`, all block light is empty.
    #[must_use]
    pub fn full_sky_overworld() -> Self {
        let full_mask = (1i64 << OVERWORLD_LIGHT_SECTION_COUNT) - 1;
        Self {
            sky_light_mask: vec![full_mask],
            block_light_mask: Vec::new(),
            empty_sky_light_mask: Vec::new(),
            empty_block_light_mask: vec![full_mask],
            sky_light: vec![vec![0xffu8; LIGHT_ARRAY_BYTES]; OVERWORLD_LIGHT_SECTION_COUNT],
            block_light: Vec::new(),
        }
    }

    /// Decode the shared light fields from an existing reader.
    pub fn decode_from(reader: &mut Reader<'_>) -> Result<Self> {
        let sky_light_mask = decode_light_bit_set(reader)?;
        let block_light_mask = decode_light_bit_set(reader)?;
        let empty_sky_light_mask = decode_light_bit_set(reader)?;
        let empty_block_light_mask = decode_light_bit_set(reader)?;
        let sky_light = decode_light_arrays(reader)?;
        let block_light = decode_light_arrays(reader)?;
        Ok(Self {
            sky_light_mask,
            block_light_mask,
            empty_sky_light_mask,
            empty_block_light_mask,
            sky_light,
            block_light,
        })
    }

    /// Encode the shared light fields without a packet id.
    pub fn encode_into(&self, writer: &mut Writer) {
        encode_light_bit_set(writer, &self.sky_light_mask);
        encode_light_bit_set(writer, &self.block_light_mask);
        encode_light_bit_set(writer, &self.empty_sky_light_mask);
        encode_light_bit_set(writer, &self.empty_block_light_mask);
        encode_light_arrays(writer, &self.sky_light);
        encode_light_arrays(writer, &self.block_light);
    }
}

/// Clientbound `map_chunk` (`0x28`).
///
/// `heightmaps` is the raw anonymous compound network NBT; `chunk_data` is the
/// concatenated 24 chunk sections (each: `i16` non-air count, block-state
/// paletted container, biome paletted container).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapChunk {
    pub x: i32,
    pub z: i32,
    pub heightmaps: Vec<u8>,
    pub chunk_data: Vec<u8>,
    pub block_entities: Vec<ChunkBlockEntity>,
    pub light: LightData,
}

impl MapChunk {
    pub const ID: i32 = clientbound::MAP_CHUNK;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let x = r.i32()?;
        let z = r.i32()?;
        let heightmaps_start = r.position();
        nbt::skip_anonymous_compound(&mut r)?;
        let heightmaps = payload
            .get(heightmaps_start..r.position())
            .unwrap_or_default()
            .to_vec();
        let chunk_data = r.byte_array(crate::MAX_PACKET_SIZE)?;
        let entity_count = r.varint()?;
        if entity_count < 0 {
            return Err(ProtocolError::NegativeLength(entity_count));
        }
        let entity_count = usize::try_from(entity_count)
            .map_err(|_| ProtocolError::InvalidPacket("block entity count out of range".into()))?;
        if entity_count > MAX_CHUNK_BLOCK_ENTITIES {
            return Err(ProtocolError::InvalidPacket(format!(
                "block entity count {entity_count} exceeds limit {MAX_CHUNK_BLOCK_ENTITIES}"
            )));
        }
        let mut block_entities = Vec::with_capacity(entity_count);
        for _ in 0..entity_count {
            block_entities.push(ChunkBlockEntity::decode_from(&mut r, payload)?);
        }
        let light = LightData::decode_from(&mut r)?;
        ensure_finished(&r)?;
        Ok(Self {
            x,
            z,
            heightmaps,
            chunk_data,
            block_entities,
            light,
        })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(
            64 + self.heightmaps.len() + self.chunk_data.len() + self.block_entities.len() * 8,
        );
        w.varint(Self::ID);
        w.i32(self.x);
        w.i32(self.z);
        w.bytes(&self.heightmaps);
        w.byte_array(&self.chunk_data);
        let count = i32::try_from(self.block_entities.len()).unwrap_or(i32::MAX);
        w.varint(count);
        for entity in &self.block_entities {
            entity.encode_payload(&mut w);
        }
        self.light.encode_into(&mut w);
        w.into_bytes()
    }
}

/// Clientbound `update_light` (`0x2b`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateLight {
    pub chunk_x: i32,
    pub chunk_z: i32,
    pub light: LightData,
}

impl UpdateLight {
    pub const ID: i32 = clientbound::UPDATE_LIGHT;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let chunk_x = r.varint()?;
        let chunk_z = r.varint()?;
        let light = LightData::decode_from(&mut r)?;
        ensure_finished(&r)?;
        Ok(Self {
            chunk_x,
            chunk_z,
            light,
        })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(64 + self.light.sky_light.len() * LIGHT_ARRAY_BYTES);
        w.varint(Self::ID);
        w.varint(self.chunk_x);
        w.varint(self.chunk_z);
        self.light.encode_into(&mut w);
        w.into_bytes()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use crate::packets::split_packet;

    fn split_owned(body: Vec<u8>) -> (i32, Vec<u8>) {
        let (id, payload) = split_packet(&body).unwrap();
        (id, payload.to_vec())
    }

    #[test]
    fn keep_alive_directional_ids() {
        let ka = KeepAlive {
            id: 0x0102_0304_0506_0708,
        };
        let clientbound = ka.encode_clientbound();
        let (id, payload) = split_packet(&clientbound).unwrap();
        assert_eq!(id, 0x27);
        assert_eq!(KeepAlive::decode(payload).unwrap(), ka);

        let serverbound = ka.encode_serverbound();
        let (id, payload) = split_packet(&serverbound).unwrap();
        assert_eq!(id, 0x1a);
        assert_eq!(KeepAlive::decode(payload).unwrap(), ka);
    }

    #[test]
    fn keep_alive_rejects_trailing_and_short() {
        assert!(KeepAlive::decode(&[0; 7]).is_err());
        assert!(KeepAlive::decode(&[0; 9]).is_err());
        assert!(KeepAlive::decode(&[0; 8]).is_ok());
    }

    #[test]
    fn disconnect_round_trip() {
        let d = Disconnect {
            message: "Timed out".into(),
        };
        let body = d.encode();
        let (id, payload) = split_packet(&body).unwrap();
        assert_eq!(id, 0x1d);
        assert_eq!(Disconnect::decode(payload).unwrap(), d);
    }

    #[test]
    fn system_chat_and_serverbound_chat_codec() {
        let system = SystemChat {
            message: "<Steve> hello".into(),
            overlay: false,
        };
        let body = system.encode();
        let (id, payload) = split_packet(&body).unwrap();
        assert_eq!(id, clientbound::SYSTEM_CHAT);
        assert_eq!(SystemChat::decode(payload).unwrap(), system);

        let mut w = Writer::new();
        w.string("hello");
        w.bytes(&[1, 2, 3]);
        let decoded = ChatMessage::decode(w.as_slice()).unwrap();
        assert_eq!(decoded.message, "hello");
        assert_eq!(decoded.signed_metadata, [1, 2, 3]);
    }

    #[test]
    fn block_pos_packs_and_sign_extends() {
        for pos in [
            BlockPos { x: 0, y: 0, z: 0 },
            BlockPos {
                x: 12,
                y: 64,
                z: -34,
            },
            BlockPos {
                x: -33_554_432,
                y: -2048,
                z: 33_554_431,
            },
            BlockPos {
                x: 33_554_431,
                y: 2047,
                z: -33_554_432,
            },
        ] {
            assert_eq!(BlockPos::from_packed(pos.to_packed()), pos);
        }
        assert_eq!(
            BlockPos { x: 1, y: 64, z: 2 }.offset_face(1),
            Some(BlockPos { x: 1, y: 65, z: 2 })
        );
        assert_eq!(BlockPos { x: 1, y: 64, z: 2 }.offset_face(9), None);
    }

    #[test]
    fn movement_and_block_packets_round_trip() {
        let pos = MovePlayerPos {
            x: 10.5,
            y: 64.0,
            z: -3.25,
            flags: MOVE_FLAG_ON_GROUND,
        };
        let encoded = pos.encode();
        let (id, payload) = split_packet(&encoded).unwrap();
        assert_eq!(id, serverbound::MOVE_PLAYER_POS);
        assert_eq!(MovePlayerPos::decode(payload).unwrap(), pos);

        let pos_rot = MovePlayerPosRot {
            x: 1.0,
            y: 2.0,
            z: 3.0,
            yaw: 90.0,
            pitch: -45.0,
            flags: MOVE_FLAG_ON_GROUND | MOVE_FLAG_HORIZONTAL_COLLISION,
        };
        let encoded = pos_rot.encode();
        let (id, payload) = split_packet(&encoded).unwrap();
        assert_eq!(id, serverbound::MOVE_PLAYER_POS_ROT);
        assert_eq!(MovePlayerPosRot::decode(payload).unwrap(), pos_rot);

        let rot = MovePlayerRot {
            yaw: 180.0,
            pitch: 15.0,
            flags: 0,
        };
        let encoded = rot.encode();
        let (id, payload) = split_packet(&encoded).unwrap();
        assert_eq!(id, serverbound::MOVE_PLAYER_ROT);
        assert_eq!(MovePlayerRot::decode(payload).unwrap(), rot);

        let action = BlockDig {
            status: ACTION_FINISH_DIGGING,
            location: BlockPos { x: -5, y: 70, z: 8 },
            face: 1,
            sequence: 7,
        };
        let encoded = action.encode();
        let (id, payload) = split_packet(&encoded).unwrap();
        assert_eq!(id, serverbound::BLOCK_DIG);
        assert_eq!(BlockDig::decode(payload).unwrap(), action);
        let legacy: PlayerAction = action;
        assert_eq!(legacy, action);

        let place = BlockPlace {
            hand: 0,
            location: BlockPos { x: 4, y: 63, z: -2 },
            face: 1,
            cursor_x: 0.5,
            cursor_y: 1.0,
            cursor_z: 0.5,
            inside_block: false,
            world_border_hit: false,
            sequence: 3,
        };
        let encoded = place.encode();
        let (id, payload) = split_packet(&encoded).unwrap();
        assert_eq!(id, serverbound::BLOCK_PLACE);
        assert_eq!(BlockPlace::decode(payload).unwrap(), place);
        let legacy: UseItemOn = place;
        assert_eq!(legacy, place);

        let update = BlockUpdate {
            location: BlockPos { x: 4, y: 64, z: -2 },
            block_state: 1,
        };
        let encoded = update.encode();
        let (id, payload) = split_packet(&encoded).unwrap();
        assert_eq!(id, clientbound::BLOCK_UPDATE);
        assert_eq!(BlockUpdate::decode(payload).unwrap(), update);

        let move_pos = MoveEntityPos {
            entity_id: 42,
            delta_x: encode_delta(0.5).unwrap(),
            delta_y: encode_delta(-0.25).unwrap(),
            delta_z: encode_delta(1.0).unwrap(),
            on_ground: true,
        };
        let encoded = move_pos.encode();
        let (id, payload) = split_packet(&encoded).unwrap();
        assert_eq!(id, clientbound::MOVE_ENTITY_POS);
        assert_eq!(MoveEntityPos::decode(payload).unwrap(), move_pos);

        let move_pos_rot = MoveEntityPosRot {
            entity_id: 42,
            delta_x: 2048,
            delta_y: 0,
            delta_z: -4096,
            yaw: angle_to_byte(90.0),
            pitch: angle_to_byte(-45.0),
            on_ground: true,
        };
        let encoded = move_pos_rot.encode();
        let (id, payload) = split_packet(&encoded).unwrap();
        assert_eq!(id, clientbound::MOVE_ENTITY_POS_ROT);
        assert_eq!(MoveEntityPosRot::decode(payload).unwrap(), move_pos_rot);

        let move_rot = MoveEntityRot {
            entity_id: 42,
            yaw: angle_to_byte(180.0),
            pitch: angle_to_byte(0.0),
            on_ground: false,
        };
        let encoded = move_rot.encode();
        let (id, payload) = split_packet(&encoded).unwrap();
        assert_eq!(id, clientbound::MOVE_ENTITY_ROT);
        assert_eq!(MoveEntityRot::decode(payload).unwrap(), move_rot);

        assert_eq!(encode_delta(8.0), None);
        assert_eq!(encode_delta(f64::NAN), None);
    }

    #[test]
    fn vanilla_play_serverbound_round_trip() {
        let confirm = TeleportConfirm { teleport_id: 7 };
        let (id, payload) = split_owned(confirm.encode());
        assert_eq!(id, serverbound::TELEPORT_CONFIRM);
        assert_eq!(TeleportConfirm::decode(&payload).unwrap(), confirm);

        let batch = ChunkBatchReceived {
            chunks_per_tick: 2.5,
        };
        let (id, payload) = split_owned(batch.encode());
        assert_eq!(id, serverbound::CHUNK_BATCH_RECEIVED);
        assert_eq!(ChunkBatchReceived::decode(&payload).unwrap(), batch);

        let command = ClientCommand { action_id: 1 };
        let (id, payload) = split_owned(command.encode());
        assert_eq!(id, serverbound::CLIENT_COMMAND);
        assert_eq!(ClientCommand::decode(&payload).unwrap(), command);

        let settings = ClientSettings {
            locale: "en_us".into(),
            view_distance: 12,
            chat_flags: 0,
            chat_colors: true,
            skin_parts: 0x7f,
            main_hand: 1,
            enable_text_filtering: false,
            enable_server_listing: true,
            particle_status: 0,
        };
        let (id, payload) = split_owned(settings.encode());
        assert_eq!(id, serverbound::CLIENT_SETTINGS);
        assert_eq!(ClientSettings::decode(&payload).unwrap(), settings);

        for (id, body) in [
            (
                serverbound::CONFIGURATION_ACKNOWLEDGED,
                ConfigurationAcknowledged.encode(),
            ),
            (serverbound::PLAYER_LOADED, PlayerLoaded.encode()),
            (serverbound::TICK_END, TickEnd.encode()),
        ] {
            let (actual, payload) = split_packet(&body).unwrap();
            assert_eq!(actual, id);
            assert!(payload.is_empty());
        }
        assert!(ConfigurationAcknowledged::decode(&[0]).is_err());
        assert!(PlayerLoaded::decode(&[0]).is_err());
        assert!(TickEnd::decode(&[0]).is_err());

        let action = EntityAction {
            entity_id: 42,
            action_id: 3,
            jump_boost: 0,
        };
        let (id, payload) = split_owned(action.encode());
        assert_eq!(id, serverbound::ENTITY_ACTION);
        assert_eq!(EntityAction::decode(&payload).unwrap(), action);

        let use_item = UseItem {
            hand: 0,
            sequence: 9,
            yaw: 12.0,
            pitch: -4.0,
        };
        let (id, payload) = split_owned(use_item.encode());
        assert_eq!(id, serverbound::USE_ITEM);
        assert_eq!(UseItem::decode(&payload).unwrap(), use_item);

        let arm = ArmAnimation { hand: 1 };
        let (id, payload) = split_owned(arm.encode());
        assert_eq!(id, serverbound::ARM_ANIMATION);
        assert_eq!(ArmAnimation::decode(&payload).unwrap(), arm);

        let pong = Pong { id: 1234 };
        let (id, payload) = split_owned(pong.encode());
        assert_eq!(id, serverbound::PONG);
        assert_eq!(Pong::decode(&payload).unwrap(), pong);

        let flying = Flying { flags: 3 };
        let (id, payload) = split_owned(flying.encode());
        assert_eq!(id, serverbound::FLYING);
        assert_eq!(Flying::decode(&payload).unwrap(), flying);

        // Malformed payloads are rejected rather than silently accepted.
        assert!(TeleportConfirm::decode(&[]).is_err());
        assert!(ChunkBatchReceived::decode(&[0; 3]).is_err());
        assert!(ClientSettings::decode(&[]).is_err());
        assert!(Pong::decode(&[0; 3]).is_err());
        let mut trailing = confirm.encode();
        trailing.push(0);
        let (_, payload) = split_packet(&trailing).unwrap();
        assert!(TeleportConfirm::decode(payload).is_err());
    }

    #[test]
    fn vanilla_play_clientbound_join_and_setup_round_trip() {
        let login = Login::flat_overworld(42, 60, 8);
        let body = login.encode();
        let (id, payload) = split_packet(&body).unwrap();
        assert_eq!(id, clientbound::LOGIN);
        let decoded = Login::decode(payload).unwrap();
        assert_eq!(decoded, login);
        assert_eq!(decoded.view_distance, 8);
        assert_eq!(decoded.simulation_distance, 8);
        assert!(decoded.world_state.is_flat);
        assert_eq!(decoded.world_state.sea_level, 63);
        assert_eq!(decoded.world_state.previous_gamemode, 0xff);
        assert_eq!(Login::flat_overworld(1, 60, 40).view_distance, 32);
        assert_eq!(Login::flat_overworld(1, 60, 0).view_distance, 2);
        assert_eq!(Login::flat_overworld(1, 60, 20).simulation_distance, 8);

        let difficulty = Difficulty::normal_unlocked();
        let (id, payload) = split_owned(difficulty.encode());
        assert_eq!(id, clientbound::DIFFICULTY);
        assert_eq!(Difficulty::decode(&payload).unwrap(), difficulty);

        let abilities = PlayerAbilities::defaults();
        let (id, payload) = split_owned(abilities.encode());
        assert_eq!(id, clientbound::ABILITIES);
        assert_eq!(PlayerAbilities::decode(&payload).unwrap(), abilities);

        let held = HeldItemSlot { slot: 0 };
        let (id, payload) = split_owned(held.encode());
        assert_eq!(id, clientbound::HELD_ITEM_SLOT);
        assert_eq!(HeldItemSlot::decode(&payload).unwrap(), held);

        let view = UpdateViewDistance { view_distance: 8 };
        let (id, payload) = split_owned(view.encode());
        assert_eq!(id, clientbound::UPDATE_VIEW_DISTANCE);
        assert_eq!(UpdateViewDistance::decode(&payload).unwrap(), view);

        let sim = SimulationDistance { distance: 8 };
        let (id, payload) = split_owned(sim.encode());
        assert_eq!(id, clientbound::SIMULATION_DISTANCE);
        assert_eq!(SimulationDistance::decode(&payload).unwrap(), sim);

        let spawn = SpawnPosition {
            location: BlockPos { x: 0, y: 64, z: 0 },
            angle: 0.0,
        };
        let (id, payload) = split_owned(spawn.encode());
        assert_eq!(id, clientbound::SPAWN_POSITION);
        assert_eq!(SpawnPosition::decode(&payload).unwrap(), spawn);

        let view_pos = UpdateViewPosition {
            chunk_x: -2,
            chunk_z: 5,
        };
        let (id, payload) = split_owned(view_pos.encode());
        assert_eq!(id, clientbound::UPDATE_VIEW_POSITION);
        assert_eq!(UpdateViewPosition::decode(&payload).unwrap(), view_pos);

        let pos = PlayerPosition {
            teleport_id: 1,
            x: 0.0,
            y: 64.0,
            z: 0.0,
            dx: 0.0,
            dy: 0.0,
            dz: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            flags: 0,
        };
        let (id, payload) = split_owned(pos.encode());
        assert_eq!(id, clientbound::PLAYER_POSITION);
        assert_eq!(PlayerPosition::decode(&payload).unwrap(), pos);

        let (id, payload) = split_owned(ChunkBatchStart.encode());
        assert_eq!(id, clientbound::CHUNK_BATCH_START);
        assert!(payload.is_empty());
        assert!(ChunkBatchStart::decode(&[0]).is_err());

        let finished = ChunkBatchFinished { batch_size: 9 };
        let (id, payload) = split_owned(finished.encode());
        assert_eq!(id, clientbound::CHUNK_BATCH_FINISHED);
        assert_eq!(ChunkBatchFinished::decode(&payload).unwrap(), finished);
        assert!(ChunkBatchFinished::decode(&[0xff, 0xff, 0xff, 0xff, 0x0f]).is_err());

        let gsc = GameStateChange {
            reason: 3,
            value: 0.0,
        };
        let (id, payload) = split_owned(gsc.encode());
        assert_eq!(id, clientbound::GAME_STATE_CHANGE);
        assert_eq!(GameStateChange::decode(&payload).unwrap(), gsc);
    }

    #[test]
    fn map_chunk_and_light_round_trip_with_block_entities() {
        let light = LightData::full_sky_overworld();
        assert_eq!(light.sky_light_mask, vec![0x03ff_ffff]);
        assert_eq!(light.sky_light.len(), OVERWORLD_LIGHT_SECTION_COUNT);
        assert!(light
            .sky_light
            .iter()
            .all(|a| a.len() == LIGHT_ARRAY_BYTES && a.iter().all(|&b| b == 0xff)));
        assert_eq!(light.empty_block_light_mask, vec![0x03ff_ffff]);
        assert!(light.block_light.is_empty());

        let heightmaps = crate::nbt::encode_heightmaps(
            &vec![128i64; crate::nbt::HEIGHTMAP_LONGS],
            &vec![128i64; crate::nbt::HEIGHTMAP_LONGS],
        );
        let entity = ChunkBlockEntity::from_local(3, 14, 70, 1, None);
        assert_eq!(entity.local_x(), 3);
        assert_eq!(entity.local_z(), 14);
        let chunk = MapChunk {
            x: -1,
            z: 2,
            heightmaps,
            chunk_data: vec![0u8; 4 * 16 * 16],
            block_entities: vec![entity.clone()],
            light: light.clone(),
        };
        let body = chunk.encode();
        let (id, payload) = split_packet(&body).unwrap();
        assert_eq!(id, clientbound::MAP_CHUNK);
        let decoded = MapChunk::decode(payload).unwrap();
        assert_eq!(decoded, chunk);
        assert_eq!(decoded.block_entities, vec![entity]);

        let empty = MapChunk {
            x: 0,
            z: 0,
            heightmaps: crate::nbt::encode_heightmaps(
                &vec![0i64; crate::nbt::HEIGHTMAP_LONGS],
                &vec![0i64; crate::nbt::HEIGHTMAP_LONGS],
            ),
            chunk_data: vec![1, 2, 3],
            block_entities: Vec::new(),
            light: light.clone(),
        };
        let (_, payload) = split_owned(empty.encode());
        assert_eq!(MapChunk::decode(&payload).unwrap(), empty);

        let update = UpdateLight {
            chunk_x: -1,
            chunk_z: 2,
            light,
        };
        let (id, payload) = split_owned(update.encode());
        assert_eq!(id, clientbound::UPDATE_LIGHT);
        assert_eq!(UpdateLight::decode(&payload).unwrap(), update);

        // Bad heightmap root / counts / light masks are rejected.
        let mut bad = Vec::new();
        bad.extend_from_slice(&0i32.to_be_bytes());
        bad.extend_from_slice(&0i32.to_be_bytes());
        bad.push(0x7f);
        assert!(MapChunk::decode(&bad).is_err());

        let mut r = Reader::new(&payload);
        let x = r.varint().unwrap();
        let z = r.varint().unwrap();
        assert_eq!((x, z), (-1, 2));
        let sky_mask_len = r.varint().unwrap();
        assert_eq!(sky_mask_len, 1);
    }

    #[test]
    fn play_packet_ids_match_1_21_4() {
        assert_eq!(serverbound::BLOCK_DIG, 0x27);
        assert_eq!(serverbound::BLOCK_PLACE, 0x3c);
        assert_eq!(serverbound::TELEPORT_CONFIRM, 0x00);
        assert_eq!(serverbound::CLIENT_SETTINGS, 0x0c);
        assert_eq!(serverbound::PLAYER_LOADED, 0x2a);
        assert_eq!(clientbound::LOGIN, 0x2c);
        assert_eq!(clientbound::MAP_CHUNK, 0x28);
        assert_eq!(clientbound::UPDATE_LIGHT, 0x2b);
        assert_eq!(clientbound::PLAYER_POSITION, 0x42);
        assert_eq!(clientbound::SPAWN_POSITION, 0x5b);
    }
}
