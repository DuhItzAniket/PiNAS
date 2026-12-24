#!/bin/bash
# exit 0 = applied, 1 = not applied, 2 = not applicable
set -uo pipefail
command -v exportfs >/dev/null 2>&1 || exit 1
NAME="${PINAS_PARAM_EXPORT_NAME:-}"
if [ -n "$NAME" ]; then
  [ -f "/etc/exports.d/pinas-${NAME}.exports" ] || exit 1
  echo "NFS export '$NAME' is configured"
  exit 0
fi
if ls /etc/exports.d/pinas-*.exports >/dev/null 2>&1; then
  echo "PiNAS NFS export(s) configured"
  exit 0
fi
exit 1
