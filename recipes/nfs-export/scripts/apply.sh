#!/bin/bash
set -euo pipefail
NAME="${PINAS_PARAM_EXPORT_NAME:?export_name is required}"
PATH_DIR="${PINAS_PARAM_EXPORT_PATH:?export_path is required}"
CIDR="${PINAS_PARAM_CLIENT_CIDR:?client_cidr is required}"
READ_ONLY="${PINAS_PARAM_READ_ONLY:-false}"

[[ "$NAME" =~ ^[A-Za-z0-9._-]+$ ]] || { echo "Invalid export name"; exit 1; }
[[ "$PATH_DIR" == /* && "$PATH_DIR" != *".."* ]] || { echo "Export path must be absolute without .."; exit 1; }

echo "::progress:: 15 Installing nfs-kernel-server"
if ! command -v exportfs >/dev/null 2>&1; then
  DEBIAN_FRONTEND=noninteractive apt-get -o DPkg::Lock::Timeout=60 update >/dev/null
  DEBIAN_FRONTEND=noninteractive apt-get -o DPkg::Lock::Timeout=60 install -y nfs-kernel-server >/dev/null
fi

mkdir -p "$PATH_DIR" /etc/exports.d
MODE="rw"
[ "$READ_ONLY" = "true" ] && MODE="ro"

echo "::progress:: 65 Writing export definition"
printf '%s %s(%s,sync,no_subtree_check)\n' "$PATH_DIR" "$CIDR" "$MODE" > "/etc/exports.d/pinas-${NAME}.exports"

echo "::progress:: 85 Reloading exports"
systemctl enable --now nfs-kernel-server >/dev/null
exportfs -ra

mkdir -p /var/lib/pinas/recipes
printf '{"id":"nfs-export","version":"%s","export":"%s"}\n' "${PINAS_RECIPE_VERSION:-1.0.0}" "$NAME" > /var/lib/pinas/recipes/nfs-export.json
echo "::progress:: 100 NFS export '$NAME' is active"
