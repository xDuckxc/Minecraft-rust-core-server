use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use sha1::{Digest, Sha1};
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn temp_data(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hybridmc-cli-{label}-{}", Uuid::new_v4()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn run_with_env(data_dir: &Path, args: &[&str], extra_env: &[(&str, &str)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_mc_server"));
    command
        .args(args)
        .env_clear()
        .env("SERVER_DATA_DIR", data_dir)
        .env("RUST_LOG", "error");
    for (key, value) in extra_env {
        command.env(key, value);
    }
    command.output().unwrap()
}

fn run(data_dir: &Path, args: &[&str]) -> Output {
    run_with_env(data_dir, args, &[])
}

fn stdout_of(output: &Output) -> String {
    assert!(
        output.status.success(),
        "command failed: status={:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn assert_fails_with(output: &Output, needle: &str) {
    assert!(
        !output.status.success(),
        "expected failure, got success:\n{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(needle),
        "expected {needle:?} in stderr, got:\n{stderr}"
    );
}

fn write_zip(path: &Path, entries: &[(&str, &[u8])]) {
    let file = File::create(path).unwrap();
    let mut writer = ZipWriter::new(file);
    let options = SimpleFileOptions::default();
    for (name, bytes) in entries {
        if name.ends_with('/') {
            writer.add_directory(*name, options).unwrap();
        } else {
            writer.start_file(*name, options).unwrap();
            writer.write_all(bytes).unwrap();
        }
    }
    writer.finish().unwrap();
}

fn sha1_hex(path: &Path) -> String {
    let bytes = fs::read(path).unwrap();
    let digest = Sha1::digest(&bytes);
    let mut out = String::new();
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

const PACK_META: &[u8] = br#"{"pack":{"pack_format":15,"description":"test"}}"#;
const PLUGIN_YML: &[u8] = b"name: TestPlugin\nversion: 1.0\nmain: com.example.TestPlugin\n";

#[test]
fn init_and_config_workflow() {
    let data = temp_data("config");

    let out = stdout_of(&run(&data, &["init"]));
    assert!(out.contains("Initialized HybridMC-RS data layout"));
    assert!(out.contains("created from template"));
    assert!(data.join("server.env").is_file());
    for dir in ["world", "worlds", "plugins", "resourcepacks"] {
        assert!(data.join(dir).is_dir(), "missing {dir}");
    }
    let template = fs::read_to_string(data.join("server.env")).unwrap();
    assert!(template.contains("# Common settings:"));

    let out = stdout_of(&run(&data, &["config", "path"]));
    assert_eq!(out.trim(), data.join("server.env").to_string_lossy());

    stdout_of(&run(&data, &["config", "set", "MOTD", "Hello Thailand"]));
    let out = stdout_of(&run(&data, &["config", "get", "MOTD"]));
    assert_eq!(out.trim(), "Hello Thailand");
    let out = stdout_of(&run(&data, &["config", "show"]));
    assert!(out.contains("MOTD=Hello Thailand\n"));
    let out = stdout_of(&run(&data, &["config", "list"]));
    assert!(out.contains("MOTD"));
    assert!(out.contains("Hello Thailand"));
    assert!(out.contains("[file]"));
    assert!(out.contains("MAX_PLAYERS"));
    assert!(out.contains("[default]"));

    // Process environment overrides the file.
    let out = stdout_of(&run_with_env(
        &data,
        &["config", "get", "MOTD"],
        &[("MOTD", "FromPlatform")],
    ));
    assert_eq!(out.trim(), "FromPlatform");
    let out = stdout_of(&run_with_env(
        &data,
        &["config", "list"],
        &[("MOTD", "FromPlatform")],
    ));
    let motd_line = out
        .lines()
        .find(|line| line.trim_start().starts_with("MOTD "))
        .unwrap();
    assert!(motd_line.contains("FromPlatform"));
    assert!(motd_line.contains("[env]"));

    // PORT is shown as the SERVER_PORT fallback source.
    let out = stdout_of(&run_with_env(
        &data,
        &["config", "get", "SERVER_PORT"],
        &[("PORT", "8080")],
    ));
    assert_eq!(out.trim(), "8080");

    // KEY=VALUE form and quoting round-trip.
    stdout_of(&run(&data, &["config", "set", "MOTD=Spaced  Value"]));
    let out = stdout_of(&run(&data, &["config", "get", "MOTD"]));
    assert_eq!(out.trim(), "Spaced  Value");
    stdout_of(&run(&data, &["config", "unset", "MOTD"]));
    let out = stdout_of(&run(&data, &["config", "get", "MOTD"]));
    assert_eq!(out.trim(), "HybridMC-RS");

    assert_fails_with(
        &run(&data, &["config", "set", "SERVER_PORT", "99999"]),
        "SERVER_PORT",
    );
    assert_fails_with(
        &run(&data, &["config", "set", "BOGUS", "1"]),
        "unknown config key",
    );
    assert_fails_with(
        &run(
            &data,
            &["config", "set", "RESOURCE_PACK_PATH", "resourcepacks/x.zip"],
        ),
        "RESOURCE_PACK_SHA1",
    );
    assert_fails_with(
        &run(
            &data,
            &["config", "set", "RESOURCE_PACK_PATH", "../escape.zip"],
        ),
        "RESOURCE_PACK_PATH",
    );

    let _ = fs::remove_dir_all(&data);
}

#[test]
fn content_install_workflow() {
    let data = temp_data("content");
    stdout_of(&run(&data, &["init"]));
    let sources = temp_data("sources");

    // Plugins
    let plugin = sources.join("MyPlugin.jar");
    write_zip(
        &plugin,
        &[
            ("plugin.yml", PLUGIN_YML),
            ("com/example/TestPlugin.class", b"class"),
        ],
    );
    let plugin_arg = plugin.to_string_lossy().into_owned();
    let out = stdout_of(&run(&data, &["plugin", "add", &plugin_arg]));
    assert!(out.contains("Installed plugin MyPlugin"));
    assert!(data.join("plugins/MyPlugin.jar").is_file());
    let out = stdout_of(&run(&data, &["plugin", "list"]));
    assert!(out.contains("MyPlugin"));
    assert_fails_with(
        &run(&data, &["plugin", "add", &plugin_arg]),
        "already exists",
    );
    stdout_of(&run(
        &data,
        &["plugin", "add", &plugin_arg, "--force", "--name", "Renamed"],
    ));
    assert!(data.join("plugins/Renamed.jar").is_file());
    stdout_of(&run(&data, &["plugin", "remove", "Renamed"]));
    assert!(!data.join("plugins/Renamed.jar").exists());
    stdout_of(&run(&data, &["plugin", "remove", "MyPlugin.jar"]));
    assert_fails_with(&run(&data, &["plugin", "remove", "Missing"]), "not found");

    let bad_plugin = sources.join("Bad.jar");
    write_zip(&bad_plugin, &[("readme.txt", b"no descriptor")]);
    assert_fails_with(
        &run(&data, &["plugin", "add", &bad_plugin.to_string_lossy()]),
        "plugin.yml",
    );

    // Resource packs
    let pack = sources.join("Pack.zip");
    write_zip(
        &pack,
        &[("pack.mcmeta", PACK_META), ("assets/minecraft/a.txt", b"x")],
    );
    let pack_arg = pack.to_string_lossy().into_owned();
    let expected_sha = sha1_hex(&pack);
    let out = stdout_of(&run(
        &data,
        &[
            "resourcepack",
            "add",
            &pack_arg,
            "--enable",
            "--required",
            "--url",
            "https://play.example.com:25566",
            "--prompt",
            "Please accept",
        ],
    ));
    assert!(out.contains("Installed resource pack Pack"));
    assert!(out.contains("Enabled resource pack Pack"));
    assert!(out.contains("https://play.example.com:25566/resourcepacks/Pack.zip"));
    assert_eq!(
        stdout_of(&run(&data, &["config", "get", "RESOURCE_PACK_PATH"])).trim(),
        "resourcepacks/Pack.zip"
    );
    assert_eq!(
        stdout_of(&run(&data, &["config", "get", "RESOURCE_PACK_SHA1"])).trim(),
        expected_sha
    );
    assert_eq!(
        stdout_of(&run(&data, &["config", "get", "RESOURCE_PACK_REQUIRED"])).trim(),
        "true"
    );
    assert_eq!(
        stdout_of(&run(&data, &["config", "get", "RESOURCE_PACK_PROMPT"])).trim(),
        "Please accept"
    );
    let out = stdout_of(&run(&data, &["resourcepack", "list"]));
    assert!(out.contains("Pack"));
    assert!(out.contains("[active]"));
    assert_fails_with(&run(&data, &["resourcepack", "remove", "Pack"]), "active");
    stdout_of(&run(&data, &["resourcepack", "disable"]));
    let file_text = fs::read_to_string(data.join("server.env")).unwrap();
    assert!(!file_text.contains("RESOURCE_PACK_PATH="));
    assert!(!file_text.contains("RESOURCE_PACK_SHA1="));
    stdout_of(&run(&data, &["resourcepack", "remove", "Pack"]));
    assert!(!data.join("resourcepacks/Pack.zip").exists());
    assert_fails_with(
        &run(&data, &["resourcepack", "remove", "Pack"]),
        "not found",
    );

    // A pack without pack.mcmeta is rejected.
    let bad_pack = sources.join("BadPack.zip");
    write_zip(&bad_pack, &[("assets/a.txt", b"x")]);
    assert_fails_with(
        &run(&data, &["resourcepack", "add", &bad_pack.to_string_lossy()]),
        "pack.mcmeta",
    );

    // Datapacks
    let datapack = sources.join("MyData.zip");
    write_zip(
        &datapack,
        &[
            ("pack.mcmeta", PACK_META),
            ("data/test/functions/hi.mcfunction", b"say hi"),
        ],
    );
    let out = stdout_of(&run(
        &data,
        &["datapack", "add", &datapack.to_string_lossy()],
    ));
    assert!(out.contains("Installed datapack MyData"));
    assert!(data.join("world/datapacks/MyData.zip").is_file());
    let out = stdout_of(&run(&data, &["datapack", "list"]));
    assert!(out.contains("MyData"));
    stdout_of(&run(&data, &["datapack", "remove", "MyData"]));
    assert!(!data.join("world/datapacks/MyData.zip").exists());
    let out = stdout_of(&run(&data, &["datapack", "list"]));
    assert!(out.contains("No datapacks installed"));

    // Worlds
    let world_zip = sources.join("Adventure.zip");
    write_zip(
        &world_zip,
        &[
            ("Adventure/", b""),
            ("Adventure/level.dat", b"level"),
            ("Adventure/region/r.0.0.mca", b"region"),
        ],
    );
    let world_arg = world_zip.to_string_lossy().into_owned();
    let out = stdout_of(&run(
        &data,
        &["world", "import", &world_arg, "--name", "survival", "--use"],
    ));
    assert!(out.contains("Imported world survival"));
    assert!(out.contains("Active world set to survival"));
    assert!(data.join("worlds/survival/level.dat").is_file());
    assert_eq!(
        stdout_of(&run(&data, &["config", "get", "WORLD_NAME"])).trim(),
        "survival"
    );
    let out = stdout_of(&run(&data, &["world", "list"]));
    assert!(out.contains("* survival"));
    assert!(out.contains("level.dat present"));
    assert_fails_with(&run(&data, &["world", "remove", "survival"]), "active");
    stdout_of(&run(&data, &["world", "use", "world"]));
    assert_eq!(
        stdout_of(&run(&data, &["config", "get", "WORLD_NAME"])).trim(),
        "world"
    );
    stdout_of(&run(&data, &["world", "remove", "survival"]));
    assert!(!data.join("worlds/survival").exists());
    assert_fails_with(&run(&data, &["world", "use", "survival"]), "does not exist");

    // Datapacks target the active world.
    let out = stdout_of(&run(
        &data,
        &["datapack", "add", &datapack.to_string_lossy()],
    ));
    assert!(out.contains("into world world"));
    let out = stdout_of(&run(
        &data,
        &[
            "world", "import", &world_arg, "--name", "world", "--use", "--force",
        ],
    ));
    assert!(out.contains("replaced existing"));
    assert!(data.join("world/level.dat").is_file());

    let _ = fs::remove_dir_all(&data);
    let _ = fs::remove_dir_all(&sources);
}

#[test]
fn help_and_version_report_protocol_target() {
    let data = temp_data("help");
    let out = stdout_of(&run(&data, &["help"]));
    assert!(out.contains("USAGE:"));
    assert!(out.contains("resourcepack enable"));
    assert!(out.contains("world import"));
    assert!(out.contains("server.env"));
    let out = stdout_of(&run(&data, &["--version"]));
    assert!(out.contains("1.21.4"));
    assert!(out.contains("769"));
    let out = stdout_of(&run(&data, &["config", "--help"]));
    assert!(out.contains("USAGE:"));
    assert_fails_with(&run(&data, &["not-a-command"]), "unknown command");
    let _ = fs::remove_dir_all(&data);
}
