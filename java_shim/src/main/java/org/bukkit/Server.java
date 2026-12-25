package org.bukkit;

import java.util.UUID;
import org.bukkit.entity.Player;
import org.bukkit.plugin.PluginManager;

public interface Server {
    String getVersion();
    void broadcastMessage(String message);
    Player getPlayer(UUID uuid);
    PluginManager getPluginManager();
}
