//! Bounded anonymous network-NBT helpers and heightmap encoding (1.21.4).
//!
//! **Phase 2: Valence NBT Integration**
//! 
//! This module now delegates to Valence's `valence_nbt` crate (v0.8.0, MIT licensed)
//! for all NBT binary encoding/decoding. The public API remains unchanged for
//! backward compatibility.
//!
//! Network NBT omits the root tag's name. Anonymous values in packets are
//! validated strictly with bounds checking. Server-generated heightmaps are
//! encoded as anonymous root compounds containing `TAG_Long_Array` entries.

pub use crate::nbt_valence::*;
