package org.bukkit.entity;

import java.util.UUID;
import java.util.function.BiConsumer;
import org.bukkit.command.CommandSender;

public class Player implements CommandSender {
    private final UUID uniqueId;
    private final String name;
    private final BiConsumer<UUID, String> messageSink;

    public Player(UUID uniqueId, String name, BiConsumer<UUID, String> messageSink) {
        this.uniqueId = uniqueId;
        this.name = name;
        this.messageSink = messageSink;
    }

    public UUID getUniqueId() {
        return uniqueId;
    }

    @Override
    public String getName() {
        return name;
    }

    @Override
    public void sendMessage(String message) {
        if (messageSink != null && message != null) {
            messageSink.accept(uniqueId, message);
        }
    }
}
