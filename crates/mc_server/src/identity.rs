//! Offline-mode identity helpers (vanilla-compatible name-based UUIDs).

use md5::{Digest, Md5};
use uuid::Uuid;

/// Returns `true` when `username` is a legal offline-mode name.
///
/// Vanilla allows 1–16 ASCII letters, digits and underscores.
#[must_use]
pub fn is_valid_username(username: &str) -> bool {
    !username.is_empty()
        && username.len() <= 16
        && username
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Computes the vanilla offline UUID: `UUID.nameUUIDFromBytes("OfflinePlayer:" + name)`.
#[must_use]
pub fn offline_uuid(username: &str) -> Uuid {
    let mut hasher = Md5::new();
    hasher.update(b"OfflinePlayer:");
    hasher.update(username.as_bytes());
    let digest = hasher.finalize();
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest);
    // Set version 3 (name-based MD5) and the IETF variant bits.
    if let Some(byte) = bytes.get_mut(6) {
        *byte = (*byte & 0x0f) | 0x30;
    }
    if let Some(byte) = bytes.get_mut(8) {
        *byte = (*byte & 0x3f) | 0x80;
    }
    Uuid::from_bytes(bytes)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn matches_vanilla_offline_uuids() {
        assert_eq!(
            offline_uuid("Notch").to_string(),
            "b50ad385-829d-3141-a216-7e7d7539ba7f"
        );
        assert_eq!(
            offline_uuid("Steve").to_string(),
            "5627dd98-e6be-3c21-b8a8-e92344183641"
        );
        assert_eq!(
            offline_uuid("Alex").to_string(),
            "36532b5e-c442-3dbb-a24c-c7e55d0f979a"
        );
        assert_eq!(offline_uuid("Notch").get_version_num(), 3);
    }

    #[test]
    fn username_rules() {
        assert!(is_valid_username("Steve"));
        assert!(is_valid_username("a_b_123"));
        assert!(is_valid_username(&"a".repeat(16)));
        assert!(!is_valid_username(""));
        assert!(!is_valid_username(&"a".repeat(17)));
        assert!(!is_valid_username("has space"));
        assert!(!is_valid_username("bad-name"));
        assert!(!is_valid_username("สมชาย"));
    }
}
