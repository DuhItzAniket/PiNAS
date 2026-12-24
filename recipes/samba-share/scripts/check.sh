#!/bin/bash
# exit 0 = applied, 1 = not applied, 2 = not applicable
set -uo pipefail
command -v smbd >/dev/null 2>&1 || exit 1
NAME="${PINAS_PARAM_SHARE_NAME:-}"
if [ -n "$NAME" ]; then
  [ -f "/etc/samba/pinas.d/${NAME}.conf" ] || exit 1
  echo "Samba share '$NAME' is configured"
  exit 0
fi
if ls /etc/samba/pinas.d/*.conf >/dev/null 2>&1; then
  echo "PiNAS Samba share(s) configured"
  exit 0
fi
exit 1
