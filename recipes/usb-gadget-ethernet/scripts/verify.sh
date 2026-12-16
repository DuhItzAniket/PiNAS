#!/bin/bash
# Before reboot: config present. After reboot: gadget bound to the UDC.
set -uo pipefail
systemctl is-enabled --quiet pinas-usb-gadget.service || { echo "service not enabled"; exit 1; }
if [ -d /sys/kernel/config/usb_gadget/pinas ]; then
  [ -n "$(cat /sys/kernel/config/usb_gadget/pinas/UDC)" ] || { echo "gadget not bound"; exit 1; }
  echo "gadget bound to $(cat /sys/kernel/config/usb_gadget/pinas/UDC)"
  for f in /sys/class/udc/*/state; do echo "USB link state: $(cat "$f")"; done
else
  echo "configured; active after reboot"
fi
exit 0
