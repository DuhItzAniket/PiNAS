#!/bin/bash
set -uo pipefail
Z="$HOME/.cargo/bin/zeroclaw"
if [ -x "$Z" ]; then
  "$Z" service stop 2>/dev/null || true
  "$Z" service uninstall 2>/dev/null || true
fi
rm -f "$HOME/.cargo/bin/zeroclaw" "$HOME/.cargo/bin/zerocode"
# Config/data in ~/.zeroclaw is intentionally kept; PiNAS asks before deleting it.
exit 0
