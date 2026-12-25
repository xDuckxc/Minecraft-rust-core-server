package org.bukkit.plugin.java;

import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.logging.Logger;
import org.bukkit.Bukkit;
import org.bukkit.Server;
import org.bukkit.command.PluginCommand;

/** Minimal Bukkit v0.1 {@code JavaPlugin} base class. */
public abstract class JavaPlugin {
    private String name = getClass().getSimpleName();
    private String version = "0.0.0";
    private Logger logger = Logger.getLogger(name);
    private boolean enabled;
    private final Map<String, PluginCommand> commands = new ConcurrentHashMap<>();

    public final void initializeMetadata(String pluginName, String pluginVersion) {
        if (pluginName != null && !pluginName.isBlank()) {
            this.name = pluginName;
        }
        if (pluginVersion != null && !pluginVersion.isBlank()) {
            this.version = pluginVersion;
        }
        this.logger = Logger.getLogger(this.name);
    }

    public void onEnable() {}

    public void onDisable() {}

    public final String getName() {
        return name;
    }

    public final String getVersion() {
        return version;
    }

    public final Logger getLogger() {
        return logger;
    }

    public final Server getServer() {
        return Bukkit.getServer();
    }

    public final boolean isEnabled() {
        return enabled;
    }

    public final void setEnabled(boolean enabled) {
        this.enabled = enabled;
    }

    public PluginCommand getCommand(String commandName) {
        if (commandName == null) {
            return null;
        }
        return commands.computeIfAbsent(commandName.toLowerCase(), PluginCommand::new);
    }

    public Map<String, PluginCommand> getRegisteredCommands() {
        return commands;
    }
}
