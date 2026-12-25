#!/bin/sh
set -eu

# Bind mounts hide image directories, so create the volume layout on startup.
DATA_DIR="${SERVER_DATA_DIR:-/data}"
mkdir -p "$DATA_DIR/world" "$DATA_DIR/worlds" "$DATA_DIR/plugins" "$DATA_DIR/resourcepacks"

if [ "$#" -eq 0 ]; then
  set -- up
fi

# CLI subcommands run through the bundled server binary (which reads
# /data/server.env). Absolute or arbitrary commands (for example `sh`) are
# executed as-is for debugging.
case "$1" in
  up|serve|run|start|init|config|plugin|datapack|resourcepack|resource-pack|pack|world|help|--help|-h|version|--version|-V)
    exec /app/mc_server "$@"
    ;;
  *)
    # exec keeps the target process as PID 1 so SIGTERM triggers graceful shutdown.
    exec "$@"
    ;;
esac
