#!/bin/bash
set -uo pipefail
case "$(uname -m)" in aarch64|armv7l) ;; *) echo "No prebuilt ZeroClaw for $(uname -m)"; exit 2;; esac
[ -x "$HOME/.cargo/bin/zeroclaw" ] || exit 1
echo "installed: $("$HOME/.cargo/bin/zeroclaw" --version)"
exit 0
