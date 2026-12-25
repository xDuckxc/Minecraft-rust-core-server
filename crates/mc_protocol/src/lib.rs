#![deny(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
//! Minecraft: Java Edition **1.21.4** (protocol **769**) wire primitives.
//!
//! This crate is deliberately synchronous and allocation-conscious:
//! * [`buf`] — VarInt/VarLong, UTF-8 strings, UUID and big-endian primitives.
//! * [`frame`] — packet framing with the 2 MiB cap and optional zlib compression.
//! * [`packets`] — typed packets for handshake, status, login, configuration
//!   and the Play subset used by join, movement, block sync and chunk streaming.
//! * [`nbt`] — bounded anonymous network-NBT validation and heightmap encoding.
//! * [`registries_1_21_4`] — synchronized registry identifiers for vanilla
//!   1.21.4 clients using the `minecraft:core` known pack.
//!
//! Safety invariants (see `Rules.md`):
//! * No `unsafe`.
//! * No `.unwrap()` / `.expect()` / unchecked indexing anywhere in this crate.
//! * Every length read from the network is validated *before* allocating.

pub mod block_properties_1_21_4;
pub mod blocks_1_21_4;
pub mod buf;
pub mod error;
pub mod frame;
pub mod nbt;
mod nbt_valence; // Phase 2: Valence NBT wrapper (re-exported by nbt.rs)
pub mod packets;
pub mod registries_1_21_4;

pub use buf::{Reader, Writer};
pub use error::{ProtocolError, Result};
pub use frame::{
    decode_frame, encode_frame, parse_frame_length, DEFAULT_COMPRESSION_THRESHOLD,
    MAX_FRAME_LENGTH_BYTES, MAX_PACKET_SIZE,
};

/// `SharedConstants.getProtocolVersion()` for Minecraft 1.21.4.
pub const PROTOCOL_VERSION: i32 = 769;

/// Vanilla game version reported in the server list ping.
pub const GAME_VERSION: &str = "1.21.4";
