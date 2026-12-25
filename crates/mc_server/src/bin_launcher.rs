//! HybridMC-RS Single-File Launcher
//! 
//! Compile with: `cargo build --release --bin hybridmc-launcher`
//! This creates a standalone executable that can:
//! 1. Initialize a new server
//! 2. Run the server
//! 3. Manage configuration
//! All in one .exe file

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn main() {
    let args: Vec<String> = env::args().collect();
    
    // Get data directory
    let data_dir = env::var("HYBRIDMC_DATA_DIR")
        .unwrap_or_else(|_| "./local_data".to_string());
    
    let data_path = PathBuf::from(&data_dir);
    
    // Create data directory if not exists
    let _ = fs::create_dir_all(&data_path);
    
    // Parse command
    let command = if args.len() > 1 {
        args[1].as_str()
    } else {
        "up"
    };
    
    match command {
        "init" => cmd_init(&data_path),
        "up" | "serve" | "run" | "start" => cmd_up(&data_path),
        "down" | "stop" => cmd_down(&data_path),
        "config" => cmd_config(&data_path, &args[2..]),
        "status" => cmd_status(&data_path),
        "help" | "-h" | "--help" => cmd_help(),
        "version" | "-v" | "--version" => cmd_version(),
        _ => {
            eprintln!("Unknown command: {}", command);
            eprintln!("Run 'hybridmc help' for usage");
            std::process::exit(1);
        }
    }
}

/// Initialize a new server
fn cmd_init(data_path: &Path) {
    println!("🎮 Initializing HybridMC-RS server...");
    
    // Create directories
    let dirs = ["world", "plugins", "resourcepacks", "worlds"];
    for dir in &dirs {
        let path = data_path.join(dir);
        fs::create_dir_all(&path).unwrap_or_else(|_| {
            eprintln!("Warning: Could not create {}", path.display());
        });
    }
    
    // Create default server.env
    let config_path = data_path.join("server.env");
    if !config_path.exists() {
        let default_config = r#"# HybridMC-RS Server Configuration
# Server port (default: 25565)
SERVER_PORT=25565

# Server description
MOTD=HybridMC-RS Server

# Maximum players
MAX_PLAYERS=60

# View distance (2-32, default 8)
VIEW_DISTANCE=8

# Enable embedded JVM and plugins
JVM_ENABLED=false

# World name
WORLD_NAME=world

# Online mode (requires online-mode feature)
ONLINE_MODE=false

# Auto-scaling parameters
STANDBY_IDLE_SECS=120
HARD_RSS_LIMIT_MB=5800

# Analysis reporting
ANALYSIS_ENABLED=true
ANALYSIS_INTERVAL_SECS=30
"#;
        fs::write(&config_path, default_config)
            .expect("Failed to create server.env");
        println!("✅ Created server.env");
    }
    
    println!("✅ Server initialized in: {}", data_path.display());
    println!();
    println!("Next steps:");
    println!("1. Run: hybridmc up");
    println!("2. Connect Minecraft client to: localhost:25565");
    println!("3. Configure: hybridmc config set MOTD 'My Server'");
}

/// Run the server
fn cmd_up(data_path: &Path) {
    println!("🚀 Starting HybridMC-RS server...");
    println!("   Data directory: {}", data_path.display());
    
    // Check if we can run cargo
    if !Path::new("Cargo.toml").exists() {
        eprintln!("❌ Error: Cargo.toml not found");
        eprintln!("   Make sure you're in the HybridMC-RS root directory");
        std::process::exit(1);
    }
    
    // Set environment
    let status = Command::new("cargo")
        .arg("run")
        .arg("-p")
        .arg("mc_server")
        .arg("--release")
        .env("SERVER_DATA_DIR", data_path)
        .env("RUST_LOG", "info")
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .expect("Failed to run cargo");
    
    if !status.success() {
        eprintln!("❌ Server failed to start");
        std::process::exit(status.code().unwrap_or(1));
    }
}

/// Stop the server (for Docker)
fn cmd_down(_data_path: &Path) {
    println!("🛑 Stopping server...");
    let _ = Command::new("docker")
        .arg("compose")
        .arg("down")
        .status();
}

/// Manage configuration
fn cmd_config(data_path: &Path, args: &[String]) {
    let config_path = data_path.join("server.env");
    
    if args.is_empty() {
        eprintln!("Usage: hybridmc config [list|get|set|unset] [KEY] [VALUE]");
        return;
    }
    
    match args[0].as_str() {
        "list" => {
            println!("Server configuration:");
            if let Ok(content) = fs::read_to_string(&config_path) {
                for line in content.lines() {
                    if !line.is_empty() && !line.starts_with('#') {
                        println!("  {}", line);
                    }
                }
            }
        }
        "get" => {
            if args.len() < 2 {
                eprintln!("Usage: hybridmc config get KEY");
                return;
            }
            let key = &args[1];
            if let Ok(content) = fs::read_to_string(&config_path) {
                for line in content.lines() {
                    if line.starts_with(&format!("{}=", key)) {
                        println!("{}", &line[key.len() + 1..]);
                        return;
                    }
                }
            }
            println!("(not set)");
        }
        "set" => {
            if args.len() < 3 {
                eprintln!("Usage: hybridmc config set KEY VALUE");
                return;
            }
            let key = &args[1];
            let value = &args[2];
            
            let content = fs::read_to_string(&config_path)
                .unwrap_or_default();
            
            let lines: Vec<&str> = content.lines().collect();
            let mut found = false;
            let mut new_content = String::new();
            
            for line in lines {
                if line.starts_with(&format!("{}=", key)) {
                    new_content.push_str(&format!("{}={}\n", key, value));
                    found = true;
                } else if !line.is_empty() {
                    new_content.push_str(line);
                    new_content.push('\n');
                }
            }
            
            if !found {
                new_content.push_str(&format!("{}={}\n", key, value));
            }
            
            fs::write(&config_path, new_content)
                .expect("Failed to write config");
            println!("✅ Set {} = {}", key, value);
        }
        "unset" => {
            if args.len() < 2 {
                eprintln!("Usage: hybridmc config unset KEY");
                return;
            }
            let key = &args[1];
            
            let content = fs::read_to_string(&config_path)
                .unwrap_or_default();
            let lines: Vec<&str> = content.lines().collect();
            let mut new_content = String::new();
            
            for line in lines {
                if !line.starts_with(&format!("{}=", key)) && !line.is_empty() {
                    new_content.push_str(line);
                    new_content.push('\n');
                }
            }
            
            fs::write(&config_path, new_content)
                .expect("Failed to write config");
            println!("✅ Unset {}", key);
        }
        _ => {
            eprintln!("Unknown config command: {}", args[0]);
        }
    }
}

/// Show server status
fn cmd_status(data_path: &Path) {
    let analysis_path = data_path.join("analysis").join("latest.json");
    
    if analysis_path.exists() {
        println!("📊 Server is running");
        if let Ok(content) = fs::read_to_string(&analysis_path) {
            println!("Analysis data:\n{}", content);
        }
    } else {
        println!("Server status: not running");
        println!("Run 'hybridmc up' to start the server");
    }
}

/// Show help
fn cmd_help() {
    println!("HybridMC-RS - Minecraft 1.21.4 Server in Rust");
    println!();
    println!("Usage: hybridmc [COMMAND] [OPTIONS]");
    println!();
    println!("Commands:");
    println!("  init              Initialize a new server");
    println!("  up, serve, start  Run the server");
    println!("  down, stop        Stop the server");
    println!("  config            Manage configuration");
    println!("  status            Show server status");
    println!("  help              Show this help message");
    println!("  version           Show version");
    println!();
    println!("Config subcommands:");
    println!("  config list       List all configuration");
    println!("  config get KEY    Get a configuration value");
    println!("  config set KEY VALUE  Set a configuration value");
    println!("  config unset KEY  Remove a configuration value");
    println!();
    println!("Environment variables:");
    println!("  HYBRIDMC_DATA_DIR  Server data directory (default: ./local_data)");
    println!();
    println!("Examples:");
    println!("  hybridmc init");
    println!("  hybridmc up");
    println!("  hybridmc config set MOTD 'My Server'");
    println!("  hybridmc config get MAX_PLAYERS");
}

/// Show version
fn cmd_version() {
    println!("HybridMC-RS v0.1.0");
    println!("Protocol: 1.21.4 (769)");
}
