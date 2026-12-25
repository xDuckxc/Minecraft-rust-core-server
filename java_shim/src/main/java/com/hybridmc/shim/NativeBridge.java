package com.hybridmc.shim;

import com.hybridmc.shim.ipc.RingBuffer;
import java.lang.management.ManagementFactory;
import java.lang.management.MemoryUsage;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import org.bukkit.Bukkit;
import org.bukkit.Server;
import org.bukkit.entity.Player;
import org.bukkit.event.block.BlockBreakEvent;
import org.bukkit.event.player.AsyncPlayerChatEvent;
import org.bukkit.event.player.PlayerJoinEvent;
import org.bukkit.plugin.PluginManager;

/**
 * JNI entrypoint invoked once per tick by {@code crates/mc_jvm_bridge}.
 */
public final class NativeBridge {
    private static final int EVENT_PLAYER_JOIN = 1;
    private static final int EVENT_PLAYER_QUIT = 2;
    private static final int EVENT_ASYNC_PLAYER_CHAT = 3;
    private static final int EVENT_BLOCK_BREAK = 4;
    private static final int EVENT_COMMAND = 5;

    private static final int CMD_SEND_MESSAGE = 1;
    private static final int CMD_BROADCAST = 2;
    private static final int CMD_CANCEL_BLOCK_BREAK = 3;
    private static final int CMD_LOG = 4;

    private static final int MAX_EVENTS_PER_TICK = 512;

    private static RingBuffer eventRing;
    private static RingBuffer commandRing;
    private static PluginManager pluginManager = new PluginManager();
    private static PluginLoader pluginLoader = new PluginLoader();
    private static final Map<UUID, Player> players = new ConcurrentHashMap<>();

    private NativeBridge() {}

    public static void init(ByteBuffer eventBuf, ByteBuffer commandBuf) {
        eventRing = new RingBuffer(eventBuf);
        commandRing = new RingBuffer(commandBuf);
        pluginManager = new PluginManager();
        pluginLoader = new PluginLoader();
        players.clear();

        Bukkit.setServer(new Server() {
            @Override
            public String getVersion() {
                return "1.21.4-HybridMC-RS";
            }

            @Override
            public void broadcastMessage(String message) {
                pushBroadcast(message);
            }

            @Override
            public Player getPlayer(UUID uuid) {
                return players.get(uuid);
            }

            @Override
            public PluginManager getPluginManager() {
                return pluginManager;
            }
        });
    }

    public static int loadPlugins(String pluginsDir) {
        if (pluginsDir == null || pluginsDir.isBlank()) {
            return 0;
        }
        return pluginLoader.loadAll(Path.of(pluginsDir));
    }

    /** Single JNI crossing per tick: drains events and dispatches to Bukkit listeners. */
    public static void flushTick() {
        if (eventRing == null || commandRing == null) {
            return;
        }
        for (int i = 0; i < MAX_EVENTS_PER_TICK; i++) {
            RingBuffer.Record rec = eventRing.tryPop();
            if (rec == null) {
                break;
            }
            try {
                dispatchEvent(rec.typeId(), rec.payload());
            } catch (Throwable err) {
                pushLog((byte) 3, "Event dispatch failed: " + err.getMessage());
            }
        }
    }

    private static void dispatchEvent(int typeId, byte[] payload) {
        ByteBuffer buf = ByteBuffer.wrap(payload).order(ByteOrder.LITTLE_ENDIAN);
        switch (typeId) {
            case EVENT_PLAYER_JOIN -> {
                UUID uuid = readUuid(buf);
                int nameLen = Short.toUnsignedInt(buf.getShort());
                String username = readUtf8(buf, nameLen);
                Player player = new Player(uuid, username, NativeBridge::pushSendMessage);
                players.put(uuid, player);
                pluginManager.callEvent(new PlayerJoinEvent(player, username + " joined the game"));
            }
            case EVENT_PLAYER_QUIT -> {
                UUID uuid = readUuid(buf);
                players.remove(uuid);
            }
            case EVENT_ASYNC_PLAYER_CHAT -> {
                UUID uuid = readUuid(buf);
                int nameLen = Short.toUnsignedInt(buf.getShort());
                int msgLen = Short.toUnsignedInt(buf.getShort());
                String username = readUtf8(buf, nameLen);
                String message = readUtf8(buf, msgLen);
                Player player = players.computeIfAbsent(
                        uuid, id -> new Player(id, username, NativeBridge::pushSendMessage));
                pluginManager.callEvent(new AsyncPlayerChatEvent(player, message));
            }
            case EVENT_BLOCK_BREAK -> {
                UUID uuid = readUuid(buf);
                int x = buf.getInt();
                int y = buf.getInt();
                int z = buf.getInt();
                Player player = players.computeIfAbsent(
                        uuid, id -> new Player(id, "unknown", NativeBridge::pushSendMessage));
                BlockBreakEvent event = new BlockBreakEvent(player, x, y, z);
                pluginManager.callEvent(event);
                if (event.isCancelled()) {
                    pushCancelBlockBreak(uuid, x, y, z);
                }
            }
            case EVENT_COMMAND -> {
                UUID uuid = readUuid(buf);
                int cmdLen = Short.toUnsignedInt(buf.getShort());
                String command = readUtf8(buf, cmdLen);
                Player player = players.computeIfAbsent(
                        uuid, id -> new Player(id, "unknown", NativeBridge::pushSendMessage));
                pluginLoader.dispatchCommand(player, command);
            }
            default -> pushLog((byte) 2, "Ignoring unknown IPC event type " + typeId);
        }
    }

    private static UUID readUuid(ByteBuffer buf) {
        long msb = buf.getLong();
        long lsb = buf.getLong();
        return new UUID(msb, lsb);
    }

    private static String readUtf8(ByteBuffer buf, int len) {
        byte[] bytes = new byte[len];
        buf.get(bytes);
        return new String(bytes, StandardCharsets.UTF_8);
    }

    private static void pushSendMessage(UUID uuid, String message) {
        if (commandRing == null || uuid == null || message == null) {
            return;
        }
        byte[] msg = message.getBytes(StandardCharsets.UTF_8);
        ByteBuffer out = ByteBuffer.allocate(18 + msg.length).order(ByteOrder.LITTLE_ENDIAN);
        out.putLong(uuid.getMostSignificantBits());
        out.putLong(uuid.getLeastSignificantBits());
        out.putShort((short) msg.length);
        out.put(msg);
        commandRing.tryPush(CMD_SEND_MESSAGE, out.array());
    }

    private static void pushBroadcast(String message) {
        if (commandRing == null || message == null) {
            return;
        }
        byte[] msg = message.getBytes(StandardCharsets.UTF_8);
        ByteBuffer out = ByteBuffer.allocate(2 + msg.length).order(ByteOrder.LITTLE_ENDIAN);
        out.putShort((short) msg.length);
        out.put(msg);
        commandRing.tryPush(CMD_BROADCAST, out.array());
    }

    private static void pushCancelBlockBreak(UUID uuid, int x, int y, int z) {
        if (commandRing == null || uuid == null) {
            return;
        }
        ByteBuffer out = ByteBuffer.allocate(28).order(ByteOrder.LITTLE_ENDIAN);
        out.putLong(uuid.getMostSignificantBits());
        out.putLong(uuid.getLeastSignificantBits());
        out.putInt(x);
        out.putInt(y);
        out.putInt(z);
        commandRing.tryPush(CMD_CANCEL_BLOCK_BREAK, out.array());
    }

    private static void pushLog(byte level, String message) {
        if (commandRing == null || message == null) {
            return;
        }
        byte[] msg = message.getBytes(StandardCharsets.UTF_8);
        ByteBuffer out = ByteBuffer.allocate(3 + msg.length).order(ByteOrder.LITTLE_ENDIAN);
        out.put(level);
        out.putShort((short) msg.length);
        out.put(msg);
        commandRing.tryPush(CMD_LOG, out.array());
    }

    public static long heapUsedBytes() {
        MemoryUsage usage = ManagementFactory.getMemoryMXBean().getHeapMemoryUsage();
        return usage.getUsed();
    }

    public static long heapCommittedBytes() {
        MemoryUsage usage = ManagementFactory.getMemoryMXBean().getHeapMemoryUsage();
        return usage.getCommitted();
    }

    public static long heapMaxBytes() {
        MemoryUsage usage = ManagementFactory.getMemoryMXBean().getHeapMemoryUsage();
        return usage.getMax();
    }

    public static void requestGc() {
        System.gc();
    }

    /** Allocates and touches {@code megabytes} MiB of temporary arrays for GC/ZUncommit tests. */
    public static long allocateSyntheticLoad(int megabytes) {
        int clamped = Math.max(1, Math.min(megabytes, 1024));
        byte[][] blocks = new byte[clamped][];
        long checksum = 0;
        for (int i = 0; i < clamped; i++) {
            byte[] block = new byte[1024 * 1024];
            for (int off = 0; off < block.length; off += 4096) {
                block[off] = (byte) (i + off);
            }
            checksum += block[0];
            blocks[i] = block;
        }
        blocks = null;
        return checksum;
    }

    public static void shutdown() {
        pluginLoader.unloadAll();
        pluginManager.clearAll();
        players.clear();
    }
}
