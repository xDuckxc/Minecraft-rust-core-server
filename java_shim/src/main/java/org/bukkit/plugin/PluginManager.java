package org.bukkit.plugin;

import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.logging.Level;
import java.util.logging.Logger;
import org.bukkit.event.Cancellable;
import org.bukkit.event.Event;
import org.bukkit.event.EventHandler;
import org.bukkit.event.Listener;
import org.bukkit.plugin.java.JavaPlugin;

/** Dispatches Bukkit events to registered {@link Listener} instances with crash isolation. */
public final class PluginManager {
    private static final Logger LOGGER = Logger.getLogger("HybridMC-PluginManager");

    private record Handler(Object owner, Listener listener, Method method, boolean ignoreCancelled) {}

    private final Map<Class<?>, List<Handler>> handlers = new ConcurrentHashMap<>();

    public void registerEvents(Listener listener, JavaPlugin plugin) {
        if (listener == null) {
            return;
        }
        for (Method method : listener.getClass().getMethods()) {
            EventHandler annotation = method.getAnnotation(EventHandler.class);
            if (annotation == null || method.getParameterCount() != 1) {
                continue;
            }
            Class<?> paramType = method.getParameterTypes()[0];
            if (!Event.class.isAssignableFrom(paramType)) {
                continue;
            }
            method.setAccessible(true);
            handlers.computeIfAbsent(paramType, ignored -> new ArrayList<>())
                    .add(new Handler(plugin, listener, method, annotation.ignoreCancelled()));
        }
    }

    public void callEvent(Event event) {
        if (event == null) {
            return;
        }
        List<Handler> list = handlers.get(event.getClass());
        if (list == null || list.isEmpty()) {
            return;
        }
        boolean cancellable = event instanceof Cancellable;
        for (Handler handler : new ArrayList<>(list)) {
            if (cancellable && !handler.ignoreCancelled() && ((Cancellable) event).isCancelled()) {
                continue;
            }
            try {
                handler.method().invoke(handler.listener(), event);
            } catch (Throwable err) {
                Throwable cause = err.getCause() != null ? err.getCause() : err;
                LOGGER.log(
                        Level.SEVERE,
                        "Plugin listener " + handler.listener().getClass().getName()
                                + " threw on " + event.getEventName(),
                        cause);
            }
        }
    }

    public void clearAll() {
        handlers.clear();
    }
}
