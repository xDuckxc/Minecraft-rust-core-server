package org.bukkit;

import java.util.UUID;

public final class Bukkit {
    private static Server server;

    private Bukkit() {}

    public static void setServer(Server instance) {
        server = instance;
    }

    public static Server getServer() {
        return server;
    }

    public static void broadcastMessage(String message) {
        if (server != null) {
            server.broadcastMessage(message);
        }
    }

    public static org.bukkit.entity.Player getPlayer(UUID uuid) {
        return server == null ? null : server.getPlayer(uuid);
    }

    public static org.bukkit.plugin.PluginManager getPluginManager() {
        return server == null ? null : server.getPluginManager();
    }
}
