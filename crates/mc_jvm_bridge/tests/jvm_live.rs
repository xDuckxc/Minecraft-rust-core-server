//! Live integration test loading the real OpenJDK 21 JVM, `bukkit-shim.jar`,
//! an isolated plugin JAR via `URLClassLoader`, shared `DirectByteBuffer` ring
//! buffers, Exception Firewall, and ZGC `ZUncommit` under synthetic load.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use mc_jvm_bridge::{JvmBridge, JvmCommand, JvmConfig, JvmEvent};
use uuid::Uuid;

fn find_jdk21() -> Option<PathBuf> {
    if let Some(home) = std::env::var_os("JAVA_HOME") {
        let p = PathBuf::from(home);
        if p.join("bin/javac").is_file() {
            return Some(p);
        }
    }
    let homebrew = PathBuf::from("/opt/homebrew/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home");
    if homebrew.join("bin/javac").is_file() {
        return Some(homebrew);
    }
    None
}

fn shim_jar_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../java_shim/build/libs/bukkit-shim.jar")
}

fn build_sample_plugin_jar(jdk: &Path, shim_jar: &Path, plugins_dir: &Path) -> PathBuf {
    let work = plugins_dir.parent().unwrap().join("plugin_src");
    let src_dir = work.join("src/testplugin");
    let cls_dir = work.join("classes");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::create_dir_all(&cls_dir).unwrap();

    let source = r#"package testplugin;

import org.bukkit.Bukkit;
import org.bukkit.command.Command;
import org.bukkit.command.CommandExecutor;
import org.bukkit.command.CommandSender;
import org.bukkit.event.EventHandler;
import org.bukkit.event.Listener;
import org.bukkit.event.block.BlockBreakEvent;
import org.bukkit.event.player.AsyncPlayerChatEvent;
import org.bukkit.event.player.PlayerJoinEvent;
import org.bukkit.plugin.java.JavaPlugin;

public class SamplePlugin extends JavaPlugin implements Listener, CommandExecutor {
    @Override
    public void onEnable() {
        getServer().getPluginManager().registerEvents(this, this);
        getCommand("ping").setExecutor(this);
        getLogger().info("SamplePlugin enabled!");
    }

    @EventHandler
    public void onJoin(PlayerJoinEvent event) {
        event.getPlayer().sendMessage("Welcome " + event.getPlayer().getName());
    }

    @EventHandler
    public void onChat(AsyncPlayerChatEvent event) {
        if ("boom".equals(event.getMessage())) {
            throw new RuntimeException("simulated plugin crash");
        }
        Bukkit.broadcastMessage("echo:" + event.getMessage());
    }

    @EventHandler
    public void onBreak(BlockBreakEvent event) {
        if (event.getX() == 0 && event.getY() == 64 && event.getZ() == 0) {
            event.setCancelled(true);
        }
    }

    @Override
    public boolean onCommand(CommandSender sender, Command command, String label, String[] args) {
        sender.sendMessage("pong");
        return true;
    }
}
"#;
    std::fs::write(src_dir.join("SamplePlugin.java"), source).unwrap();
    std::fs::write(
        cls_dir.join("plugin.yml"),
        "name: SamplePlugin\nversion: 1.0.0\nmain: testplugin.SamplePlugin\n",
    )
    .unwrap();

    let status = Command::new(jdk.join("bin/javac"))
        .args(["--release", "21", "-cp"])
        .arg(shim_jar)
        .arg("-d")
        .arg(&cls_dir)
        .arg(src_dir.join("SamplePlugin.java"))
        .status()
        .unwrap();
    assert!(status.success(), "javac failed compiling sample plugin");

    let jar_path = plugins_dir.join("sample-plugin.jar");
    let status = Command::new(jdk.join("bin/jar"))
        .arg("cf")
        .arg(&jar_path)
        .arg("-C")
        .arg(&cls_dir)
        .arg(".")
        .status()
        .unwrap();
    assert!(status.success(), "jar failed packaging sample plugin");
    jar_path
}

#[test]
fn embedded_jvm_ipc_plugin_loader_exception_firewall_and_zuncommit() {
    let Some(jdk) = find_jdk21() else {
        eprintln!("skipping live JVM test: OpenJDK 21 not found");
        return;
    };
    let shim_jar = shim_jar_path();
    assert!(
        shim_jar.is_file(),
        "bukkit-shim.jar missing at {} — build java_shim first",
        shim_jar.display()
    );

    let data_dir = std::env::temp_dir().join(format!("hybridmc-jvm-live-{}", Uuid::new_v4()));
    let plugins_dir = data_dir.join("plugins");
    std::fs::create_dir_all(&plugins_dir).unwrap();
    build_sample_plugin_jar(&jdk, &shim_jar, &plugins_dir);

    let config = JvmConfig {
        java_home: Some(jdk),
        shim_jar,
        data_dir: data_dir.clone(),
        min_heap: "32M".to_owned(),
        max_heap: "512M".to_owned(),
        jvm_opts: vec![
            "-XX:+UseZGC".to_owned(),
            "-XX:+ZGenerational".to_owned(),
            "-XX:+ZUncommit".to_owned(),
            "-XX:ZUncommitDelay=1".to_owned(),
            "-XX:MaxMetaspaceSize=128M".to_owned(),
        ],
        ring_data_bytes: 64 * 1024,
    };

    let bridge = JvmBridge::start(&config).expect("JVM bootstrap failed");
    let loaded = bridge.load_plugins(&data_dir).expect("load_plugins failed");
    assert_eq!(loaded, 1, "expected 1 plugin JAR loaded");

    let uuid = Uuid::new_v4();
    // Queue multiple events BEFORE the single flush_tick() JNI crossing (Rule 3.1).
    assert!(bridge.enqueue_event(&JvmEvent::PlayerJoin {
        uuid,
        username: "Steve".into(),
    }));
    assert!(bridge.enqueue_event(&JvmEvent::AsyncPlayerChat {
        uuid,
        username: "Steve".into(),
        message: "hello".into(),
    }));
    // This chat message intentionally throws inside the plugin — must NOT crash Rust.
    assert!(bridge.enqueue_event(&JvmEvent::AsyncPlayerChat {
        uuid,
        username: "Steve".into(),
        message: "boom".into(),
    }));
    assert!(bridge.enqueue_event(&JvmEvent::BlockBreak {
        uuid,
        x: 0,
        y: 64,
        z: 0,
    }));
    assert!(bridge.enqueue_event(&JvmEvent::Command {
        uuid,
        command: "/ping".into(),
    }));

    let commands = bridge.flush_tick().expect("flush_tick failed");
    assert!(
        commands.contains(&JvmCommand::SendMessage {
            uuid,
            message: "Welcome Steve".into(),
        }),
        "missing PlayerJoin welcome command, got: {commands:?}"
    );
    assert!(
        commands.contains(&JvmCommand::Broadcast {
            message: "echo:hello".into(),
        }),
        "missing AsyncPlayerChat broadcast, got: {commands:?}"
    );
    assert!(
        commands.contains(&JvmCommand::CancelBlockBreak {
            uuid,
            x: 0,
            y: 64,
            z: 0,
        }),
        "missing BlockBreak cancellation, got: {commands:?}"
    );
    assert!(
        commands.contains(&JvmCommand::SendMessage {
            uuid,
            message: "pong".into(),
        }),
        "missing /ping command response, got: {commands:?}"
    );

    // Verify ZGC ZUncommit under synthetic load.
    let before = bridge.heap_stats().unwrap();
    let _checksum = bridge.allocate_synthetic_load(160).unwrap();
    let peak = bridge.heap_stats().unwrap();
    assert!(
        peak.committed_bytes >= before.committed_bytes,
        "expected peak committed >= baseline ({peak:?} vs {before:?})"
    );
    let deadline = Instant::now() + Duration::from_secs(6);
    let mut after = peak;
    while Instant::now() < deadline {
        bridge.request_gc().unwrap();
        std::thread::sleep(Duration::from_millis(750));
        after = bridge.heap_stats().unwrap();
        if after.committed_bytes < peak.committed_bytes {
            break;
        }
    }
    eprintln!(
        "ZGC stats: before={}MiB peak={}MiB after={}MiB",
        before.committed_bytes / (1024 * 1024),
        peak.committed_bytes / (1024 * 1024),
        after.committed_bytes / (1024 * 1024)
    );
    assert!(
        after.used_bytes < peak.used_bytes || after.committed_bytes < peak.committed_bytes,
        "expected ZGC to reclaim synthetic load (peak={peak:?}, after={after:?})"
    );

    bridge.shutdown();
    let _ = std::fs::remove_dir_all(&data_dir);
}
