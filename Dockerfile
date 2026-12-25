# --- Stage 1: Build Java Bukkit Shim (.jar) ---
FROM gradle:8.10-jdk21 AS java-builder
WORKDIR /home/gradle/java_shim
COPY --chown=gradle:gradle java_shim/ .
RUN gradle build --no-daemon -x test

# --- Stage 2: Build Rust Core ---
FROM rust:1.91-bookworm AS rust-builder
WORKDIR /build
# Online-mode auth is feature-gated; the production image compiles it in and
# runtime behavior stays controlled by ONLINE_MODE (default false).
ARG CARGO_FEATURES=online-mode
COPY Cargo.toml Cargo.lock ./
COPY crates/ ./crates/
RUN if [ -n "$CARGO_FEATURES" ]; then \
        cargo build --release --locked --bin mc_server --features "$CARGO_FEATURES"; \
    else \
        cargo build --release --locked --bin mc_server; \
    fi

# --- Stage 3: Minimal Runtime Image ---
# Debian 13 (trixie) is the first Debian stable release shipping OpenJDK 21.
FROM debian:trixie-slim
WORKDIR /app

# Install only the headless JRE (OpenJDK 21) to keep the image small.
RUN apt-get update && \
    apt-get install -y --no-install-recommends openjdk-21-jre-headless ca-certificates && \
    rm -rf /var/lib/apt/lists/* && \
    mkdir -p /app/lib /data/world /data/worlds /data/plugins /data/resourcepacks && \
    ln -s "$(dirname "$(dirname "$(readlink -f "$(command -v java)")")")" /usr/lib/jvm/java-21-openjdk

# Copy the Rust binary, CLI wrapper, entrypoint and shim JAR.
COPY --from=rust-builder /build/target/release/mc_server /app/mc_server
COPY hybridmc /usr/local/bin/hybridmc
COPY docker-entrypoint.sh /app/docker-entrypoint.sh
RUN chmod 755 /app/mc_server /app/docker-entrypoint.sh /usr/local/bin/hybridmc && \
    ln -s /app/mc_server /usr/local/bin/mc_server
COPY --from=java-builder /home/gradle/java_shim/build/libs/bukkit-shim.jar /app/lib/bukkit-shim.jar

# /data is mounted as a persistent volume. Runtime configuration comes from
# /data/server.env (managed by `hybridmc config ...`) with process environment
# variables as overrides, so the image deliberately sets no config defaults
# other than the container paths and logging level.
ENV JAVA_HOME=/usr/lib/jvm/java-21-openjdk
ENV LD_LIBRARY_PATH=${JAVA_HOME}/lib/server
ENV SERVER_DATA_DIR=/data
ENV RUST_LOG=info
ENV HYBRIDMC_IN_CONTAINER=1

EXPOSE 25565 25566
ENTRYPOINT ["/app/docker-entrypoint.sh"]
CMD ["up"]
