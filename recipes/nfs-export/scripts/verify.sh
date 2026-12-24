#!/bin/bash
set -uo pipefail
systemctl is-active --quiet nfs-kernel-server || { echo "nfs-kernel-server is not active"; exit 1; }
exportfs -s >/dev/null 2>&1 || { echo "No active NFS exports"; exit 1; }
echo "NFS export verified"
exit 0
