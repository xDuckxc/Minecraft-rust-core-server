# java_shim

Gradle project that produces `build/libs/bukkit-shim.jar`, copied into the
runtime Docker image at `/app/lib/bukkit-shim.jar`.

**Status:** minimal placeholder. The real Bukkit API shim, JVM bootstrap bridge
and JNI integration arrive in Milestone 4 (`crates/mc_jvm_bridge`). This stub
exists so the multi-stage Docker build succeeds today.
