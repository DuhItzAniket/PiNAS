#!/bin/bash
set -euo pipefail
SHARE_NAME="${PINAS_PARAM_SHARE_NAME:?share_name is required}"
SHARE_PATH="${PINAS_PARAM_SHARE_PATH:?share_path is required}"
GUEST_OK="${PINAS_PARAM_GUEST_OK:-false}"
READ_ONLY="${PINAS_PARAM_READ_ONLY:-false}"
TIME_MACHINE="${PINAS_PARAM_TIME_MACHINE:-false}"
SMB_USER="${PINAS_PARAM_SMB_USER:-${PINAS_USER:-}}"
SMB_PASS="${PINAS_PARAM_SMB_PASSWORD:-}"

[[ "$SHARE_NAME" =~ ^[A-Za-z0-9._-]+$ ]] || { echo "Invalid share name"; exit 1; }
[[ "$SHARE_PATH" == /* && "$SHARE_PATH" != *".."* ]] || { echo "Share path must be absolute without .."; exit 1; }

echo "::progress:: 10 Installing Samba"
if ! command -v smbd >/dev/null 2>&1; then
  DEBIAN_FRONTEND=noninteractive apt-get -o DPkg::Lock::Timeout=60 update >/dev/null
  DEBIAN_FRONTEND=noninteractive apt-get -o DPkg::Lock::Timeout=60 install -y samba >/dev/null
fi
if ! dpkg -s wsdd2 >/dev/null 2>&1; then
  DEBIAN_FRONTEND=noninteractive apt-get -o DPkg::Lock::Timeout=60 install -y wsdd2 >/dev/null 2>&1 || \
    echo "::warn:: wsdd2 not installed; Windows discovery falls back to hostname/IP"
fi

echo "::progress:: 45 Preparing share folder"
mkdir -p "$SHARE_PATH" /etc/samba/pinas.d
if [ -n "$SMB_USER" ] && id "$SMB_USER" >/dev/null 2>&1; then
  chown "$SMB_USER":"$SMB_USER" "$SHARE_PATH"
fi

if [ "$GUEST_OK" = "true" ]; then
  GUEST_LINE="   guest ok = yes"
  USERS_LINE=""
else
  GUEST_LINE="   guest ok = no"
  if [ -n "$SMB_USER" ]; then
    USERS_LINE="   valid users = ${SMB_USER}"
  else
    USERS_LINE=""
  fi
fi

RO_YN="no"
[ "$READ_ONLY" = "true" ] && RO_YN="yes"

TM_LINES=""
if [ "$TIME_MACHINE" = "true" ]; then
  TM_LINES=$'   vfs objects = catia fruit streams_xattr\n   fruit:time machine = yes\n   fruit:metadata = stream'
fi

echo "::progress:: 65 Writing share configuration"
{
  printf '[%s]\n' "$SHARE_NAME"
  printf '   comment = PiNAS share %s\n' "$SHARE_NAME"
  printf '   path = %s\n' "$SHARE_PATH"
  printf '   browseable = yes\n'
  printf '   read only = %s\n' "$RO_YN"
  printf '%s\n' "$GUEST_LINE"
  [ -n "$USERS_LINE" ] && printf '%s\n' "$USERS_LINE"
  [ -n "$TM_LINES" ] && printf '%s\n' "$TM_LINES"
  printf '   create mask = 0664\n'
  printf '   directory mask = 0775\n'
} > "/etc/samba/pinas.d/${SHARE_NAME}.conf"

cat /etc/samba/pinas.d/*.conf > /etc/samba/pinas-shares.conf

if ! grep -q '^include = /etc/samba/pinas-shares.conf$' /etc/samba/smb.conf; then
  printf '\ninclude = /etc/samba/pinas-shares.conf\n' >> /etc/samba/smb.conf
fi

if [ -n "$SMB_PASS" ] && [ -n "$SMB_USER" ] && id "$SMB_USER" >/dev/null 2>&1; then
  echo "::progress:: 80 Setting Samba password for '$SMB_USER'"
  printf '%s\n%s\n' "$SMB_PASS" "$SMB_PASS" | smbpasswd -a -s "$SMB_USER" >/dev/null
  smbpasswd -e "$SMB_USER" >/dev/null
fi

testparm -s >/dev/null

echo "::progress:: 92 Restarting Samba services"
systemctl enable --now smbd >/dev/null
systemctl reload smbd >/dev/null 2>&1 || systemctl restart smbd >/dev/null
if systemctl list-unit-files wsdd2.service >/dev/null 2>&1; then
  systemctl enable --now wsdd2 >/dev/null 2>&1 || true
fi

mkdir -p /var/lib/pinas/recipes
printf '{"id":"samba-share","version":"%s","share":"%s"}\n' "${PINAS_RECIPE_VERSION:-1.0.0}" "$SHARE_NAME" > /var/lib/pinas/recipes/samba-share.json
echo "::progress:: 100 Share '$SHARE_NAME' is ready"
