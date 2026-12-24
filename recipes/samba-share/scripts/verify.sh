#!/bin/bash
set -uo pipefail
systemctl is-active --quiet smbd || { echo "smbd is not active"; exit 1; }
NAME="${PINAS_PARAM_SHARE_NAME:-}"
if [ -n "$NAME" ]; then
  [ -f "/etc/samba/pinas.d/${NAME}.conf" ] || { echo "Missing share config"; exit 1; }
fi
testparm -s >/dev/null 2>&1 || { echo "testparm failed"; exit 1; }
echo "Samba share verified"
exit 0
