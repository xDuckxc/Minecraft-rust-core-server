//! Persistent `server.env` configuration file support.
//!
//! The file is a bounded, shell-style `KEY=value` document stored under the
//! server data directory. Process environment variables always take
//! precedence over values stored here, so autoscaling platforms can still
//! override any setting at launch time.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use thiserror::Error;
use uuid::Uuid;

/// File name of the persistent configuration inside `SERVER_DATA_DIR`.
pub const CONFIG_FILE_NAME: &str = "server.env";
/// Hard cap on the configuration file size (1 MiB).
pub const MAX_CONFIG_FILE_BYTES: u64 = 1024 * 1024;
/// Keys that are bootstrap-only and may never be stored in `server.env`.
pub const RESERVED_FILE_KEYS: &[&str] = &["SERVER_DATA_DIR", "HYBRIDMC_CONFIG_FILE"];

/// Errors while reading, parsing or updating the configuration file.
#[derive(Debug, Error)]
pub enum ConfigFileError {
    #[error("configuration file i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid configuration file: {0}")]
    Invalid(String),
}

/// Curated initial `server.env` written by `init` / `up`.
///
/// Every line is a comment so binary defaults stay in effect until an operator
/// edits the file or uses `mc_server config set`.
pub const DEFAULT_CONFIG_TEMPLATE: &str = "\
# HybridMC-RS persistent configuration (KEY=value, one per line).
# Process environment variables override values in this file.
# Manage from the CLI, for example:
#   hybridmc config list
#   hybridmc config set MOTD \"My HybridMC Server\"
#   hybridmc config set ONLINE_MODE true
#   hybridmc config unset MOTD
#
# Common settings:
# SERVER_HOST=0.0.0.0
# SERVER_PORT=25565
# MOTD=HybridMC-RS
# MAX_PLAYERS=60
# MAX_CONNECTIONS=128
# ONLINE_MODE=false
# WORLD_NAME=world
# ANALYSIS_ENABLED=true
# ANALYSIS_INTERVAL_SECS=30
# STANDBY_IDLE_SECS=120
# RESOURCE_PACK_PUBLIC_URL=https://play.example.com:25566
#
# Content layout (managed by `plugin`, `datapack`, `resourcepack`, `world`):
#   plugins/*.jar
#   resourcepacks/*.zip
#   worlds/<name>/             (WORLD_NAME selects the active world)
#   world/datapacks/*.zip      (datapacks for the default `world`)
";

/// Validate the lexical syntax of an environment key.
pub fn validate_key_syntax(key: &str) -> Result<(), ConfigFileError> {
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return Err(ConfigFileError::Invalid("empty key".into()));
    };
    if !first.is_ascii_uppercase() {
        return Err(ConfigFileError::Invalid(format!(
            "key {key:?} must start with an uppercase ASCII letter"
        )));
    }
    if !chars.all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_') {
        return Err(ConfigFileError::Invalid(format!(
            "key {key:?} may only contain uppercase ASCII letters, digits and '_'"
        )));
    }
    if key.len() > 64 {
        return Err(ConfigFileError::Invalid(format!(
            "key {key:?} is longer than 64 characters"
        )));
    }
    Ok(())
}

/// `true` for keys that are bootstrap-only and cannot be written to the file.
#[must_use]
pub fn is_reserved_key(key: &str) -> bool {
    RESERVED_FILE_KEYS.contains(&key)
}

/// Parse the contents of a `server.env` file.
pub fn parse_text(text: &str) -> Result<BTreeMap<String, String>, ConfigFileError> {
    let mut values = BTreeMap::new();
    for (index, raw_line) in text.lines().enumerate() {
        let line_number = index.saturating_add(1);
        let line = raw_line.trim_end_matches('\r').trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let assignment = line
            .strip_prefix("export ")
            .map(str::trim_start)
            .unwrap_or(line);
        let Some((raw_key, raw_value)) = assignment.split_once('=') else {
            return Err(ConfigFileError::Invalid(format!(
                "line {line_number}: expected KEY=value"
            )));
        };
        let key = raw_key.trim();
        validate_key_syntax(key)
            .map_err(|err| ConfigFileError::Invalid(format!("line {line_number}: {err}")))?;
        if is_reserved_key(key) {
            return Err(ConfigFileError::Invalid(format!(
                "line {line_number}: {key} is bootstrap-only; set it in the process environment"
            )));
        }
        if values.contains_key(key) {
            return Err(ConfigFileError::Invalid(format!(
                "line {line_number}: duplicate key {key}"
            )));
        }
        let value = parse_value(raw_value.trim())
            .map_err(|err| ConfigFileError::Invalid(format!("line {line_number}: {key}: {err}")))?;
        values.insert(key.to_owned(), value);
    }
    Ok(values)
}

fn parse_value(raw: &str) -> Result<String, String> {
    if raw.is_empty() {
        return Ok(String::new());
    }
    let mut chars = raw.chars();
    let Some(first) = chars.next() else {
        return Ok(String::new());
    };
    if first == '\'' {
        if raw.len() < 2 || !raw.ends_with('\'') {
            return Err("unterminated single-quoted value".into());
        }
        let inner_end = raw.len().saturating_sub(1);
        return raw
            .get(1..inner_end)
            .map(str::to_owned)
            .ok_or_else(|| "invalid quoted value".into());
    }
    if first == '"' {
        if raw.len() < 2 || !raw.ends_with('"') {
            return Err("unterminated double-quoted value".into());
        }
        let mut out = String::new();
        let mut escaped = false;
        let mut closed = false;
        for (offset, ch) in raw.char_indices().skip(1) {
            if closed {
                return Err("unexpected characters after closing quote".into());
            }
            if escaped {
                match ch {
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    other => {
                        out.push('\\');
                        out.push(other);
                    }
                }
                escaped = false;
                continue;
            }
            if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                if offset != inner_end_index(raw) {
                    return Err("unexpected characters after closing quote".into());
                }
                closed = true;
            } else {
                out.push(ch);
            }
        }
        if escaped {
            return Err("unterminated escape sequence".into());
        }
        if !closed {
            return Err("unterminated double-quoted value".into());
        }
        return Ok(out);
    }
    if raw.contains('\0') {
        return Err("value contains a NUL byte".into());
    }
    Ok(raw.to_owned())
}

fn inner_end_index(raw: &str) -> usize {
    raw.len().saturating_sub(1)
}

/// Format a value for safe round-tripping through [`parse_text`].
pub fn format_value(value: &str) -> Result<String, ConfigFileError> {
    if value.contains('\0') {
        return Err(ConfigFileError::Invalid(
            "value must not contain a NUL byte".into(),
        ));
    }
    let needs_quotes = value.is_empty()
        || value.starts_with(char::is_whitespace)
        || value.ends_with(char::is_whitespace)
        || value.starts_with('"')
        || value.starts_with('\'')
        || value.contains(['\n', '\r', '\t']);
    if !needs_quotes {
        return Ok(value.to_owned());
    }
    let mut out = String::with_capacity(value.len().saturating_add(2));
    out.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    Ok(out)
}

/// Read and parse `path` with a strict size cap. A missing file is empty.
pub fn read(path: &Path) -> Result<BTreeMap<String, String>, ConfigFileError> {
    let text = read_bounded(path)?;
    parse_text(&text)
}

/// Read a UTF-8 text file, rejecting files larger than [`MAX_CONFIG_FILE_BYTES`].
pub fn read_bounded(path: &Path) -> Result<String, ConfigFileError> {
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(String::new()),
        Err(err) => return Err(ConfigFileError::Io(err)),
    };
    if metadata.len() > MAX_CONFIG_FILE_BYTES {
        return Err(ConfigFileError::Invalid(format!(
            "file is larger than {} bytes",
            MAX_CONFIG_FILE_BYTES
        )));
    }
    let bytes = fs::read(path)?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_CONFIG_FILE_BYTES {
        return Err(ConfigFileError::Invalid(format!(
            "file is larger than {} bytes",
            MAX_CONFIG_FILE_BYTES
        )));
    }
    String::from_utf8(bytes).map_err(|_| ConfigFileError::Invalid("file is not valid UTF-8".into()))
}

fn line_key(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let assignment = trimmed
        .strip_prefix("export ")
        .map(str::trim_start)
        .unwrap_or(trimmed);
    let (key, _) = assignment.split_once('=')?;
    Some(key.trim())
}

/// Apply a batch of key updates atomically while preserving comments and
/// unrelated entries. `None` removes the key.
pub fn update(path: &Path, updates: &[(String, Option<String>)]) -> Result<(), ConfigFileError> {
    let existing = read_bounded(path)?;
    let mut lines: Vec<String> = existing
        .lines()
        .map(|line| line.trim_end_matches('\r').to_owned())
        .collect();

    for (key, value) in updates {
        validate_key_syntax(key)?;
        if is_reserved_key(key) {
            return Err(ConfigFileError::Invalid(format!(
                "{key} is bootstrap-only; set it in the process environment"
            )));
        }
        if let Some(value) = value {
            if value.contains('\0') {
                return Err(ConfigFileError::Invalid(format!(
                    "{key}: value must not contain a NUL byte"
                )));
            }
        }
        let replacement = match value {
            Some(value) => Some(format!("{key}={}", format_value(value)?)),
            None => None,
        };

        let mut replaced = false;
        let mut next_lines = Vec::with_capacity(lines.len().saturating_add(1));
        for line in lines {
            if line_key(&line) == Some(key.as_str()) {
                if let Some(replacement) = &replacement {
                    if !replaced {
                        next_lines.push(replacement.clone());
                        replaced = true;
                    }
                }
            } else {
                next_lines.push(line);
            }
        }
        if let Some(replacement) = replacement {
            if !replaced {
                next_lines.push(replacement);
            }
        }
        lines = next_lines;
    }

    let mut rendered = String::new();
    for line in &lines {
        rendered.push_str(line);
        rendered.push('\n');
    }
    write_atomic(path, &rendered)
}

/// Atomically replace `path` with `contents` (temp file + rename, mode 0600).
pub fn write_atomic(path: &Path, contents: &str) -> Result<(), ConfigFileError> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    if let Some(parent) = parent {
        fs::create_dir_all(parent)?;
    }
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(CONFIG_FILE_NAME);
    let temp_name = format!(".{file_name}.tmp-{}-{}", std::process::id(), Uuid::new_v4());
    let temp_path = parent
        .map(|parent| parent.join(&temp_name))
        .unwrap_or_else(|| PathBuf::from(&temp_name));

    let result = (|| -> Result<(), ConfigFileError> {
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temp_path)?;
        file.write_all(contents.as_bytes())?;
        file.sync_all()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&temp_path, fs::Permissions::from_mode(0o600))?;
        }
        fs::rename(&temp_path, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp_path);
    }
    result
}

/// Create the default commented config file when it does not exist yet.
pub fn ensure_template(path: &Path) -> Result<bool, ConfigFileError> {
    if path.exists() {
        return Ok(false);
    }
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)?;
    }
    write_atomic(path, DEFAULT_CONFIG_TEMPLATE)?;
    Ok(true)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hybridmc-cfg-{label}-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parses_comments_quotes_export_and_empty_values() {
        let parsed = parse_text(
            "\
# comment
MOTD=Hello Thailand
export ANALYSIS_ENABLED=false
QUOTED=\" spaced # value \" # not a comment after quote? no: full value must be quoted
",
        );
        assert!(
            parsed.is_err(),
            "trailing text after a quoted value must fail"
        );

        let parsed = parse_text(
            "\
# comment
MOTD=Hello Thailand
export ANALYSIS_ENABLED=false
QUOTED=\"spaced # value\"
SINGLE='literal \\n text'
EMPTY=
WITH_HASH=value # kept literally
",
        )
        .unwrap();
        assert_eq!(
            parsed.get("MOTD").map(String::as_str),
            Some("Hello Thailand")
        );
        assert_eq!(
            parsed.get("ANALYSIS_ENABLED").map(String::as_str),
            Some("false")
        );
        assert_eq!(
            parsed.get("QUOTED").map(String::as_str),
            Some("spaced # value")
        );
        assert_eq!(
            parsed.get("SINGLE").map(String::as_str),
            Some("literal \\n text")
        );
        assert_eq!(parsed.get("EMPTY").map(String::as_str), Some(""));
        assert_eq!(
            parsed.get("WITH_HASH").map(String::as_str),
            Some("value # kept literally")
        );
    }

    #[test]
    fn rejects_duplicates_reserved_keys_and_bad_lines() {
        assert!(parse_text("A=1\nA=2\n").is_err());
        assert!(parse_text("SERVER_DATA_DIR=/tmp/x\n").is_err());
        assert!(parse_text("HYBRIDMC_CONFIG_FILE=/tmp/x\n").is_err());
        assert!(parse_text("not an assignment\n").is_err());
        assert!(parse_text("lower=value\n").is_err());
        assert!(parse_text("A=\"unterminated\n").is_err());
    }

    #[test]
    fn values_round_trip_through_format_and_parse() {
        for value in [
            "HybridMC-RS",
            "Hello Thailand",
            "  padded  ",
            "say \"hello\"",
            "single'quote",
            "line\nbreak",
            "tab\there",
            "back\\slash",
            "",
        ] {
            let formatted = format_value(value).unwrap();
            let line = format!("TEST_KEY={formatted}\n");
            let parsed = parse_text(&line).unwrap();
            assert_eq!(parsed.get("TEST_KEY").map(String::as_str), Some(value));
        }
    }

    #[test]
    fn update_preserves_comments_and_is_atomic() {
        let dir = temp_dir("update");
        let path = dir.join("server.env");
        fs::write(&path, "# header\nMOTD=Old\nANALYSIS_ENABLED=true\n").unwrap();

        update(
            &path,
            &[
                ("MOTD".to_owned(), Some("New Motd".to_owned())),
                ("WORLD_NAME".to_owned(), Some("survival".to_owned())),
                ("ANALYSIS_ENABLED".to_owned(), None),
                ("MAX_PLAYERS".to_owned(), Some("40".to_owned())),
            ],
        )
        .unwrap();
        let parsed = read(&path).unwrap();
        assert_eq!(parsed.get("MOTD").map(String::as_str), Some("New Motd"));
        assert_eq!(
            parsed.get("WORLD_NAME").map(String::as_str),
            Some("survival")
        );
        assert_eq!(parsed.get("MAX_PLAYERS").map(String::as_str), Some("40"));
        assert!(!parsed.contains_key("ANALYSIS_ENABLED"));
        let raw = fs::read_to_string(&path).unwrap();
        assert!(raw.starts_with("# header\n"));
        assert!(raw.contains("MOTD=New Motd\n"));

        update(&path, &[("MAX_PLAYERS".to_owned(), None)]).unwrap();
        assert!(!read(&path).unwrap().contains_key("MAX_PLAYERS"));
        assert!(update(&path, &[("SERVER_DATA_DIR".to_owned(), Some("/x".into()))]).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn template_is_valid_and_missing_file_is_empty() {
        let dir = temp_dir("template");
        let path = dir.join("server.env");
        assert!(read(&path).unwrap().is_empty());
        assert!(ensure_template(&path).unwrap());
        assert!(!ensure_template(&path).unwrap());
        assert!(read(&path).unwrap().is_empty());
        assert!(parse_text(DEFAULT_CONFIG_TEMPLATE).unwrap().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn written_file_uses_private_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_dir("perms");
        let path = dir.join("server.env");
        write_atomic(&path, "MOTD=Private\n").unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let _ = fs::remove_dir_all(&dir);
    }
}
