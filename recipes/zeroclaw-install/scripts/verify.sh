#!/bin/bash
set -uo pipefail
"$HOME/.cargo/bin/zeroclaw" --version || exit 1
"$HOME/.cargo/bin/zeroclaw" acp --help >/dev/null 2>&1 || { echo "ACP interface missing"; exit 1; }
exit 0
