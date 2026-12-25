//! Command-line interface for one-command startup, configuration and content
//! installation.
//!
//! `mc_server up` starts the server after bootstrapping the data layout and
//! `server.env`. Management subcommands (`config`, `plugin`, `datapack`,
//! `resourcepack`, `world`, `init`) operate on the same data directory and run
//! their blocking filesystem work through `spawn_blocking` so the async runtime
//! and tick loop stay responsive.

use std::collections::BTreeMap;
use std::path::PathBuf;

use thiserror::Error;
use tracing::{info, warn};

use crate::config::{
    find_config_key, validate_world_name, ServerConfig, CONFIG_KEYS, DEFAULT_DATA_DIR,
    DEFAULT_WORLD_NAME,
};
use crate::config_file::{self, CONFIG_FILE_NAME};
use crate::content::{
    activate_resource_pack, import_world, install_datapack, install_plugin, install_resource_pack,
    list_datapacks, list_plugins, list_resource_packs, list_worlds, remove_datapack, remove_plugin,
    remove_resource_pack, remove_world, scan_content, ContentSummary, ServerLayout,
};
use crate::error::ServerError;
use crate::server::Server;

/// Short hint appended to CLI usage errors.
pub const USAGE_HINT: &str = "Run `hybridmc help` for usage.";

/// Errors surfaced by CLI parsing and execution.
#[derive(Debug, Error)]
pub enum CliError {
    #[error("{0}")]
    Usage(String),
    #[error("invalid configuration: {0}")]
    Config(String),
    #[error(transparent)]
    ConfigFile(#[from] config_file::ConfigFileError),
    #[error(transparent)]
    Content(#[from] crate::content::ContentError),
    #[error(transparent)]
    Server(#[from] ServerError),
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("server task failed: {0}")]
    Join(#[from] tokio::task::JoinError),
}

/// Paths a CLI invocation operates on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliContext {
    pub data_dir: PathBuf,
    pub config_path: PathBuf,
}

/// Parsed command-line invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invocation {
    pub ctx: CliContext,
    pub command: Command,
}

/// Supported CLI commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Serve,
    Init,
    Down,
    ConfigPath,
    ConfigList,
    ConfigGet {
        key: String,
    },
    ConfigSet {
        key: String,
        value: String,
    },
    ConfigUnset {
        key: String,
    },
    ConfigShow,
    PluginAdd {
        source: PathBuf,
        name: Option<String>,
        force: bool,
    },
    PluginList,
    PluginRemove {
        name: String,
    },
    DatapackAdd {
        source: PathBuf,
        world: Option<String>,
        name: Option<String>,
        force: bool,
    },
    DatapackList {
        world: Option<String>,
    },
    DatapackRemove {
        world: Option<String>,
        name: String,
    },
    ResourcePackAdd {
        source: PathBuf,
        name: Option<String>,
        force: bool,
        enable: bool,
        public_url: Option<String>,
        required: bool,
        prompt: Option<String>,
    },
    ResourcePackList,
    ResourcePackEnable {
        name: String,
        public_url: Option<String>,
        required: bool,
        prompt: Option<String>,
    },
    ResourcePackDisable,
    ResourcePackRemove {
        name: String,
    },
    WorldList,
    WorldImport {
        source: PathBuf,
        name: Option<String>,
        force: bool,
        use_world: bool,
    },
    WorldUse {
        name: String,
    },
    WorldRemove {
        name: String,
    },
    Help {
        topic: Option<String>,
    },
    Version,
}

/// Full CLI help text.
#[must_use]
pub fn help_text() -> &'static str {
    "\
HybridMC-RS command line interface

USAGE:
  hybridmc [GLOBAL OPTIONS] [COMMAND [ARGS...]]

  Running with no command is the same as `up`.

GLOBAL OPTIONS (before the command):
  --data-dir <DIR>   Server data directory (overrides SERVER_DATA_DIR; default /data)
  --config <FILE>    Config file path (overrides HYBRIDMC_CONFIG_FILE; default <data>/server.env)

STARTUP:
  up                 Prepare layout + server.env, then run the server in the foreground
  init               Create data directories and the commented server.env template
  down               Stop the Docker container (host wrapper; native mode runs foreground)

CONFIGURATION (`<data>/server.env`; process environment overrides the file):
  config path        Print the effective server.env path
  config list        List every known key with effective value and source
  config get <KEY>   Print one effective value
  config set <KEY> <VALUE>
  config set <KEY>=<VALUE>
  config unset <KEY>
  config show        Print the raw server.env file

PLUGINS (loaded by the embedded JVM when JVM_ENABLED=true):
  plugin add <FILE.jar> [--name NAME] [--force]
  plugin list
  plugin remove <NAME>

DATAPACKS (installed into the active world's datapacks/ directory):
  datapack add <FILE.zip|DIR> [--world NAME] [--name NAME] [--force]
  datapack list [--world NAME]
  datapack remove <NAME> [--world NAME]

RESOURCE PACKS (served by the built-in bounded HTTP server):
  resourcepack add <FILE.zip> [--name NAME] [--force] [--enable]
                   [--url PUBLIC_BASE_URL] [--required] [--prompt TEXT]
  resourcepack list
  resourcepack enable <NAME> [--url PUBLIC_BASE_URL] [--required] [--prompt TEXT]
  resourcepack disable
  resourcepack remove <NAME>

WORLDS (`world/` is the default; named worlds live in `worlds/<name>/`):
  world list
  world import <FILE.zip|DIR> [--name NAME] [--force] [--use]
  world use <NAME>
  world remove <NAME>

  help               Show this help
  version            Show version and protocol target

DATA LAYOUT (under SERVER_DATA_DIR):
  server.env                 Persistent key=value configuration
  plugins/*.jar              Bukkit/Paper plugins
  resourcepacks/*.zip        Resource pack zips
  world/                     Default world (setting + datapacks/)
  worlds/<name>/             Named imported worlds
  analysis/latest.json       Periodic performance report

EXAMPLES:
  ./hybridmc up
  ./hybridmc config set MOTD \"My HybridMC Server\"
  ./hybridmc plugin add ~/Downloads/MyPlugin.jar
  ./hybridmc datapack add ~/Downloads/MyPack.zip
  ./hybridmc resourcepack add ~/Downloads/MyPack.zip --enable --required
  ./hybridmc world import ~/Downloads/MyWorld.zip --use
  ./hybridmc world list

  HYBRIDMC_MODE=docker HYBRIDMC_DATA_DIR=/srv/hybridmc/data ./hybridmc up
"
}

fn env_non_empty(env: &dyn Fn(&str) -> Option<String>, key: &str) -> Option<String> {
    env(key).filter(|value| !value.trim().is_empty())
}

/// Parse command-line arguments using `env` for the bootstrap environment.
pub fn parse_args<F>(args: &[String], env: &F) -> Result<Invocation, CliError>
where
    F: Fn(&str) -> Option<String>,
{
    let mut index = 0usize;
    let mut data_dir_override: Option<PathBuf> = None;
    let mut config_override: Option<PathBuf> = None;
    while let Some(arg) = args.get(index) {
        if arg == "--data-dir" {
            let value = args
                .get(index + 1)
                .ok_or_else(|| CliError::Usage("missing value for --data-dir".into()))?;
            data_dir_override = Some(PathBuf::from(value));
            index += 2;
        } else if let Some(value) = arg.strip_prefix("--data-dir=") {
            if value.is_empty() {
                return Err(CliError::Usage("--data-dir must not be empty".into()));
            }
            data_dir_override = Some(PathBuf::from(value));
            index += 1;
        } else if arg == "--config" {
            let value = args
                .get(index + 1)
                .ok_or_else(|| CliError::Usage("missing value for --config".into()))?;
            config_override = Some(PathBuf::from(value));
            index += 2;
        } else if let Some(value) = arg.strip_prefix("--config=") {
            if value.is_empty() {
                return Err(CliError::Usage("--config must not be empty".into()));
            }
            config_override = Some(PathBuf::from(value));
            index += 1;
        } else {
            break;
        }
    }

    let data_dir = data_dir_override
        .or_else(|| env_non_empty(env, "SERVER_DATA_DIR").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from(DEFAULT_DATA_DIR));
    let config_path = config_override
        .or_else(|| env_non_empty(env, "HYBRIDMC_CONFIG_FILE").map(PathBuf::from))
        .unwrap_or_else(|| data_dir.join(CONFIG_FILE_NAME));
    let ctx = CliContext {
        data_dir,
        config_path,
    };

    let remaining = args.get(index..).unwrap_or(&[]);
    let Some((name, rest)) = remaining.split_first() else {
        return Ok(Invocation {
            ctx,
            command: Command::Serve,
        });
    };
    let command = parse_command(name, rest)?;
    Ok(Invocation { ctx, command })
}

fn parse_command(name: &str, rest: &[String]) -> Result<Command, CliError> {
    if rest
        .first()
        .is_some_and(|arg| arg == "--help" || arg == "-h")
    {
        return Ok(Command::Help {
            topic: Some(name.to_owned()),
        });
    }
    match name {
        "up" | "serve" | "run" | "start" => {
            if let Some(extra) = rest.first() {
                return Err(CliError::Usage(format!(
                    "unexpected argument {extra:?} for `{name}`"
                )));
            }
            Ok(Command::Serve)
        }
        "init" => {
            if let Some(extra) = rest.first() {
                return Err(CliError::Usage(format!(
                    "unexpected argument {extra:?} for `init`"
                )));
            }
            Ok(Command::Init)
        }
        "down" | "stop" => Ok(Command::Down),
        "help" | "--help" | "-h" => Ok(Command::Help {
            topic: rest.first().cloned(),
        }),
        "version" | "--version" | "-V" => Ok(Command::Version),
        "config" => parse_config_command(rest),
        "plugin" => parse_plugin_command(rest),
        "datapack" => parse_datapack_command(rest),
        "resourcepack" | "resource-pack" | "pack" => parse_resourcepack_command(rest),
        "world" => parse_world_command(rest),
        other => Err(CliError::Usage(format!("unknown command {other:?}"))),
    }
}

fn expect_no_args(subcommand: &str, rest: &[String]) -> Result<(), CliError> {
    if let Some(extra) = rest.first() {
        return Err(CliError::Usage(format!(
            "unexpected argument {extra:?} for `{subcommand}`"
        )));
    }
    Ok(())
}

fn parse_config_command(rest: &[String]) -> Result<Command, CliError> {
    let Some((sub, args)) = rest.split_first() else {
        return Err(CliError::Usage(
            "missing config subcommand (path, list, get, set, unset, show)".into(),
        ));
    };
    match sub.as_str() {
        "path" => {
            expect_no_args("config path", args)?;
            Ok(Command::ConfigPath)
        }
        "list" => {
            expect_no_args("config list", args)?;
            Ok(Command::ConfigList)
        }
        "show" => {
            expect_no_args("config show", args)?;
            Ok(Command::ConfigShow)
        }
        "get" => match args {
            [key] => Ok(Command::ConfigGet { key: key.clone() }),
            _ => Err(CliError::Usage("usage: config get <KEY>".into())),
        },
        "unset" => match args {
            [key] => Ok(Command::ConfigUnset { key: key.clone() }),
            _ => Err(CliError::Usage("usage: config unset <KEY>".into())),
        },
        "set" => match args {
            [single] => {
                let Some((key, value)) = single.split_once('=') else {
                    return Err(CliError::Usage(
                        "usage: config set <KEY> <VALUE> (or <KEY>=<VALUE>)".into(),
                    ));
                };
                Ok(Command::ConfigSet {
                    key: key.to_owned(),
                    value: value.to_owned(),
                })
            }
            [key, value] => Ok(Command::ConfigSet {
                key: key.clone(),
                value: value.clone(),
            }),
            _ => Err(CliError::Usage(
                "usage: config set <KEY> <VALUE> (or <KEY>=<VALUE>)".into(),
            )),
        },
        other => Err(CliError::Usage(format!(
            "unknown config subcommand {other:?}"
        ))),
    }
}

fn next_value(iter: &mut std::slice::Iter<'_, String>, flag: &str) -> Result<String, CliError> {
    iter.next()
        .cloned()
        .ok_or_else(|| CliError::Usage(format!("missing value for {flag}")))
}

fn parse_plugin_command(rest: &[String]) -> Result<Command, CliError> {
    let Some((sub, args)) = rest.split_first() else {
        return Err(CliError::Usage(
            "missing plugin subcommand (add, list, remove)".into(),
        ));
    };
    match sub.as_str() {
        "list" => {
            expect_no_args("plugin list", args)?;
            Ok(Command::PluginList)
        }
        "remove" | "rm" => match args {
            [name] => Ok(Command::PluginRemove { name: name.clone() }),
            _ => Err(CliError::Usage("usage: plugin remove <NAME>".into())),
        },
        "add" => {
            let mut source: Option<PathBuf> = None;
            let mut name: Option<String> = None;
            let mut force = false;
            let mut iter = args.iter();
            while let Some(arg) = iter.next() {
                match arg.as_str() {
                    "--name" => name = Some(next_value(&mut iter, "--name")?),
                    "--force" | "-f" => force = true,
                    other if other.starts_with('-') => {
                        return Err(CliError::Usage(format!(
                            "unknown option {other:?} for `plugin add`"
                        )));
                    }
                    other => {
                        if source.is_some() {
                            return Err(CliError::Usage(
                                "usage: plugin add <FILE.jar> [--name NAME] [--force]".into(),
                            ));
                        }
                        source = Some(PathBuf::from(other));
                    }
                }
            }
            let Some(source) = source else {
                return Err(CliError::Usage(
                    "usage: plugin add <FILE.jar> [--name NAME] [--force]".into(),
                ));
            };
            Ok(Command::PluginAdd {
                source,
                name,
                force,
            })
        }
        other => Err(CliError::Usage(format!(
            "unknown plugin subcommand {other:?}"
        ))),
    }
}

fn parse_world_selector(
    args: &[String],
    usage: &str,
) -> Result<(Option<String>, Vec<String>), CliError> {
    let mut world: Option<String> = None;
    let mut positionals = Vec::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--world" => world = Some(next_value(&mut iter, "--world")?),
            other if other.starts_with('-') => {
                return Err(CliError::Usage(format!(
                    "unknown option {other:?}; {usage}"
                )));
            }
            other => positionals.push(other.to_owned()),
        }
    }
    Ok((world, positionals))
}

fn parse_datapack_command(rest: &[String]) -> Result<Command, CliError> {
    let Some((sub, args)) = rest.split_first() else {
        return Err(CliError::Usage(
            "missing datapack subcommand (add, list, remove)".into(),
        ));
    };
    match sub.as_str() {
        "list" => {
            let (world, positionals) =
                parse_world_selector(args, "usage: datapack list [--world NAME]")?;
            if !positionals.is_empty() {
                return Err(CliError::Usage(
                    "usage: datapack list [--world NAME]".into(),
                ));
            }
            Ok(Command::DatapackList { world })
        }
        "remove" | "rm" => {
            let (world, positionals) =
                parse_world_selector(args, "usage: datapack remove <NAME> [--world NAME]")?;
            match positionals.as_slice() {
                [name] => Ok(Command::DatapackRemove {
                    world,
                    name: name.clone(),
                }),
                _ => Err(CliError::Usage(
                    "usage: datapack remove <NAME> [--world NAME]".into(),
                )),
            }
        }
        "add" => {
            let mut source: Option<PathBuf> = None;
            let mut name: Option<String> = None;
            let mut world: Option<String> = None;
            let mut force = false;
            let mut iter = args.iter();
            while let Some(arg) = iter.next() {
                match arg.as_str() {
                    "--name" => name = Some(next_value(&mut iter, "--name")?),
                    "--world" => world = Some(next_value(&mut iter, "--world")?),
                    "--force" | "-f" => force = true,
                    other if other.starts_with('-') => {
                        return Err(CliError::Usage(format!(
                            "unknown option {other:?} for `datapack add`"
                        )));
                    }
                    other => {
                        if source.is_some() {
                            return Err(CliError::Usage(
                                "usage: datapack add <FILE.zip|DIR> [--world NAME] [--name NAME] [--force]"
                                    .into(),
                            ));
                        }
                        source = Some(PathBuf::from(other));
                    }
                }
            }
            let Some(source) = source else {
                return Err(CliError::Usage(
                    "usage: datapack add <FILE.zip|DIR> [--world NAME] [--name NAME] [--force]"
                        .into(),
                ));
            };
            Ok(Command::DatapackAdd {
                source,
                world,
                name,
                force,
            })
        }
        other => Err(CliError::Usage(format!(
            "unknown datapack subcommand {other:?}"
        ))),
    }
}

fn parse_resourcepack_command(rest: &[String]) -> Result<Command, CliError> {
    let Some((sub, args)) = rest.split_first() else {
        return Err(CliError::Usage(
            "missing resourcepack subcommand (add, list, enable, disable, remove)".into(),
        ));
    };
    match sub.as_str() {
        "list" => {
            expect_no_args("resourcepack list", args)?;
            Ok(Command::ResourcePackList)
        }
        "disable" => {
            expect_no_args("resourcepack disable", args)?;
            Ok(Command::ResourcePackDisable)
        }
        "remove" | "rm" => match args {
            [name] => Ok(Command::ResourcePackRemove { name: name.clone() }),
            _ => Err(CliError::Usage("usage: resourcepack remove <NAME>".into())),
        },
        "enable" => {
            let mut positionals = Vec::new();
            let mut public_url: Option<String> = None;
            let mut required = false;
            let mut prompt: Option<String> = None;
            let mut iter = args.iter();
            while let Some(arg) = iter.next() {
                match arg.as_str() {
                    "--url" | "--public-url" => public_url = Some(next_value(&mut iter, "--url")?),
                    "--prompt" => prompt = Some(next_value(&mut iter, "--prompt")?),
                    "--required" => required = true,
                    other if other.starts_with('-') => {
                        return Err(CliError::Usage(format!(
                            "unknown option {other:?} for `resourcepack enable`"
                        )));
                    }
                    other => positionals.push(other.to_owned()),
                }
            }
            match positionals.as_slice() {
                [name] => Ok(Command::ResourcePackEnable {
                    name: name.clone(),
                    public_url,
                    required,
                    prompt,
                }),
                _ => Err(CliError::Usage(
                    "usage: resourcepack enable <NAME> [--url PUBLIC_BASE_URL] [--required] [--prompt TEXT]"
                        .into(),
                )),
            }
        }
        "add" => {
            let mut source: Option<PathBuf> = None;
            let mut name: Option<String> = None;
            let mut force = false;
            let mut enable = false;
            let mut public_url: Option<String> = None;
            let mut required = false;
            let mut prompt: Option<String> = None;
            let mut iter = args.iter();
            while let Some(arg) = iter.next() {
                match arg.as_str() {
                    "--name" => name = Some(next_value(&mut iter, "--name")?),
                    "--force" | "-f" => force = true,
                    "--enable" => enable = true,
                    "--required" => required = true,
                    "--url" | "--public-url" => public_url = Some(next_value(&mut iter, "--url")?),
                    "--prompt" => prompt = Some(next_value(&mut iter, "--prompt")?),
                    other if other.starts_with('-') => {
                        return Err(CliError::Usage(format!(
                            "unknown option {other:?} for `resourcepack add`"
                        )));
                    }
                    other => {
                        if source.is_some() {
                            return Err(CliError::Usage(
                                "usage: resourcepack add <FILE.zip> [--name NAME] [--force] [--enable] [--url PUBLIC_BASE_URL] [--required] [--prompt TEXT]"
                                    .into(),
                            ));
                        }
                        source = Some(PathBuf::from(other));
                    }
                }
            }
            let Some(source) = source else {
                return Err(CliError::Usage(
                    "usage: resourcepack add <FILE.zip> [--name NAME] [--force] [--enable] [--url PUBLIC_BASE_URL] [--required] [--prompt TEXT]"
                        .into(),
                ));
            };
            Ok(Command::ResourcePackAdd {
                source,
                name,
                force,
                enable,
                public_url,
                required,
                prompt,
            })
        }
        other => Err(CliError::Usage(format!(
            "unknown resourcepack subcommand {other:?}"
        ))),
    }
}

fn parse_world_command(rest: &[String]) -> Result<Command, CliError> {
    let Some((sub, args)) = rest.split_first() else {
        return Err(CliError::Usage(
            "missing world subcommand (list, import, use, remove)".into(),
        ));
    };
    match sub.as_str() {
        "list" => {
            expect_no_args("world list", args)?;
            Ok(Command::WorldList)
        }
        "use" => match args {
            [name] => Ok(Command::WorldUse { name: name.clone() }),
            _ => Err(CliError::Usage("usage: world use <NAME>".into())),
        },
        "remove" | "rm" => match args {
            [name] => Ok(Command::WorldRemove { name: name.clone() }),
            _ => Err(CliError::Usage("usage: world remove <NAME>".into())),
        },
        "import" => {
            let mut source: Option<PathBuf> = None;
            let mut name: Option<String> = None;
            let mut force = false;
            let mut use_world = false;
            let mut iter = args.iter();
            while let Some(arg) = iter.next() {
                match arg.as_str() {
                    "--name" => name = Some(next_value(&mut iter, "--name")?),
                    "--force" | "-f" => force = true,
                    "--use" => use_world = true,
                    other if other.starts_with('-') => {
                        return Err(CliError::Usage(format!(
                            "unknown option {other:?} for `world import`"
                        )));
                    }
                    other => {
                        if source.is_some() {
                            return Err(CliError::Usage(
                                "usage: world import <FILE.zip|DIR> [--name NAME] [--force] [--use]"
                                    .into(),
                            ));
                        }
                        source = Some(PathBuf::from(other));
                    }
                }
            }
            let Some(source) = source else {
                return Err(CliError::Usage(
                    "usage: world import <FILE.zip|DIR> [--name NAME] [--force] [--use]".into(),
                ));
            };
            Ok(Command::WorldImport {
                source,
                name,
                force,
                use_world,
            })
        }
        other => Err(CliError::Usage(format!(
            "unknown world subcommand {other:?}"
        ))),
    }
}

/// Execute a parsed invocation.
pub async fn run(invocation: Invocation) -> Result<(), CliError> {
    let Invocation { ctx, command } = invocation;
    match command {
        Command::Serve => run_serve(ctx).await,
        Command::Help { topic } => {
            let _ = topic;
            print!("{}", help_text());
            Ok(())
        }
        Command::Version => {
            println!(
                "hybridmc {} (mc_server, Minecraft {} / protocol {})",
                env!("CARGO_PKG_VERSION"),
                mc_protocol::GAME_VERSION,
                mc_protocol::PROTOCOL_VERSION
            );
            Ok(())
        }
        other => tokio::task::spawn_blocking(move || execute_blocking(&ctx, &other)).await?,
    }
}

// ---------------------------------------------------------------------------
// Configuration helpers (effective lookup and validation)
// ---------------------------------------------------------------------------

fn env_value(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .filter(|value| !value.trim().is_empty())
}

fn effective_with_file(file: &BTreeMap<String, String>, key: &str) -> (String, &'static str) {
    if let Some(value) = env_value(key) {
        return (value, "env");
    }
    if key == "SERVER_PORT" {
        if let Some(value) = env_value("PORT") {
            return (value, "env:PORT");
        }
    }
    if let Some(value) = file.get(key) {
        return (value.clone(), "file");
    }
    let default = find_config_key(key)
        .map(|entry| entry.default_value)
        .unwrap_or("");
    (default.to_owned(), "default")
}

fn effective_value(ctx: &CliContext, key: &str) -> Result<(String, &'static str), CliError> {
    let file = config_file::read(&ctx.config_path)?;
    Ok(effective_with_file(&file, key))
}

/// Load the effective configuration using the CLI context for bootstrap paths.
pub fn load_config(ctx: &CliContext) -> Result<ServerConfig, ServerError> {
    let data_dir = ctx.data_dir.to_string_lossy().into_owned();
    let config_path = ctx.config_path.to_string_lossy().into_owned();
    ServerConfig::load_with_lookup(|key| match key {
        "SERVER_DATA_DIR" => Some(data_dir.clone()),
        "HYBRIDMC_CONFIG_FILE" => Some(config_path.clone()),
        other => std::env::var(other).ok(),
    })
}

fn validate_file_values(
    ctx: &CliContext,
    values: &BTreeMap<String, String>,
) -> Result<ServerConfig, CliError> {
    let data_dir = ctx.data_dir.to_string_lossy().into_owned();
    let config_path = ctx.config_path.to_string_lossy().into_owned();
    ServerConfig::from_file_and_lookup(values, &|key| match key {
        "SERVER_DATA_DIR" => Some(data_dir.clone()),
        "HYBRIDMC_CONFIG_FILE" => Some(config_path.clone()),
        _ => None,
    })
    .map_err(|err| CliError::Config(err.to_string()))
}

fn ensure_known_key(key: &str) -> Result<(), CliError> {
    if find_config_key(key).is_some() {
        Ok(())
    } else {
        Err(CliError::Usage(format!(
            "unknown config key {key:?}; run `hybridmc config list` to see known keys"
        )))
    }
}

fn display_value(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
}

fn human_bytes(bytes: u64) -> String {
    const MIB: f64 = 1024.0 * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    if bytes >= 1024 * 1024 * 1024 {
        format!("{:.2} GiB", bytes as f64 / GIB)
    } else if bytes >= 1024 * 1024 {
        format!("{:.2} MiB", bytes as f64 / MIB)
    } else if bytes >= 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

// ---------------------------------------------------------------------------
// Blocking command execution
// ---------------------------------------------------------------------------

fn execute_blocking(ctx: &CliContext, command: &Command) -> Result<(), CliError> {
    match command {
        Command::Init => cmd_init(ctx),
        Command::Down => {
            println!(
                "The native server runs in the foreground; press Ctrl+C to stop it. \
                 In Docker mode the `hybridmc` wrapper stops the container."
            );
            Ok(())
        }
        Command::ConfigPath => {
            println!("{}", ctx.config_path.display());
            Ok(())
        }
        Command::ConfigList => cmd_config_list(ctx),
        Command::ConfigGet { key } => {
            ensure_known_key(key)?;
            let (value, _) = effective_value(ctx, key)?;
            println!("{}", display_value(&value));
            Ok(())
        }
        Command::ConfigSet { key, value } => cmd_config_set(ctx, key, value),
        Command::ConfigUnset { key } => cmd_config_unset(ctx, key),
        Command::ConfigShow => {
            let text = config_file::read_bounded(&ctx.config_path)?;
            print!("{text}");
            if !text.ends_with('\n') && !text.is_empty() {
                println!();
            }
            Ok(())
        }
        Command::PluginAdd {
            source,
            name,
            force,
        } => cmd_plugin_add(ctx, source, name.as_deref(), *force),
        Command::PluginList => cmd_plugin_list(ctx),
        Command::PluginRemove { name } => {
            let layout = ServerLayout::new(&ctx.data_dir);
            let removed = remove_plugin(&layout, name)?;
            println!("Removed plugin -> {}", removed.display());
            println!("Restart the server to unload the plugin.");
            Ok(())
        }
        Command::DatapackAdd {
            source,
            world,
            name,
            force,
        } => cmd_datapack_add(ctx, source, world.as_deref(), name.as_deref(), *force),
        Command::DatapackList { world } => cmd_datapack_list(ctx, world.as_deref()),
        Command::DatapackRemove { world, name } => {
            let layout = ServerLayout::new(&ctx.data_dir);
            layout.ensure()?;
            let world_name = resolve_world(ctx, world.as_deref())?;
            let removed = remove_datapack(&layout, &world_name, name)?;
            println!(
                "Removed datapack {name} from world {world_name} -> {}",
                removed.display()
            );
            println!("A server restart/reload is required for the change to take effect.");
            Ok(())
        }
        Command::ResourcePackAdd {
            source,
            name,
            force,
            enable,
            public_url,
            required,
            prompt,
        } => cmd_resourcepack_add(
            ctx,
            source,
            name.as_deref(),
            *force,
            *enable,
            public_url.as_deref(),
            *required,
            prompt.as_deref(),
        ),
        Command::ResourcePackList => cmd_resourcepack_list(ctx),
        Command::ResourcePackEnable {
            name,
            public_url,
            required,
            prompt,
        } => cmd_resourcepack_enable(
            ctx,
            name,
            public_url.as_deref(),
            *required,
            prompt.as_deref(),
        ),
        Command::ResourcePackDisable => cmd_resourcepack_disable(ctx),
        Command::ResourcePackRemove { name } => cmd_resourcepack_remove(ctx, name),
        Command::WorldList => cmd_world_list(ctx),
        Command::WorldImport {
            source,
            name,
            force,
            use_world,
        } => cmd_world_import(ctx, source, name.as_deref(), *force, *use_world),
        Command::WorldUse { name } => {
            let layout = ServerLayout::new(&ctx.data_dir);
            layout.ensure()?;
            cmd_world_use(ctx, &layout, name)
        }
        Command::WorldRemove { name } => cmd_world_remove(ctx, name),
        Command::Serve | Command::Help { .. } | Command::Version => Err(CliError::Usage(
            "internal error: command must be handled asynchronously".into(),
        )),
    }
}

fn bootstrap(ctx: &CliContext) -> Result<(ServerConfig, ContentSummary), CliError> {
    let layout = ServerLayout::new(&ctx.data_dir);
    layout.ensure()?;
    config_file::ensure_template(&ctx.config_path)?;
    let config = load_config(ctx)?;
    layout.ensure_world(&config.world_name)?;
    let summary = scan_content(&layout, &config.world_name)?;
    Ok((config, summary))
}

fn cmd_init(ctx: &CliContext) -> Result<(), CliError> {
    let layout = ServerLayout::new(&ctx.data_dir);
    layout.ensure()?;
    let created_template = config_file::ensure_template(&ctx.config_path)?;
    let (config, summary) = bootstrap(ctx)?;
    println!("Initialized HybridMC-RS data layout");
    println!("  Data directory: {}", ctx.data_dir.display());
    println!(
        "  Config file:    {} ({})",
        ctx.config_path.display(),
        if created_template {
            "created from template"
        } else {
            "existing"
        }
    );
    println!(
        "  Active world:   {} -> {}",
        summary.active_world,
        summary.active_world_dir.display()
    );
    println!(
        "  Worlds:         {}",
        if summary.worlds.is_empty() {
            "(none)".to_owned()
        } else {
            summary.worlds.join(", ")
        }
    );
    println!(
        "  Plugins:        {} ({})",
        summary.plugins.len(),
        layout.plugins_dir().display()
    );
    println!(
        "  Resource packs: {} ({})",
        summary.resource_packs.len(),
        layout.resourcepacks_dir().display()
    );
    println!(
        "  Datapacks ({}): {}",
        summary.active_world,
        summary.datapacks.len()
    );
    println!(
        "  Embedded JVM:   {}",
        if config.jvm_enabled {
            "enabled"
        } else {
            "disabled (set JVM_ENABLED=true to load plugins)"
        }
    );
    println!("Start the server with: hybridmc up");
    Ok(())
}

fn cmd_config_list(ctx: &CliContext) -> Result<(), CliError> {
    let file = config_file::read(&ctx.config_path)?;
    println!("# data directory: {}", ctx.data_dir.display());
    println!("# config file:    {}", ctx.config_path.display());
    println!("# precedence: process environment > server.env > defaults");
    for entry in CONFIG_KEYS {
        let (value, source) = effective_with_file(&file, entry.name);
        println!(
            "{:<28} {:<40} [{}]",
            entry.name,
            display_value(&value),
            source
        );
    }
    for key in file.keys() {
        if find_config_key(key).is_none() {
            println!("# note: {key} is set in server.env but is not a known config key");
        }
    }
    Ok(())
}

fn cmd_config_set(ctx: &CliContext, key: &str, value: &str) -> Result<(), CliError> {
    ensure_known_key(key)?;
    let mut candidate = config_file::read(&ctx.config_path)?;
    candidate.insert(key.to_owned(), value.to_owned());
    if let Err(err) = validate_file_values(ctx, &candidate) {
        let hint = if err.to_string().contains("RESOURCE_PACK_SHA1") {
            "\nhint: use `hybridmc resourcepack add <file.zip> --enable` or `hybridmc resourcepack enable <name>` to configure a local pack"
        } else {
            ""
        };
        return Err(CliError::Config(format!("{err}{hint}")));
    }
    config_file::update(
        &ctx.config_path,
        &[(key.to_owned(), Some(value.to_owned()))],
    )?;
    println!(
        "Set {key}={} in {}",
        display_value(value),
        ctx.config_path.display()
    );
    if env_value(key).is_some() {
        println!("Note: {key} is also set in the process environment and overrides this file value at startup.");
    }
    println!("Restart the server (`hybridmc up`) to apply changes.");
    Ok(())
}

fn cmd_config_unset(ctx: &CliContext, key: &str) -> Result<(), CliError> {
    ensure_known_key(key)?;
    let current = config_file::read(&ctx.config_path)?;
    if !current.contains_key(key) {
        println!("{key} is not set in {}", ctx.config_path.display());
        return Ok(());
    }
    let mut candidate = current;
    candidate.remove(key);
    validate_file_values(ctx, &candidate)?;
    config_file::update(&ctx.config_path, &[(key.to_owned(), None)])?;
    println!("Removed {key} from {}", ctx.config_path.display());
    if env_value(key).is_some() {
        println!("Note: {key} is still set in the process environment and remains effective.");
    } else {
        println!("Restart the server (`hybridmc up`) to apply changes.");
    }
    Ok(())
}

fn resolve_world(ctx: &CliContext, world: Option<&str>) -> Result<String, CliError> {
    let name = match world {
        Some(value) => value.trim().to_owned(),
        None => effective_value(ctx, "WORLD_NAME")?.0.trim().to_owned(),
    };
    let name = if name.is_empty() {
        DEFAULT_WORLD_NAME.to_owned()
    } else {
        name
    };
    validate_world_name(&name).map_err(CliError::Usage)?;
    Ok(name)
}

fn cmd_plugin_add(
    ctx: &CliContext,
    source: &std::path::Path,
    name: Option<&str>,
    force: bool,
) -> Result<(), CliError> {
    let layout = ServerLayout::new(&ctx.data_dir);
    layout.ensure()?;
    let installed = install_plugin(&layout, source, name, force)?;
    println!(
        "Installed plugin {} -> {} ({})",
        installed.name,
        layout.plugins_dir().join(&installed.file_name).display(),
        human_bytes(installed.bytes)
    );
    let jvm_enabled = effective_value(ctx, "JVM_ENABLED")?.0 == "true";
    if !jvm_enabled {
        println!(
            "Note: plugins load only when the embedded JVM is enabled. Run \
             `hybridmc config set JVM_ENABLED true` (and ensure SHIM_JAR_PATH is valid) before starting."
        );
    } else {
        println!("Restart the server (`hybridmc up`) to load the plugin.");
    }
    Ok(())
}

fn cmd_plugin_list(ctx: &CliContext) -> Result<(), CliError> {
    let layout = ServerLayout::new(&ctx.data_dir);
    let plugins = list_plugins(&layout)?;
    if plugins.is_empty() {
        println!(
            "No plugins installed in {}.",
            layout.plugins_dir().display()
        );
        return Ok(());
    }
    println!(
        "Plugins ({}) in {}:",
        plugins.len(),
        layout.plugins_dir().display()
    );
    for plugin in plugins {
        println!(
            "  {:<32} {:<32} {}",
            plugin.name,
            plugin.file_name,
            human_bytes(plugin.bytes)
        );
    }
    Ok(())
}

fn cmd_datapack_add(
    ctx: &CliContext,
    source: &std::path::Path,
    world: Option<&str>,
    name: Option<&str>,
    force: bool,
) -> Result<(), CliError> {
    let layout = ServerLayout::new(&ctx.data_dir);
    layout.ensure()?;
    let world_name = resolve_world(ctx, world)?;
    let installed = install_datapack(&layout, &world_name, source, name, force)?;
    println!(
        "Installed datapack {} ({}) into world {} -> {}",
        installed.name,
        if installed.is_zip { "zip" } else { "folder" },
        world_name,
        installed.path.display()
    );
    if let Some(bytes) = installed.bytes {
        println!("  Size: {}", human_bytes(bytes));
    }
    println!("A server restart is required for the change to take effect.");
    Ok(())
}

fn cmd_datapack_list(ctx: &CliContext, world: Option<&str>) -> Result<(), CliError> {
    let layout = ServerLayout::new(&ctx.data_dir);
    let world_name = resolve_world(ctx, world)?;
    let datapacks = list_datapacks(&layout, &world_name)?;
    if datapacks.is_empty() {
        println!(
            "No datapacks installed for world {world_name} in {}.",
            layout.datapacks_dir(&world_name).display()
        );
        return Ok(());
    }
    println!(
        "Datapacks ({}) for world {world_name} in {}:",
        datapacks.len(),
        layout.datapacks_dir(&world_name).display()
    );
    for datapack in datapacks {
        let kind = if datapack.is_zip { "zip" } else { "folder" };
        let size = datapack
            .bytes
            .map(human_bytes)
            .unwrap_or_else(|| "-".to_owned());
        println!("  {:<32} {:<8} {}", datapack.name, kind, size);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn cmd_resourcepack_add(
    ctx: &CliContext,
    source: &std::path::Path,
    name: Option<&str>,
    force: bool,
    enable: bool,
    public_url: Option<&str>,
    required: bool,
    prompt: Option<&str>,
) -> Result<(), CliError> {
    let layout = ServerLayout::new(&ctx.data_dir);
    layout.ensure()?;
    let installed = install_resource_pack(&layout, source, name, force)?;
    println!(
        "Installed resource pack {} -> {} ({}, sha1 {})",
        installed.name,
        installed.path.display(),
        human_bytes(installed.bytes),
        installed.sha1
    );
    if enable {
        cmd_resourcepack_enable(ctx, &installed.name, public_url, required, prompt)
    } else {
        println!(
            "Enable it with: hybridmc resourcepack enable {} \
             (add --url https://your-host:25566 if clients connect through a public hostname)",
            installed.name
        );
        Ok(())
    }
}

fn cmd_resourcepack_list(ctx: &CliContext) -> Result<(), CliError> {
    let layout = ServerLayout::new(&ctx.data_dir);
    let packs = list_resource_packs(&layout)?;
    let active_path = effective_value(ctx, "RESOURCE_PACK_PATH")?.0;
    let active_url = effective_value(ctx, "RESOURCE_PACK_URL")?.0;
    if packs.is_empty() {
        println!(
            "No resource packs installed in {}.",
            layout.resourcepacks_dir().display()
        );
    } else {
        println!(
            "Resource packs ({}) in {}:",
            packs.len(),
            layout.resourcepacks_dir().display()
        );
        for pack in packs {
            let relative = format!("resourcepacks/{}", pack.file_name);
            let active = if active_path == relative {
                " [active]"
            } else {
                ""
            };
            println!(
                "  {:<32} {:<32} {}{}",
                pack.name,
                pack.file_name,
                human_bytes(pack.bytes),
                active
            );
        }
    }
    if !active_url.is_empty() {
        println!("Active external resource pack URL: {active_url}");
    } else if active_path.is_empty() {
        println!("No resource pack is currently active.");
    }
    Ok(())
}

fn cmd_resourcepack_enable(
    ctx: &CliContext,
    name: &str,
    public_url: Option<&str>,
    required: bool,
    prompt: Option<&str>,
) -> Result<(), CliError> {
    let layout = ServerLayout::new(&ctx.data_dir);
    let installed = activate_resource_pack(&layout, name)?;
    let mut candidate = config_file::read(&ctx.config_path)?;
    candidate.insert(
        "RESOURCE_PACK_PATH".to_owned(),
        installed.relative_path.clone(),
    );
    candidate.insert("RESOURCE_PACK_SHA1".to_owned(), installed.sha1.clone());
    candidate.remove("RESOURCE_PACK_URL");
    candidate.insert(
        "RESOURCE_PACK_REQUIRED".to_owned(),
        if required { "true" } else { "false" }.to_owned(),
    );
    let desired_prompt = prompt.map(str::trim).filter(|value| !value.is_empty());
    match desired_prompt {
        Some(text) => {
            candidate.insert("RESOURCE_PACK_PROMPT".to_owned(), text.to_owned());
        }
        None => {
            candidate.remove("RESOURCE_PACK_PROMPT");
        }
    }
    if let Some(url) = public_url {
        let trimmed = url.trim();
        if trimmed.is_empty() {
            candidate.remove("RESOURCE_PACK_PUBLIC_URL");
        } else {
            candidate.insert("RESOURCE_PACK_PUBLIC_URL".to_owned(), trimmed.to_owned());
        }
    }
    let validated = validate_file_values(ctx, &candidate)?;

    let mut updates: Vec<(String, Option<String>)> = vec![
        (
            "RESOURCE_PACK_PATH".to_owned(),
            Some(installed.relative_path.clone()),
        ),
        (
            "RESOURCE_PACK_SHA1".to_owned(),
            Some(installed.sha1.clone()),
        ),
        ("RESOURCE_PACK_URL".to_owned(), None),
        (
            "RESOURCE_PACK_REQUIRED".to_owned(),
            Some(if required { "true" } else { "false" }.to_owned()),
        ),
        (
            "RESOURCE_PACK_PROMPT".to_owned(),
            desired_prompt.map(str::to_owned),
        ),
    ];
    if let Some(url) = public_url {
        let trimmed = url.trim();
        updates.push((
            "RESOURCE_PACK_PUBLIC_URL".to_owned(),
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_owned())
            },
        ));
    }
    config_file::update(&ctx.config_path, &updates)?;
    let derived_url = validated
        .resource_pack
        .as_ref()
        .map(|pack| pack.url.clone())
        .unwrap_or_default();
    println!(
        "Enabled resource pack {} (sha1 {})",
        installed.name, installed.sha1
    );
    println!("  URL: {derived_url}");
    println!(
        "  Local HTTP server: {}:{} (RESOURCE_PACK_HTTP_PORT; 0 disables it)",
        validated.resource_pack_http_bind.ip(),
        validated.resource_pack_http_bind.port()
    );
    println!("Restart the server (`hybridmc up`) to apply changes.");
    Ok(())
}

fn cmd_resourcepack_disable(ctx: &CliContext) -> Result<(), CliError> {
    let mut candidate = config_file::read(&ctx.config_path)?;
    let keys = [
        "RESOURCE_PACK_PATH",
        "RESOURCE_PACK_URL",
        "RESOURCE_PACK_SHA1",
        "RESOURCE_PACK_REQUIRED",
        "RESOURCE_PACK_PROMPT",
        "RESOURCE_PACK_PUBLIC_URL",
    ];
    for key in keys {
        candidate.remove(key);
    }
    validate_file_values(ctx, &candidate)?;
    let updates: Vec<(String, Option<String>)> =
        keys.iter().map(|key| ((*key).to_owned(), None)).collect();
    config_file::update(&ctx.config_path, &updates)?;
    println!("Resource pack disabled in {}", ctx.config_path.display());
    println!("Restart the server (`hybridmc up`) to apply changes.");
    Ok(())
}

fn cmd_resourcepack_remove(ctx: &CliContext, name: &str) -> Result<(), CliError> {
    let layout = ServerLayout::new(&ctx.data_dir);
    let active_path = effective_value(ctx, "RESOURCE_PACK_PATH")?.0;
    let normalized = name.trim().trim_end_matches(".zip");
    let relative = format!("resourcepacks/{normalized}.zip");
    if active_path == relative {
        return Err(CliError::Usage(format!(
            "resource pack {normalized} is active; run `hybridmc resourcepack disable` first"
        )));
    }
    let removed = remove_resource_pack(&layout, name)?;
    println!("Removed resource pack -> {}", removed.display());
    Ok(())
}

fn cmd_world_list(ctx: &CliContext) -> Result<(), CliError> {
    let layout = ServerLayout::new(&ctx.data_dir);
    let active = resolve_world(ctx, None)?;
    let worlds = list_worlds(&layout, &active)?;
    if worlds.is_empty() {
        println!("No worlds found in {}.", ctx.data_dir.display());
        return Ok(());
    }
    println!("Worlds in {} (active: {active}):", ctx.data_dir.display());
    for world in &worlds {
        let marker = if world.active { "*" } else { " " };
        let level = if world.has_level {
            "level.dat present"
        } else {
            "no level.dat"
        };
        println!(
            " {} {:<24} {:<40} [{}]",
            marker,
            world.name,
            world.path.display(),
            level
        );
    }
    if !worlds.iter().any(|world| world.active) {
        println!(
            "Note: active world {active:?} does not exist yet; `hybridmc up` will create {}.",
            layout.world_dir(&active).display()
        );
    }
    Ok(())
}

fn cmd_world_import(
    ctx: &CliContext,
    source: &std::path::Path,
    name: Option<&str>,
    force: bool,
    use_world: bool,
) -> Result<(), CliError> {
    let layout = ServerLayout::new(&ctx.data_dir);
    layout.ensure()?;
    let imported = import_world(&layout, source, name, force)?;
    println!(
        "Imported world {} -> {}{}",
        imported.name,
        imported.path.display(),
        if imported.replaced {
            " (replaced existing)"
        } else {
            ""
        }
    );
    if use_world {
        cmd_world_use(ctx, &layout, &imported.name)
    } else {
        let active = resolve_world(ctx, None)?;
        if active == imported.name {
            println!("World {} is already active.", imported.name);
        } else {
            println!("Activate it with: hybridmc world use {}", imported.name);
        }
        Ok(())
    }
}

fn cmd_world_use(ctx: &CliContext, layout: &ServerLayout, name: &str) -> Result<(), CliError> {
    let trimmed = name.trim();
    validate_world_name(trimmed).map_err(CliError::Usage)?;
    if !layout.world_dir(trimmed).is_dir() {
        return Err(CliError::Usage(format!(
            "world {trimmed:?} does not exist at {}; import it first with `hybridmc world import`",
            layout.world_dir(trimmed).display()
        )));
    }
    let mut candidate = config_file::read(&ctx.config_path)?;
    candidate.insert("WORLD_NAME".to_owned(), trimmed.to_owned());
    let validated = validate_file_values(ctx, &candidate)?;
    config_file::update(
        &ctx.config_path,
        &[("WORLD_NAME".to_owned(), Some(trimmed.to_owned()))],
    )?;
    println!(
        "Active world set to {trimmed} -> {}",
        validated.world_dir().display()
    );
    if env_value("WORLD_NAME").is_some() {
        println!("Note: WORLD_NAME is set in the process environment and overrides this file value at startup.");
    }
    println!("Restart the server (`hybridmc up`) to apply changes.");
    Ok(())
}

fn cmd_world_remove(ctx: &CliContext, name: &str) -> Result<(), CliError> {
    let layout = ServerLayout::new(&ctx.data_dir);
    layout.ensure()?;
    let active = resolve_world(ctx, None)?;
    let removed = remove_world(&layout, name, &active)?;
    println!("Removed world -> {}", removed.display());
    Ok(())
}

// ---------------------------------------------------------------------------
// Server startup (`up` / `serve`)
// ---------------------------------------------------------------------------

async fn run_serve(ctx: CliContext) -> Result<(), CliError> {
    let bootstrap_ctx = ctx.clone();
    let (config, summary) =
        tokio::task::spawn_blocking(move || bootstrap(&bootstrap_ctx)).await??;
    info!(
        data_dir = %config.data_dir.display(),
        config_file = %ctx.config_path.display(),
        active_world = %summary.active_world,
        world_dir = %summary.active_world_dir.display(),
        world_has_level = summary.active_world_has_level,
        worlds = summary.worlds.len(),
        plugins = summary.plugins.len(),
        resource_packs = summary.resource_packs.len(),
        datapacks = summary.datapacks.len(),
        "startup content summary"
    );
    if !summary.plugins.is_empty() && !config.jvm_enabled {
        warn!(
            plugins = summary.plugins.len(),
            "plugins are installed but JVM_ENABLED=false; enable the embedded JVM to load them"
        );
    }
    if !summary.active_world_has_level && summary.active_world != DEFAULT_WORLD_NAME {
        warn!(
            world = %summary.active_world,
            path = %summary.active_world_dir.display(),
            "active world has no level.dat; runtime will use this directory"
        );
    }
    let motd = config.motd.clone();
    let server = Server::new(config).bind().await?;
    let local_addr = server.local_addr();
    if let Some(http_addr) = server.resource_http_addr() {
        info!(%http_addr, "resource pack HTTP listening");
    }
    info!(
        %local_addr,
        %motd,
        protocol = mc_protocol::PROTOCOL_VERSION,
        version = mc_protocol::GAME_VERSION,
        "HybridMC-RS listening"
    );

    wait_for_shutdown().await;
    info!("shutdown signal received; draining connections");
    server.shutdown().await?;
    Ok(())
}

async fn wait_for_shutdown() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        match signal(SignalKind::terminate()) {
            Ok(mut terminate) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = terminate.recv() => {}
                }
            }
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Invocation, CliError> {
        let owned: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
        parse_args(&owned, &|key| match key {
            "SERVER_DATA_DIR" => Some("/srv/hybridmc".to_owned()),
            _ => None,
        })
    }

    #[test]
    fn no_args_means_serve_and_bootstrap_paths_follow_env() {
        let invocation = parse(&[]).unwrap();
        assert_eq!(invocation.command, Command::Serve);
        assert_eq!(invocation.ctx.data_dir, PathBuf::from("/srv/hybridmc"));
        assert_eq!(
            invocation.ctx.config_path,
            PathBuf::from("/srv/hybridmc/server.env")
        );
        let invocation = parse(&["up"]).unwrap();
        assert_eq!(invocation.command, Command::Serve);
    }

    #[test]
    fn global_flags_override_env_bootstrap_paths() {
        let invocation = parse(&[
            "--data-dir",
            "/tmp/mc-data",
            "--config=/tmp/custom.env",
            "config",
            "path",
        ])
        .unwrap();
        assert_eq!(invocation.ctx.data_dir, PathBuf::from("/tmp/mc-data"));
        assert_eq!(invocation.ctx.config_path, PathBuf::from("/tmp/custom.env"));
        assert_eq!(invocation.command, Command::ConfigPath);
    }

    #[test]
    fn parses_config_commands_and_key_value_form() {
        assert_eq!(
            parse(&["config", "set", "MOTD", "Hello World"])
                .unwrap()
                .command,
            Command::ConfigSet {
                key: "MOTD".into(),
                value: "Hello World".into()
            }
        );
        assert_eq!(
            parse(&["config", "set", "MOTD=Hello World"])
                .unwrap()
                .command,
            Command::ConfigSet {
                key: "MOTD".into(),
                value: "Hello World".into()
            }
        );
        assert_eq!(
            parse(&["config", "get", "MOTD"]).unwrap().command,
            Command::ConfigGet { key: "MOTD".into() }
        );
        assert_eq!(
            parse(&["config", "unset", "MOTD"]).unwrap().command,
            Command::ConfigUnset { key: "MOTD".into() }
        );
        assert!(parse(&["config", "set", "ONLYKEY"]).is_err());
        assert!(parse(&["config", "get"]).is_err());
    }

    #[test]
    fn parses_content_commands_with_flags() {
        assert_eq!(
            parse(&["plugin", "add", "/tmp/My.jar", "--name", "My", "--force"])
                .unwrap()
                .command,
            Command::PluginAdd {
                source: PathBuf::from("/tmp/My.jar"),
                name: Some("My".into()),
                force: true
            }
        );
        assert_eq!(
            parse(&["datapack", "add", "/tmp/pack.zip", "--world", "survival"])
                .unwrap()
                .command,
            Command::DatapackAdd {
                source: PathBuf::from("/tmp/pack.zip"),
                world: Some("survival".into()),
                name: None,
                force: false
            }
        );
        assert_eq!(
            parse(&["datapack", "remove", "pack", "--world", "survival"])
                .unwrap()
                .command,
            Command::DatapackRemove {
                world: Some("survival".into()),
                name: "pack".into()
            }
        );
        assert_eq!(
            parse(&[
                "resourcepack",
                "add",
                "/tmp/pack.zip",
                "--enable",
                "--required",
                "--url",
                "https://play.example.com:25566",
                "--prompt",
                "Please accept"
            ])
            .unwrap()
            .command,
            Command::ResourcePackAdd {
                source: PathBuf::from("/tmp/pack.zip"),
                name: None,
                force: false,
                enable: true,
                public_url: Some("https://play.example.com:25566".into()),
                required: true,
                prompt: Some("Please accept".into())
            }
        );
        assert_eq!(
            parse(&[
                "world",
                "import",
                "MyWorld.zip",
                "--use",
                "--name",
                "MyWorld"
            ])
            .unwrap()
            .command,
            Command::WorldImport {
                source: PathBuf::from("MyWorld.zip"),
                name: Some("MyWorld".into()),
                force: false,
                use_world: true
            }
        );
        assert_eq!(
            parse(&["world", "use", "survival"]).unwrap().command,
            Command::WorldUse {
                name: "survival".into()
            }
        );
        assert_eq!(
            parse(&["resourcepack", "disable"]).unwrap().command,
            Command::ResourcePackDisable
        );
    }

    #[test]
    fn rejects_unknown_commands_and_options() {
        assert!(parse(&["frobnicate"]).is_err());
        assert!(parse(&["plugin", "add"]).is_err());
        assert!(parse(&["plugin", "add", "x.jar", "--bogus"]).is_err());
        assert!(parse(&["config", "set"]).is_err());
        assert!(parse(&["--data-dir"]).is_err());
        assert!(parse(&["up", "extra"]).is_err());
    }

    #[test]
    fn formats_bytes_and_display_values() {
        assert_eq!(human_bytes(512), "512 B");
        assert_eq!(human_bytes(2048), "2.0 KiB");
        assert_eq!(human_bytes(2 * 1024 * 1024), "2.00 MiB");
        assert_eq!(display_value("a\nb\tc"), "a\\nb\\tc");
    }
}
