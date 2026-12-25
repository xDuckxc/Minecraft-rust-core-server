package com.hybridmc.shim;

/**
 * Placeholder shim JAR built by Docker stage 1.
 *
 * <p>The real {@code org.bukkit.*} API shim and embedded JVM bootstrap are
 * implemented in Milestone 4 (crates/mc_jvm_bridge + java_shim). Until then
 * this minimal class only verifies that the Gradle build and container
 * packaging pipeline work end to end.
 */
public final class BukkitShim {
    private BukkitShim() {}

    public static String version() {
        return "0.1.0-placeholder";
    }
}
