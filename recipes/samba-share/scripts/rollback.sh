#!/bin/bash
set -uo pipefail
NAME="${PINAS_PARAM_SHARE_NAME:-}"
if [ -n "$NAME" ]; then
  rm -f "/etc/samba/pinas.d/${NAME}.conf"
else
  rm -f /etc/samba/pinas.d/*.conf
fi
if ls /etc/samba/pinas.d/*.conf >/dev/null 2>&1; then
  cat /etc/samba/pinas.d/*.conf > /etc/samba/pinas-shares.conf
else
  : > /etc/samba/pinas-shares.conf
fi
systemctl reload smbd >/dev/null 2>&1 || true
rm -f /var/lib/pinas/recipes/samba-share.json
exit 0
