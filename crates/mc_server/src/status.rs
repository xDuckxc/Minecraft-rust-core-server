//! Server list ping JSON payload (Minecraft 1.21.4).

use mc_protocol::{GAME_VERSION, PROTOCOL_VERSION};
use serde::Serialize;

#[derive(Debug, Serialize)]
struct StatusReply<'a> {
    version: VersionInfo<'a>,
    players: PlayersInfo<'a>,
    description: Description<'a>,
    #[serde(rename = "enforcesSecureChat")]
    enforces_secure_chat: bool,
}

#[derive(Debug, Serialize)]
struct VersionInfo<'a> {
    name: &'a str,
    protocol: i32,
}

#[derive(Debug, Serialize)]
struct PlayersInfo<'a> {
    max: usize,
    online: usize,
    sample: &'a [SamplePlayer],
}

#[derive(Debug, Serialize)]
struct SamplePlayer {
    name: String,
    id: String,
}

#[derive(Debug, Serialize)]
struct Description<'a> {
    text: &'a str,
}

/// Build the JSON string returned in `Status Response`.
///
/// Serialization of this plain struct cannot fail; the fallback keeps the
/// function panic-free without `.unwrap()`.
#[must_use]
pub fn build_status_json(
    motd: &str,
    online: usize,
    max_players: usize,
    sample: &[(String, String)],
) -> String {
    let sample: Vec<SamplePlayer> = sample
        .iter()
        .map(|(name, id)| SamplePlayer {
            name: name.clone(),
            id: id.clone(),
        })
        .collect();
    let reply = StatusReply {
        version: VersionInfo {
            name: GAME_VERSION,
            protocol: PROTOCOL_VERSION,
        },
        players: PlayersInfo {
            max: max_players,
            online,
            sample: &sample,
        },
        description: Description { text: motd },
        enforces_secure_chat: false,
    };
    serde_json::to_string(&reply).unwrap_or_else(|_| "{}".to_owned())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn status_json_contains_required_fields() {
        let json = build_status_json("Hello", 3, 60, &[]);
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["version"]["name"], "1.21.4");
        assert_eq!(value["version"]["protocol"], 769);
        assert_eq!(value["players"]["max"], 60);
        assert_eq!(value["players"]["online"], 3);
        assert!(value["players"]["sample"].as_array().unwrap().is_empty());
        assert_eq!(value["description"]["text"], "Hello");
        assert_eq!(value["enforcesSecureChat"], false);
    }

    #[test]
    fn status_json_escapes_motd() {
        let json = build_status_json("a \"quoted\"\nline", 0, 60, &[]);
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["description"]["text"], "a \"quoted\"\nline");
    }
}
