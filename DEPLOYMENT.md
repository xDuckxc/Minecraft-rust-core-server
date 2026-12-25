# HybridMC-RS operator deployment

HybridMC-RS is distributed as a **private container image**. Operators should
pull a signed, version-pinned release image from the private registry; they do
not need the Rust source tree, Rust toolchain, Gradle, or Java build tools.

The repository must remain private. `LICENSE.md` explicitly prohibits source
redistribution. Release pipelines may build `Dockerfile` internally, then push
only the final runtime image to the private registry. Give customers pull-only
registry credentials scoped to their permitted image namespace.

## Choose the correct scaling model

| Need | Supported deployment | Notes |
| --- | --- | --- |
| VPS / dedicated server / DDC | Docker Compose | One server process, persistent bind mount, fixed memory limit. |
| Managed container platform | One replica with persistent volume | Allow the platform to restart it; use its vertical memory setting. |
| Kubernetes | Included StatefulSet | One replica and one RWO volume. Use VPA/manual resource changes, not HPA replicas. |
| More concurrent players | Not yet horizontally scalable | Requires a proxy/routing layer and exclusive world ownership before replicas can safely increase. |

Minecraft world data and the present session model are stateful. Starting two
instances on the same world volume can corrupt data, and adding replicas behind
a TCP load balancer can send reconnecting players to a different server.
Therefore `replicas: 1` is intentional. Current autoscaling means vertical
scaling within the 2 GB standby to 6 GB peak budget; it does not mean a
multi-replica server cluster.

## One-command operations with `hybridmc` (recommended)

Every deployment mode uses the same persisted settings file
`${HYBRIDMC_DATA_DIR}/server.env` and the same CLI, so what works on a laptop
works on a VPS, a DDC box or an autoscaling platform. Precedence is
**process environment > `server.env` > defaults**; `SERVER_PORT` falls back to
the platform variable `PORT` when unset. The two bootstrap paths
(`SERVER_DATA_DIR`, `HYBRIDMC_CONFIG_FILE`) always come from the environment.

On a host that does not have the repository (operators do **not** need Rust,
Cargo, Gradle or a JDK), copy the single `hybridmc` script from the release
package anywhere on the host and install Docker. The wrapper selects Docker
mode automatically when the repo is absent, mounts `HYBRIDMC_DATA_DIR` at
`/data` and delegates to the image's bundled `mc_server` CLI.

```bash
export HYBRIDMC_IMAGE=registry.example.com/hybridmc/mc-server:0.1.0   # prefer an immutable digest
export HYBRIDMC_DATA_DIR=/srv/hybridmc/data                            # absolute host path
docker login registry.example.com && docker pull "$HYBRIDMC_IMAGE"

./hybridmc init                                       # create data layout + server.env template
./hybridmc config set MOTD "My Server"
./hybridmc config set ONLINE_MODE true                # image is built with online-mode
./hybridmc config set MAX_PLAYERS 60
./hybridmc plugin add ~/Downloads/MyPlugin.jar        # source is bind-mounted read-only for the one-off container
./hybridmc datapack add ~/Downloads/MyPack.zip
./hybridmc resourcepack add ~/Downloads/MyPack.zip --enable --required \
  --url https://play.example.com:25566
./hybridmc world import ~/Downloads/MyWorld.zip --name survival --use

./hybridmc up                                         # foreground; Ctrl+C stops gracefully
# from another shell: ./hybridmc down                 # docker stop -t 15
```

What to know:

- **Config:** `./hybridmc config list|get|set|unset|show|path`. Only known keys
  are accepted; writes are validated and atomic. `server.env` lives on the
  persistent volume, so upgrades do not touch it. Host/process environment
  variables override the file at startup (autoscaling platforms inject `PORT`,
  `MOTD`, `ONLINE_MODE`, ... this way); `config list` shows the active source.
- **Content:** `plugin add|list|remove`, `datapack add|list|remove`,
  `resourcepack add|list|enable|disable|remove`, `world list|import|use|remove`.
  Archives are validated and extracted safely (descriptor checks, traversal /
  symlink / size limits, atomic staging). Restart to apply changes.
- **Ports:** the wrapper maps the game port resolved from host `SERVER_PORT`,
  host `PORT`, `server.env` `SERVER_PORT`, else `25565` to the same port inside
  the container. It maps `RESOURCE_PACK_HTTP_PORT` (default `25566`) only when
  a local resource pack is active and the port is non-zero. Open/proxy those
  ports in the host firewall or DDoS-protected edge.
- **Resource pack URL:** the server cannot discover its public hostname. When
  `RESOURCE_PACK_HTTP_HOST` is `0.0.0.0` the derived URL advertises
  `127.0.0.1`; pass `--url https://play.example.com:25566` to
  `resourcepack add --enable` / `resourcepack enable` (writes
  `RESOURCE_PACK_PUBLIC_URL`) or terminate TLS/HTTP proxy in front of the pack
  port. Startup verifies the pack path is inside the data dir and that its
  SHA-1 matches `RESOURCE_PACK_SHA1`.
- **Data layout:** `<data>/server.env`, `plugins/*.jar`, `resourcepacks/*.zip`,
  `world/` (default world + `datapacks/`), `worlds/<name>/` (named worlds),
  `analysis/latest.json`. `WORLD_NAME` chooses the active world.
- **Memory / RAM:** the wrapper limits the container to `HYBRIDMC_MEMORY`
  (default `6g`, `none` disables), matching the 2 GB standby ↔ 6 GB peak
  envelope. `plugin`/`datapack`/`resourcepack`/`world` installs run in a
  one-off container and stream files in `spawn_blocking`; they do not affect a
  running server. The built-in resource pack HTTP server is a separate Tokio
  task (no dedicated OS thread) with a 16-connection semaphore, 8 KiB request
  head, 64 KiB streaming buffer per active connection and strict timeouts —
  bounded to roughly a couple of MiB worst case and isolated from the 20 TPS
  tick loop.
- **Docker mode limits:** files mounted for `add`/`import` must be reachable
  as local paths; `HYBRIDMC_CONFIG_FILE` is supported only inside
  `HYBRIDMC_DATA_DIR`; `--data-dir`/`--config` CLI flags target container paths
  (use the `HYBRIDMC_*` env vars instead). `down` stops Docker-mode containers;
  native mode runs in the foreground (Ctrl+C).

### Compose alternative (VPS / DDC)

1. Install Docker Engine and Docker Compose v2.
2. Create a durable directory, for example `sudo install -d -m 750 /srv/hybridmc/data`.
3. Copy `deploy/.env.example` to a protected `.env`, set `HYBRIDMC_IMAGE` to the
   customer-specific private image (prefer an immutable digest), and set the
   absolute `HYBRIDMC_DATA_DIR` path.
4. Authenticate once to the private registry: `docker login registry.example.com`.
5. Run one-off management commands against the same data directory (Compose
   mounts `${HYBRIDMC_DATA_DIR}:/data`):

   ```sh
   docker compose --env-file .env -f deploy/compose.vps.yml run --rm hybrid-mc init
   docker compose --env-file .env -f deploy/compose.vps.yml run --rm hybrid-mc \
     config set MOTD "My Server"
   ```

   To install local files with Compose, bind-mount the source directory
   read-only into the one-off container and pass the container path, e.g.
   `-v "$PWD/MyPack.zip:/import/MyPack.zip:ro" ... run --rm hybrid-mc resourcepack add /import/MyPack.zip --enable --url https://play.example.com:25566`.
6. Start only the packaged artifact:

   ```sh
   docker compose --env-file .env -f deploy/compose.vps.yml pull
   docker compose --env-file .env -f deploy/compose.vps.yml up -d
   ```

7. Check the service and telemetry:

   ```sh
   docker compose --env-file .env -f deploy/compose.vps.yml ps
   docker compose --env-file .env -f deploy/compose.vps.yml logs --tail=100
   cat /srv/hybridmc/data/analysis/latest.json
   ```

Open TCP port `25565` (game) and `25566` (built-in resource pack HTTP, if a
local pack is active) in the host firewall/provider firewall. Back up the
entire data directory (especially `world/`, `worlds/`, `server.env`,
`plugins/`, `resourcepacks/`) while the server is stopped or with the future
coordinated world-save mechanism; do not rely on an image rebuild as a backup.

To upgrade, first back up `/data`, change `HYBRIDMC_IMAGE` to the new immutable
release, run `pull`, then `up -d`. Never use a mutable `latest` tag for a
production world. Server settings remain in `server.env` on the volume.

## Railway (managed production)

The repository includes Railway-ready artifacts:

- `railway.json` — Dockerfile builder, `numReplicas: 1`, restart on failure
  (max 10 retries). Railway reads this config as code; if the dashboard was
  changed, the repository values win for that deployment.
- `Dockerfile` — compiles `mc_server` with the `online-mode` Cargo feature by
  default (`ARG CARGO_FEATURES=online-mode`) and still defaults runtime
  `ONLINE_MODE=false`.
- `deploy/railway.env.example` — production service variables, including
  `ONLINE_MODE=true`, `SESSION_SERVER_URL=https://sessionserver.mojang.com`,
  `SERVER_DATA_DIR=/data`, and memory/throttling limits.

### Deploy steps (requires a Railway account and credentials)

These steps were **not executed** from the development environment because no
Railway account login, CLI, or API token was available. Repo-side artifacts
and local Docker verification are complete.

1. Install the Railway CLI (`npm i -g @railway/cli`) or use the dashboard.
2. Authenticate and create/link a project from the repository root:

   ```sh
   railway login
   railway link                 # or: railway init / railway up --new --name hybridmc
   ```

3. Set the production variables. Do not commit real secrets; the values in
   `deploy/railway.env.example` are the expected production set. For example,
   set them in the Railway dashboard (Service → Variables) or one at a time:

   ```sh
   railway variables --set "SERVER_HOST=0.0.0.0"
   railway variables --set "SERVER_PORT=25565"
   railway variables --set "SERVER_DATA_DIR=/data"
   railway variables --set "ONLINE_MODE=true"
   railway variables --set "SESSION_SERVER_URL=https://sessionserver.mojang.com"
   railway variables --set "MAX_PLAYERS=60"
   railway variables --set "HARD_RSS_LIMIT_MB=5800"
   ```

4. Deploy from the repository root (uploads source; Railway builds the
   `Dockerfile` in the cloud):

   ```sh
   railway up
   ```

5. Attach a persistent volume mounted at **`/data`** (CLI or dashboard):

   ```sh
   railway volume add --mount-path /data
   ```

   Volume mounting happens at container start, not during build. Keep
   `SERVER_DATA_DIR=/data` and exactly one replica; never point two services
   or replicas at the same world volume.

6. Expose a **TCP Proxy** for container port **`25565`** (Railway dashboard →
   service → Settings → Networking → TCP Proxy). The generated
   `host:port` is the address players connect to; do not expose an HTTP domain
   for game traffic. If the proxy targets a different container port, set
   `SERVER_PORT` to match.

7. Set a **Billing Hard Limit** in the Railway account/workspace billing
   settings (usage limits) below the plan cap. This is an account-side control
   outside the repository; it cannot be configured by the server or
   `railway.json`.

8. Verify with the CLI/dashboard logs that the service is listening on
   `0.0.0.0:25565`, then run the §9.4 status-ping script in `README.md`
   against the TCP proxy address. Expect protocol `769` / version `1.21.4` and
   `pong OK`. Check `/data/analysis/latest.json` through
   `railway volume browse /data` or logs (`analysis report`).

### Railway notes and limits

- Keep `numReplicas: 1` and scale vertically (memory tier) only. Horizontal
  replicas need shared nothing world ownership and a routing/proxy layer,
  which do not exist yet.
- Railway's Config as Code is being superseded for newly created services by
  `.railway/railway.ts` (legacy `railway.json` remains supported for existing
  services). If a new Railway workspace ignores `railway.json`, set the same
  values in the dashboard: builder Dockerfile, 1 replica, restart on failure.
- `ONLINE_MODE=true` needs outbound HTTPS access to
  `sessionserver.mojang.com:443`. The Docker image already compiles
  `online-mode`; if you build a custom image, keep the feature enabled.
- Server settings can live in `/data/server.env` on the volume (generated on
  first `up` or managed from a one-off shell with `docker run --rm -v <volume>:/data <image> config set ...`); Railway service variables override that file at startup, so `PORT` injected by Railway keeps working.
- Only container port `25565` should normally be exposed through Railway's TCP
  Proxy. The built-in resource pack HTTP server listens on `25566` inside the
  container; if packs are used, expose/reach `25566` through a separate proxy
  or use an external pack URL (`RESOURCE_PACK_URL` + `RESOURCE_PACK_SHA1`).
- Billing Hard Limit and TCP proxy/volume provisioning are external Railway
  account actions and remain pending until someone with Railway access runs
  the steps above.

## Kubernetes / managed autoscaling

`deploy/kubernetes-statefulset.yaml` is a starting manifest. Before applying:

1. Replace `registry.example.com/hybridmc/mc-server:0.1.0` with an immutable
   private image digest.
2. Create the `hybridmc-registry` image-pull secret in the deployment namespace.
3. Set an appropriate StorageClass/PVC size and configure the platform TCP
   LoadBalancer/Service for port 25565 (game) and, if the built-in resource pack
   HTTP server is used, port 25566 (or set `RESOURCE_PACK_PUBLIC_URL` to a
   reachable proxy/domain).
4. Set resource requests/limits to the selected plan. The provided values are
   2 GiB request and 6 GiB limit.
5. Manage settings and content against the same volume with one-off pods, e.g.

   ```sh
   kubectl exec -it statefulset/hybrid-mc-rs -- hybridmc config list
   kubectl exec -it statefulset/hybrid-mc-rs -- hybridmc config set MOTD "My Server"
   kubectl cp ./MyWorld.zip hybrid-mc-rs-0:/tmp/MyWorld.zip
   kubectl exec -it statefulset/hybrid-mc-rs -- hybridmc world import /tmp/MyWorld.zip --name survival --use
   ```

   The manifest sets only `SERVER_DATA_DIR=/data`; every other setting comes
   from `/data/server.env` or from environment variables you add (which
   override the file). Restart the pod after changing settings/content.

Use Vertical Pod Autoscaler in recommendation or controlled-update mode, or
change the StatefulSet resources during scheduled maintenance. A VPA restart
disconnects players, so couple it with maintenance/restart policy. Do **not**
attach a Horizontal Pod Autoscaler to this StatefulSet yet.

## What automatic scaling can use now

The server writes `${SERVER_DATA_DIR}/analysis/latest.json` and logs health,
MSPT percentiles, connection counts, traffic, RSS, and cgroup headroom. An
operator/automation controller can use these signals to recommend a bigger
memory tier or schedule an update:

- warning: mean MSPT > 20 ms, P99 > 45 ms, less than 200 MB memory headroom,
  or queue/sample drops;
- critical: P99 > 50 ms or RSS exceeds the effective limit.

It must not automatically launch a second process sharing the same `/data`.
Standby hibernation (1 TPS at zero players, dirty-chunk flush and non-spawn
eviction), RSS-driven soft view-distance throttling and emergency chunk-cache
eviction are implemented in the server (`TODO.md` 3.2/3.3). Next steps are
authenticated health/metrics endpoints for platform-native automation and the
remaining Milestone 4/5 work (JVM bridge, stress gate).
