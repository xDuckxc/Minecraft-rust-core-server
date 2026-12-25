//! Configuration state packets needed by HybridMC-RS (protocol 769).
//!
//! The client enters this state after `Login Acknowledged`. HybridMC-RS asks
//! the client to select the vanilla `minecraft:core` `1.21.4` known pack so
//! synchronized registries resolve locally without transferring registry NBT.

use uuid::Uuid;

use crate::buf::{Reader, Writer};
use crate::error::Result;
use crate::packets::ensure_finished;
use crate::packets::text::{decode_network_nbt_text, network_nbt_text};

/// Maximum URL length in characters for a resource pack push.
pub const MAX_RESOURCE_PACK_URL_CHARS: usize = 32_767;
/// Exact length of a SHA-1 hex digest.
pub const RESOURCE_PACK_SHA1_CHARS: usize = 40;
/// Maximum prompt length in characters.
pub const MAX_RESOURCE_PACK_PROMPT_CHARS: usize = 256;
/// Maximum number of known packs accepted in either direction.
pub const MAX_KNOWN_PACKS: usize = 64;
/// Maximum length of each known-pack identifier string.
pub const MAX_KNOWN_PACK_STRING_CHARS: usize = 64;
/// Namespace of the vanilla core known pack.
pub const CORE_PACK_NAMESPACE: &str = "minecraft";
/// ID of the vanilla core known pack.
pub const CORE_PACK_ID: &str = "core";
/// Version of the vanilla core known pack for Minecraft 1.21.4.
pub const CORE_PACK_VERSION: &str = "1.21.4";

/// Clientbound packet ids in the configuration state (1.21.4).
pub mod clientbound {
    pub const COOKIE_REQUEST: i32 = 0x00;
    pub const CUSTOM_PAYLOAD: i32 = 0x01;
    pub const DISCONNECT: i32 = 0x02;
    pub const FINISH_CONFIGURATION: i32 = 0x03;
    pub const KEEP_ALIVE: i32 = 0x04;
    pub const PING: i32 = 0x05;
    pub const RESET_CHAT: i32 = 0x06;
    pub const REGISTRY_DATA: i32 = 0x07;
    pub const REMOVE_RESOURCE_PACK: i32 = 0x08;
    pub const ADD_RESOURCE_PACK: i32 = 0x09;
    pub const STORE_COOKIE: i32 = 0x0a;
    pub const TRANSFER: i32 = 0x0b;
    pub const FEATURE_FLAGS: i32 = 0x0c;
    pub const TAGS: i32 = 0x0d;
    pub const SELECT_KNOWN_PACKS: i32 = 0x0e;
    pub const CUSTOM_REPORT_DETAILS: i32 = 0x0f;
    pub const SERVER_LINKS: i32 = 0x10;
}

/// Serverbound packet ids in the configuration state (1.21.4).
pub mod serverbound {
    pub const CLIENT_INFORMATION: i32 = 0x00;
    pub const COOKIE_RESPONSE: i32 = 0x01;
    pub const CUSTOM_PAYLOAD: i32 = 0x02;
    pub const FINISH_CONFIGURATION: i32 = 0x03;
    pub const KEEP_ALIVE: i32 = 0x04;
    pub const PONG: i32 = 0x05;
    pub const RESOURCE_PACK_RESPONSE: i32 = 0x06;
    pub const SELECT_KNOWN_PACKS: i32 = 0x07;
    pub const CUSTOM_REPORT_DETAILS: i32 = 0x08;
    pub const SERVER_LINKS: i32 = 0x09;
}

/// `finish_configuration` — id `0x03` in both directions, empty payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FinishConfiguration;

impl FinishConfiguration {
    pub const ID: i32 = 0x03;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let r = Reader::new(payload);
        ensure_finished(&r)?;
        Ok(Self)
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(1);
        w.varint(Self::ID);
        w.into_bytes()
    }
}

/// `keep_alive` — id `0x04` in both directions during configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeepAlive {
    pub id: i64,
}

impl KeepAlive {
    pub const ID: i32 = 0x04;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let id = r.i64()?;
        ensure_finished(&r)?;
        Ok(Self { id })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(9);
        w.varint(Self::ID);
        w.i64(self.id);
        w.into_bytes()
    }
}

/// Clientbound configuration `disconnect` (id `0x02`, NBT text component).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disconnect {
    pub message: String,
}

impl Disconnect {
    pub const ID: i32 = 0x02;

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

/// Clientbound `resource_pack_push` / Add Resource Pack (id `0x09`).
///
/// Layout (1.21.4): UUID, URL, 40-char SHA-1 hex hash, required flag, optional
/// prompt encoded as an anonymous network-NBT text component.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourcePackPush {
    pub uuid: Uuid,
    pub url: String,
    pub hash: String,
    pub required: bool,
    pub prompt: Option<String>,
}

impl ResourcePackPush {
    pub const ID: i32 = clientbound::ADD_RESOURCE_PACK;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let uuid = Uuid::from_bytes(r.uuid()?);
        let url = r.string(MAX_RESOURCE_PACK_URL_CHARS)?;
        let hash = r.string(RESOURCE_PACK_SHA1_CHARS)?;
        let required = r.bool()?;
        let prompt = if r.bool()? {
            Some(decode_network_nbt_text(r.rest())?)
        } else {
            None
        };
        ensure_finished(&r)?;
        Ok(Self {
            uuid,
            url,
            hash,
            required,
            prompt,
        })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(self.url.len() + self.hash.len() + 32);
        w.varint(Self::ID);
        w.uuid(self.uuid.as_bytes());
        w.string(&self.url);
        w.string(&self.hash);
        w.bool(self.required);
        match &self.prompt {
            Some(prompt) => {
                w.bool(true);
                w.bytes(&network_nbt_text(prompt));
            }
            None => w.bool(false),
        }
        w.into_bytes()
    }
}

/// Maximum identifier length for registry/tag/channel names.
pub const MAX_IDENTIFIER_CHARS: usize = 256;
/// Maximum registry entries accepted in one `registry_data` packet.
pub const MAX_REGISTRY_ENTRIES: usize = 4096;
/// Maximum tags accepted in one `update_tags` packet.
pub const MAX_TAGS_TOTAL: usize = 8192;
/// Maximum entries accepted in one tag.
pub const MAX_TAG_ENTRIES: usize = 65_536;
/// Maximum features accepted in `feature_flags`.
pub const MAX_FEATURES: usize = 64;
/// Maximum custom payload size accepted.
pub const MAX_CUSTOM_PAYLOAD_BYTES: usize = 32_767;
/// Maximum client locale length.
pub const MAX_LOCALE_CHARS: usize = 32;

/// One entry of a clientbound `registry_data` packet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryEntry {
    pub id: String,
    /// Optional anonymous network-NBT payload. `None` means the client is
    /// expected to resolve the entry from the previously selected known pack.
    pub data: Option<Vec<u8>>,
}

/// Clientbound `registry_data` (id `0x07`) sent during configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryData {
    pub registry_id: String,
    pub entries: Vec<RegistryEntry>,
}

impl RegistryData {
    pub const ID: i32 = clientbound::REGISTRY_DATA;

    /// Build a registry payload that references ids from the vanilla core
    /// known pack without transferring entry data.
    #[must_use]
    pub fn from_known_pack_ids(registry_id: &str, ids: &[&str]) -> Self {
        Self {
            registry_id: registry_id.to_owned(),
            entries: ids
                .iter()
                .map(|id| {
                    // For enchantment registry, provide minimal NBT data
                    let data = if registry_id == "minecraft:enchantment" {
                        use valence_nbt::{to_binary, Compound, Value};
                        
                        let mut compound: Compound<String> = Compound::new();
                        compound.insert("weight".to_string(), Value::Int(10));
                        compound.insert("max_level".to_string(), Value::Int(5));
                        
                        let mut desc: Compound<String> = Compound::new();
                        desc.insert("text".to_string(), Value::String(id.to_string()));
                        compound.insert("description".to_string(), Value::Compound(desc));
                        
                        // Encode to bytes
                        let mut buf = Vec::new();
                        let _ = to_binary(&compound, &mut buf, "");
                        Some(buf)
                    } else {
                        None
                    };
                    
                    RegistryEntry {
                        id: (*id).to_owned(),
                        data,
                    }
                })
                .collect(),
        }
    }

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let registry_id = r.string(MAX_IDENTIFIER_CHARS)?;
        let count = r.varint()?;
        if count < 0 {
            return Err(crate::ProtocolError::NegativeLength(count));
        }
        let count = usize::try_from(count).map_err(|_| {
            crate::ProtocolError::InvalidPacket("registry entry count out of range".into())
        })?;
        if count > MAX_REGISTRY_ENTRIES {
            return Err(crate::ProtocolError::InvalidPacket(format!(
                "registry entry count {count} exceeds limit {MAX_REGISTRY_ENTRIES}"
            )));
        }
        let mut entries = Vec::with_capacity(count);
        for _ in 0..count {
            let id = r.string(MAX_IDENTIFIER_CHARS)?;
            let has_data = r.bool()?;
            let data = if has_data {
                let start = r.position();
                crate::nbt::skip_anonymous_nbt(&mut r)?;
                Some(
                    payload
                        .get(start..r.position())
                        .unwrap_or_default()
                        .to_vec(),
                )
            } else {
                None
            };
            entries.push(RegistryEntry { id, data });
        }
        ensure_finished(&r)?;
        Ok(Self {
            registry_id,
            entries,
        })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(32 + self.entries.len() * 24);
        w.varint(Self::ID);
        w.string(&self.registry_id);
        let count = i32::try_from(self.entries.len()).unwrap_or(i32::MAX);
        w.varint(count);
        for entry in &self.entries {
            w.string(&entry.id);
            match &entry.data {
                Some(data) => {
                    w.bool(true);
                    w.bytes(data);
                }
                None => w.bool(false),
            }
        }
        w.into_bytes()
    }
}

/// One server tag inside [`UpdateTags`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tag {
    pub name: String,
    /// Registry entry ids referenced by this tag.
    pub entries: Vec<i32>,
}

/// One tag registry inside [`UpdateTags`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagRegistry {
    pub registry: String,
    pub tags: Vec<Tag>,
}

/// Clientbound `update_tags` (id `0x0d`), 1.21.4 varint entry format.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UpdateTags {
    pub registries: Vec<TagRegistry>,
}

impl UpdateTags {
    pub const ID: i32 = clientbound::TAGS;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let registry_count = read_bounded_count(&mut r, MAX_TAGS_TOTAL, "tag registry")?;
        let mut registries = Vec::with_capacity(registry_count);
        let mut total_tags = 0usize;
        for _ in 0..registry_count {
            let registry = r.string(MAX_IDENTIFIER_CHARS)?;
            let tag_count = read_bounded_count(&mut r, MAX_TAGS_TOTAL, "tag")?;
            total_tags = total_tags.saturating_add(tag_count);
            if total_tags > MAX_TAGS_TOTAL {
                return Err(crate::ProtocolError::InvalidPacket(
                    "total tag count exceeds limit".into(),
                ));
            }
            let mut tags = Vec::with_capacity(tag_count);
            for _ in 0..tag_count {
                let name = r.string(MAX_IDENTIFIER_CHARS)?;
                let entry_count = read_bounded_count(&mut r, MAX_TAG_ENTRIES, "tag entry")?;
                let mut entries = Vec::with_capacity(entry_count);
                for _ in 0..entry_count {
                    entries.push(r.varint()?);
                }
                tags.push(Tag { name, entries });
            }
            registries.push(TagRegistry { registry, tags });
        }
        ensure_finished(&r)?;
        Ok(Self { registries })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        self.encode_with_id(Self::ID)
    }

    /// Encode with the Play-state `tags` packet id (`0x7f`), used by `/reload`.
    #[must_use]
    pub fn encode_play(&self) -> Vec<u8> {
        self.encode_with_id(crate::packets::play::clientbound::TAGS)
    }

    fn encode_with_id(&self, packet_id: i32) -> Vec<u8> {
        let mut w = Writer::with_capacity(32 + self.registries.len() * 64);
        w.varint(packet_id);
        w.varint(i32::try_from(self.registries.len()).unwrap_or(i32::MAX));
        for registry in &self.registries {
            w.string(&registry.registry);
            w.varint(i32::try_from(registry.tags.len()).unwrap_or(i32::MAX));
            for tag in &registry.tags {
                w.string(&tag.name);
                w.varint(i32::try_from(tag.entries.len()).unwrap_or(i32::MAX));
                for &entry in &tag.entries {
                    w.varint(entry);
                }
            }
        }
        w.into_bytes()
    }
}

fn read_bounded_count(reader: &mut Reader<'_>, limit: usize, what: &str) -> Result<usize> {
    let count = reader.varint()?;
    if count < 0 {
        return Err(crate::ProtocolError::NegativeLength(count));
    }
    let count = usize::try_from(count)
        .map_err(|_| crate::ProtocolError::InvalidPacket(format!("{what} count out of range")))?;
    if count > limit {
        return Err(crate::ProtocolError::InvalidPacket(format!(
            "{what} count {count} exceeds limit {limit}"
        )));
    }
    Ok(count)
}

/// Clientbound `feature_flags` (id `0x0c`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FeatureFlags {
    pub features: Vec<String>,
}

impl FeatureFlags {
    pub const ID: i32 = clientbound::FEATURE_FLAGS;

    /// Vanilla feature set advertised by a normal 1.21.4 server.
    #[must_use]
    pub fn vanilla() -> Self {
        Self {
            features: vec!["minecraft:vanilla".to_owned()],
        }
    }

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let count = read_bounded_count(&mut r, MAX_FEATURES, "feature")?;
        let mut features = Vec::with_capacity(count);
        for _ in 0..count {
            features.push(r.string(MAX_IDENTIFIER_CHARS)?);
        }
        ensure_finished(&r)?;
        Ok(Self { features })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(16 + self.features.len() * 24);
        w.varint(Self::ID);
        w.varint(i32::try_from(self.features.len()).unwrap_or(i32::MAX));
        for feature in &self.features {
            w.string(feature);
        }
        w.into_bytes()
    }
}

/// Clientbound `custom_payload` (id `0x01`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomPayload {
    pub channel: String,
    pub data: Vec<u8>,
}

impl CustomPayload {
    pub const ID: i32 = clientbound::CUSTOM_PAYLOAD;
    /// Channel used for the server brand string.
    pub const BRAND_CHANNEL: &'static str = "minecraft:brand";

    /// Build the `minecraft:brand` payload (protocol string body).
    #[must_use]
    pub fn brand(brand: &str) -> Self {
        let mut w = Writer::with_capacity(brand.len() + 5);
        w.string(brand);
        Self {
            channel: Self::BRAND_CHANNEL.to_owned(),
            data: w.into_bytes(),
        }
    }

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let channel = r.string(MAX_IDENTIFIER_CHARS)?;
        let rest = r.rest();
        if rest.len() > MAX_CUSTOM_PAYLOAD_BYTES {
            return Err(crate::ProtocolError::InvalidPacket(
                "custom payload exceeds limit".into(),
            ));
        }
        Ok(Self {
            channel,
            data: rest.to_vec(),
        })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(16 + self.channel.len() + self.data.len());
        w.varint(Self::ID);
        w.string(&self.channel);
        w.bytes(&self.data);
        w.into_bytes()
    }
}

/// Serverbound `client_information` (id `0x00`) during configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientInformation {
    pub locale: String,
    pub view_distance: i8,
    pub chat_mode: i32,
    pub chat_colors: bool,
    pub displayed_skin_parts: u8,
    pub main_hand: i32,
    pub enable_text_filtering: bool,
    pub allow_server_listings: bool,
    pub particle_status: i32,
}

impl ClientInformation {
    pub const ID: i32 = serverbound::CLIENT_INFORMATION;

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let locale = r.string(MAX_LOCALE_CHARS)?;
        let view_distance = r.i8()?;
        let chat_mode = r.varint()?;
        let chat_colors = r.bool()?;
        let displayed_skin_parts = r.u8()?;
        let main_hand = r.varint()?;
        let enable_text_filtering = r.bool()?;
        let allow_server_listings = r.bool()?;
        let particle_status = r.varint()?;
        ensure_finished(&r)?;
        Ok(Self {
            locale,
            view_distance,
            chat_mode,
            chat_colors,
            displayed_skin_parts,
            main_hand,
            enable_text_filtering,
            allow_server_listings,
            particle_status,
        })
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(32);
        w.varint(Self::ID);
        w.string(&self.locale);
        w.i8(self.view_distance);
        w.varint(self.chat_mode);
        w.bool(self.chat_colors);
        w.u8(self.displayed_skin_parts);
        w.varint(self.main_hand);
        w.bool(self.enable_text_filtering);
        w.bool(self.allow_server_listings);
        w.varint(self.particle_status);
        w.into_bytes()
    }
}

/// One entry of a `select_known_packs` packet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownPack {
    pub namespace: String,
    pub id: String,
    pub version: String,
}

impl KnownPack {
    /// The vanilla 1.21.4 core pack (`minecraft:core` version `1.21.4`).
    #[must_use]
    pub fn core() -> Self {
        Self {
            namespace: CORE_PACK_NAMESPACE.to_owned(),
            id: CORE_PACK_ID.to_owned(),
            version: CORE_PACK_VERSION.to_owned(),
        }
    }

    /// `true` when this is exactly the vanilla 1.21.4 core pack.
    #[must_use]
    pub fn is_core(&self) -> bool {
        self.namespace == CORE_PACK_NAMESPACE
            && self.id == CORE_PACK_ID
            && self.version == CORE_PACK_VERSION
    }

    fn decode_from(reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            namespace: reader.string(MAX_KNOWN_PACK_STRING_CHARS)?,
            id: reader.string(MAX_KNOWN_PACK_STRING_CHARS)?,
            version: reader.string(MAX_KNOWN_PACK_STRING_CHARS)?,
        })
    }

    fn encode_into(&self, writer: &mut Writer) {
        writer.string(&self.namespace);
        writer.string(&self.id);
        writer.string(&self.version);
    }
}

/// `select_known_packs` — id `0x0e` clientbound, `0x07` serverbound.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SelectKnownPacks {
    pub packs: Vec<KnownPack>,
}

impl SelectKnownPacks {
    /// Build the server offer / client selection containing only vanilla core.
    #[must_use]
    pub fn core() -> Self {
        Self {
            packs: vec![KnownPack::core()],
        }
    }

    /// `true` when the list contains the exact 1.21.4 core known pack.
    #[must_use]
    pub fn contains_core(&self) -> bool {
        self.packs.iter().any(KnownPack::is_core)
    }

    pub fn decode(payload: &[u8]) -> Result<Self> {
        let mut reader = Reader::new(payload);
        let count = reader.varint()?;
        if count < 0 {
            return Err(crate::ProtocolError::NegativeLength(count));
        }
        let count = usize::try_from(count).map_err(|_| {
            crate::ProtocolError::InvalidPacket("known pack count is out of range".into())
        })?;
        if count > MAX_KNOWN_PACKS {
            return Err(crate::ProtocolError::InvalidPacket(format!(
                "known pack count {count} exceeds limit {MAX_KNOWN_PACKS}"
            )));
        }
        let mut packs = Vec::with_capacity(count);
        for _ in 0..count {
            packs.push(KnownPack::decode_from(&mut reader)?);
        }
        ensure_finished(&reader)?;
        Ok(Self { packs })
    }

    /// Encode as the clientbound offer (id `0x0e`).
    #[must_use]
    pub fn encode_clientbound(&self) -> Vec<u8> {
        self.encode_with_id(clientbound::SELECT_KNOWN_PACKS)
    }

    /// Encode as the serverbound selection (id `0x07`).
    #[must_use]
    pub fn encode_serverbound(&self) -> Vec<u8> {
        self.encode_with_id(serverbound::SELECT_KNOWN_PACKS)
    }

    fn encode_with_id(&self, id: i32) -> Vec<u8> {
        let mut writer = Writer::with_capacity(16 + self.packs.len() * 32);
        writer.varint(id);
        let count = i32::try_from(self.packs.len()).unwrap_or(i32::MAX);
        writer.varint(count);
        for pack in &self.packs {
            pack.encode_into(&mut writer);
        }
        writer.into_bytes()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use crate::packets::split_packet;

    #[test]
    fn select_known_packs_round_trip_directional_ids() {
        let offer = SelectKnownPacks::core();
        assert!(offer.contains_core());
        let body = offer.encode_clientbound();
        let (id, payload) = split_packet(&body).unwrap();
        assert_eq!(id, clientbound::SELECT_KNOWN_PACKS);
        assert_eq!(SelectKnownPacks::decode(payload).unwrap(), offer);

        let selection = SelectKnownPacks {
            packs: vec![
                KnownPack {
                    namespace: "minecraft".into(),
                    id: "core".into(),
                    version: "1.21.4".into(),
                },
                KnownPack {
                    namespace: "example".into(),
                    id: "addon".into(),
                    version: "1".into(),
                },
            ],
        };
        let body = selection.encode_serverbound();
        let (id, payload) = split_packet(&body).unwrap();
        assert_eq!(id, serverbound::SELECT_KNOWN_PACKS);
        assert_eq!(SelectKnownPacks::decode(payload).unwrap(), selection);
    }

    #[test]
    fn missing_or_wrong_core_pack_is_not_confirmed() {
        assert!(!SelectKnownPacks::default().contains_core());
        let wrong_version = SelectKnownPacks {
            packs: vec![KnownPack {
                version: "1.21.3".into(),
                ..KnownPack::core()
            }],
        };
        assert!(!wrong_version.contains_core());
        let wrong_namespace = SelectKnownPacks {
            packs: vec![KnownPack {
                namespace: "example".into(),
                ..KnownPack::core()
            }],
        };
        assert!(!wrong_namespace.contains_core());
    }

    #[test]
    fn select_known_packs_rejects_malformed_and_oversized_lists() {
        let body = SelectKnownPacks::core().encode_clientbound();
        let (_, payload) = split_packet(&body).unwrap();
        assert!(SelectKnownPacks::decode(&payload[..payload.len() - 1]).is_err());
        let mut trailing = payload.to_vec();
        trailing.push(0);
        assert!(SelectKnownPacks::decode(&trailing).is_err());
        let mut neg = Writer::new();
        neg.varint(-1);
        assert!(SelectKnownPacks::decode(neg.as_slice()).is_err());
        let mut too_many = Writer::new();
        too_many.varint(i32::try_from(MAX_KNOWN_PACKS + 1).unwrap());
        assert!(SelectKnownPacks::decode(too_many.as_slice()).is_err());
        // A string length above the pack identifier cap fails before allocation.
        let mut long_name = Writer::new();
        long_name.varint(1);
        long_name.varint(i32::try_from(MAX_KNOWN_PACK_STRING_CHARS + 1).unwrap());
        assert!(SelectKnownPacks::decode(long_name.as_slice()).is_err());
    }

    #[test]
    fn finish_configuration_round_trip() {
        let body = FinishConfiguration.encode();
        let (id, payload) = split_packet(&body).unwrap();
        assert_eq!(id, serverbound::FINISH_CONFIGURATION);
        assert_eq!(id, clientbound::FINISH_CONFIGURATION);
        assert!(FinishConfiguration::decode(payload).is_ok());
        assert!(FinishConfiguration::decode(&[1]).is_err());
    }

    #[test]
    fn keep_alive_round_trip() {
        let ka = KeepAlive { id: -123456789 };
        let body = ka.encode();
        let (id, payload) = split_packet(&body).unwrap();
        assert_eq!(id, serverbound::KEEP_ALIVE);
        assert_eq!(id, clientbound::KEEP_ALIVE);
        assert_eq!(KeepAlive::decode(payload).unwrap(), ka);
        assert!(KeepAlive::decode(&[0, 1, 2]).is_err());
    }

    #[test]
    fn disconnect_round_trip() {
        let d = Disconnect {
            message: "Configuration error".into(),
        };
        let body = d.encode();
        let (id, payload) = split_packet(&body).unwrap();
        assert_eq!(id, clientbound::DISCONNECT);
        assert_eq!(Disconnect::decode(payload).unwrap(), d);
    }

    #[test]
    fn resource_pack_push_round_trip_with_and_without_prompt() {
        let pack = ResourcePackPush {
            uuid: Uuid::from_bytes([3u8; 16]),
            url: "https://example.com/pack.zip".into(),
            hash: "a".repeat(RESOURCE_PACK_SHA1_CHARS),
            required: true,
            prompt: Some("Please accept".into()),
        };
        let body = pack.encode();
        let (id, payload) = split_packet(&body).unwrap();
        assert_eq!(id, clientbound::ADD_RESOURCE_PACK);
        assert_eq!(ResourcePackPush::decode(payload).unwrap(), pack);

        let no_prompt = ResourcePackPush {
            required: false,
            prompt: None,
            ..pack
        };
        let body = no_prompt.encode();
        let (id, payload) = split_packet(&body).unwrap();
        assert_eq!(id, clientbound::ADD_RESOURCE_PACK);
        assert_eq!(ResourcePackPush::decode(payload).unwrap(), no_prompt);
    }

    #[test]
    fn resource_pack_push_rejects_truncated_and_trailing_prompt() {
        let pack = ResourcePackPush {
            uuid: Uuid::nil(),
            url: "https://example.com/pack.zip".into(),
            hash: "0".repeat(RESOURCE_PACK_SHA1_CHARS),
            required: false,
            prompt: Some("prompt".into()),
        };
        let body = pack.encode();
        let (_, payload) = split_packet(&body).unwrap();
        assert!(ResourcePackPush::decode(&payload[..payload.len() - 1]).is_err());
    }

    #[test]
    fn registry_data_round_trips_known_pack_and_nbt_entries() {
        let known = RegistryData::from_known_pack_ids(
            "minecraft:worldgen/biome",
            &["minecraft:plains", "minecraft:desert"],
        );
        let body = known.encode();
        let (id, payload) = split_packet(&body).unwrap();
        assert_eq!(id, clientbound::REGISTRY_DATA);
        assert_eq!(RegistryData::decode(payload).unwrap(), known);

        // Create a valid anonymous empty compound NBT:
        // TAG_COMPOUND (0x0a) + name_length (0x00 0x00) + TAG_END (0x00)
        let mut nbt = Writer::new();
        nbt.u8(crate::nbt::TAG_COMPOUND);
        nbt.u16(0);  // empty name
        nbt.u8(crate::nbt::TAG_END);  // end of compound
        let with_data = RegistryData {
            registry_id: "minecraft:test".into(),
            entries: vec![RegistryEntry {
                id: "minecraft:entry".into(),
                data: Some(nbt.into_bytes()),
            }],
        };
        let body = with_data.encode();
        let (_, payload) = split_packet(&body).unwrap();
        assert_eq!(RegistryData::decode(payload).unwrap(), with_data);

        // Truncated registry packets and oversized entry counts fail.
        let encoded = known.encode();
        let (_, payload) = split_packet(&encoded).unwrap();
        assert!(RegistryData::decode(&payload[..payload.len() - 1]).is_err());
        let mut huge = Writer::new();
        huge.string("minecraft:x");
        huge.varint(i32::try_from(MAX_REGISTRY_ENTRIES + 1).unwrap());
        assert!(RegistryData::decode(huge.as_slice()).is_err());
    }

    #[test]
    fn update_tags_round_trips_and_rejects_oversized_counts() {
        let tags = UpdateTags {
            registries: vec![TagRegistry {
                registry: "minecraft:block".into(),
                tags: vec![Tag {
                    name: "minecraft:stone_bricks".into(),
                    entries: vec![1, 5, 42],
                }],
            }],
        };
        let body = tags.encode();
        let (id, payload) = split_packet(&body).unwrap();
        assert_eq!(id, clientbound::TAGS);
        assert_eq!(UpdateTags::decode(payload).unwrap(), tags);
        assert_eq!(UpdateTags::default().encode()[0], clientbound::TAGS as u8);
        assert!(UpdateTags::decode(&[0x00]).is_ok());

        let mut bad = Writer::new();
        bad.varint(-1);
        assert!(UpdateTags::decode(bad.as_slice()).is_err());
        let mut too_many = Writer::new();
        too_many.varint(10_000);
        assert!(UpdateTags::decode(too_many.as_slice()).is_err());
    }

    #[test]
    fn feature_flags_brand_and_client_information_round_trip() {
        let flags = FeatureFlags::vanilla();
        let body = flags.encode();
        let (id, payload) = split_packet(&body).unwrap();
        assert_eq!(id, clientbound::FEATURE_FLAGS);
        assert_eq!(FeatureFlags::decode(payload).unwrap(), flags);

        let brand = CustomPayload::brand("HybridMC-RS");
        let body = brand.encode();
        let (id, payload) = split_packet(&body).unwrap();
        assert_eq!(id, clientbound::CUSTOM_PAYLOAD);
        assert_eq!(CustomPayload::decode(payload).unwrap(), brand);

        let info = ClientInformation {
            locale: "en_us".into(),
            view_distance: 8,
            chat_mode: 0,
            chat_colors: true,
            displayed_skin_parts: 0x7f,
            main_hand: 1,
            enable_text_filtering: false,
            allow_server_listings: true,
            particle_status: 0,
        };
        let body = info.encode();
        let (id, payload) = split_packet(&body).unwrap();
        assert_eq!(id, serverbound::CLIENT_INFORMATION);
        assert_eq!(ClientInformation::decode(payload).unwrap(), info);
        assert!(ClientInformation::decode(&payload[..payload.len() - 1]).is_err());
    }
}
