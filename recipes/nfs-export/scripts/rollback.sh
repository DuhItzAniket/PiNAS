#!/bin/bash
set -uo pipefail
NAME="${PINAS_PARAM_EXPORT_NAME:-}"
if [ -n "$NAME" ]; then
  rm -f "/etc/exports.d/pinas-${NAME}.exports"
else
  rm -f /etc/exports.d/pinas-*.exports
fi
command -v exportfs >/dev/null 2>&1 && exportfs -ra >/dev/null 2>&1 || true
rm -f /var/lib/pinas/recipes/nfs-export.json
exit 0
