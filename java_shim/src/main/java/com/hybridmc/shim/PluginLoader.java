package com.hybridmc.shim;

import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.net.URL;
import java.net.URLClassLoader;
import java.nio.charset.StandardCharsets;
import java.nio.file.DirectoryStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.jar.JarEntry;
import java.util.jar.JarFile;
import java.util.logging.Level;
import java.util.logging.Logger;
import org.bukkit.command.CommandExecutor;
import org.bukkit.command.CommandSender;
import org.bukkit.command.PluginCommand;
import org.bukkit.plugin.java.JavaPlugin;

/**
 * Scans {@code ${SERVER_DATA_DIR}/plugins/*.jar}, parses {@code plugin.yml},
 * and loads each plugin inside its own isolated {@link URLClassLoader}.
 */
public final class PluginLoader {
    private static final Logger LOGGER = Logger.getLogger("HybridMC-PluginLoader");

    private record LoadedPlugin(JavaPlugin plugin, URLClassLoader classLoader) {}

    private final List<LoadedPlugin> loaded = new ArrayList<>();

    public record PluginDescriptor(String name, String main, String version) {}

    public static PluginDescriptor parsePluginYml(InputStream in) throws IOException {
        Map<String, String> values = new HashMap<>();
        try (BufferedReader reader = new BufferedReader(new InputStreamReader(in, StandardCharsets.UTF_8))) {
            String line;
            while ((line = reader.readLine()) != null) {
                if (line.isEmpty() || Character.isWhitespace(line.charAt(0))) {
                    continue;
                }
                String trimmed = line.trim();
                if (trimmed.isEmpty() || trimmed.startsWith("#")) {
                    continue;
                }
                int colon = trimmed.indexOf(':');
                if (colon <= 0) {
                    continue;
                }
                String key = trimmed.substring(0, colon).trim();
                String val = trimmed.substring(colon + 1).trim();
                int comment = val.indexOf(" #");
                if (comment >= 0) {
                    val = val.substring(0, comment).trim();
                }
                if ((val.startsWith("\"") && val.endsWith("\"") && val.length() >= 2)
                        || (val.startsWith("'") && val.endsWith("'") && val.length() >= 2)) {
                    val = val.substring(1, val.length() - 1);
                }
                values.put(key, val);
            }
        }
        String name = values.get("name");
        String main = values.get("main");
        String version = values.getOrDefault("version", "0.0.0");
        if (name == null || name.isBlank() || main == null || main.isBlank()) {
            throw new IOException("plugin.yml must declare non-empty 'name' and 'main'");
        }
        return new PluginDescriptor(name, main, version);
    }

    public int loadAll(Path pluginsDir) {
        if (pluginsDir == null || !Files.isDirectory(pluginsDir)) {
            return 0;
        }
        Path canonicalRoot;
        try {
            canonicalRoot = pluginsDir.toRealPath();
        } catch (IOException err) {
            LOGGER.log(Level.WARNING, "Failed to resolve plugins directory: " + pluginsDir, err);
            return 0;
        }
        int count = 0;
        try (DirectoryStream<Path> stream = Files.newDirectoryStream(canonicalRoot, "*.jar")) {
            List<Path> jars = new ArrayList<>();
            for (Path jar : stream) {
                jars.add(jar);
            }
            Collections.sort(jars);
            for (Path jarPath : jars) {
                try {
                    Path realJar = jarPath.toRealPath();
                    if (!realJar.startsWith(canonicalRoot)) {
                        LOGGER.warning("Rejected plugin outside plugins directory: " + jarPath);
                        continue;
                    }
                    if (loadSingle(realJar)) {
                        count++;
                    }
                } catch (Throwable err) {
                    LOGGER.log(Level.SEVERE, "Failed to load plugin JAR: " + jarPath, err);
                }
            }
        } catch (IOException err) {
            LOGGER.log(Level.SEVERE, "Failed to scan plugins directory: " + canonicalRoot, err);
        }
        return count;
    }

    private boolean loadSingle(Path jarPath) throws Exception {
        PluginDescriptor descriptor;
        try (JarFile jar = new JarFile(jarPath.toFile())) {
            JarEntry entry = jar.getJarEntry("plugin.yml");
            if (entry == null) {
                LOGGER.warning("Skipping JAR without plugin.yml: " + jarPath.getFileName());
                return false;
            }
            try (InputStream in = jar.getInputStream(entry)) {
                descriptor = parsePluginYml(in);
            }
        }

        URL url = jarPath.toUri().toURL();
        URLClassLoader loader = new URLClassLoader(new URL[] { url }, PluginLoader.class.getClassLoader());
        try {
            Class<?> mainClass = Class.forName(descriptor.main(), true, loader);
            if (!JavaPlugin.class.isAssignableFrom(mainClass)) {
                throw new IllegalArgumentException(
                        "Main class " + descriptor.main() + " does not extend org.bukkit.plugin.java.JavaPlugin");
            }
            JavaPlugin plugin = mainClass.asSubclass(JavaPlugin.class).getDeclaredConstructor().newInstance();
            plugin.initializeMetadata(descriptor.name(), descriptor.version());
            plugin.setEnabled(true);
            plugin.onEnable();
            loaded.add(new LoadedPlugin(plugin, loader));
            LOGGER.info("Enabled plugin " + descriptor.name() + " v" + descriptor.version());
            return true;
        } catch (Throwable err) {
            try {
                loader.close();
            } catch (IOException ignored) {
                // Best-effort cleanup.
            }
            throw err;
        }
    }

    public boolean dispatchCommand(CommandSender sender, String rawCommand) {
        if (rawCommand == null || rawCommand.isBlank()) {
            return false;
        }
        String trimmed = rawCommand.startsWith("/") ? rawCommand.substring(1) : rawCommand;
        String[] parts = trimmed.trim().split("\\s+");
        if (parts.length == 0 || parts[0].isEmpty()) {
            return false;
        }
        String label = parts[0].toLowerCase();
        String[] args = new String[parts.length - 1];
        System.arraycopy(parts, 1, args, 0, args.length);
        for (LoadedPlugin lp : loaded) {
            PluginCommand cmd = lp.plugin().getRegisteredCommands().get(label);
            if (cmd == null) {
                continue;
            }
            CommandExecutor exec = cmd.getExecutor();
            if (exec == null) {
                continue;
            }
            try {
                return exec.onCommand(sender, cmd.getCommand(), label, args);
            } catch (Throwable err) {
                LOGGER.log(Level.SEVERE, "Command /" + label + " threw in plugin " + lp.plugin().getName(), err);
                return false;
            }
        }
        return false;
    }

    public void unloadAll() {
        for (int i = loaded.size() - 1; i >= 0; i--) {
            LoadedPlugin lp = loaded.get(i);
            try {
                lp.plugin().setEnabled(false);
                lp.plugin().onDisable();
            } catch (Throwable err) {
                LOGGER.log(Level.SEVERE, "Error disabling plugin " + lp.plugin().getName(), err);
            }
            try {
                lp.classLoader().close();
            } catch (IOException ignored) {
                // Best-effort cleanup.
            }
        }
        loaded.clear();
    }

    public int count() {
        return loaded.size();
    }
}
