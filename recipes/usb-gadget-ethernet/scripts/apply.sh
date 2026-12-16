#!/bin/bash
# Composite USB Ethernet gadget: RNDIS (with Microsoft OS descriptors so Windows
# binds its in-box driver automatically) + CDC-ECM (macOS / Linux).
set -euo pipefail
RNDIS_ADDR="${PINAS_PARAM_RNDIS_ADDRESS:-10.55.0.1/24}"
ECM_ADDR="${PINAS_PARAM_ECM_ADDRESS:-10.55.1.1/24}"
SHARE="${PINAS_PARAM_SHARE_INTERNET:-false}"

CFG=/boot/firmware/config.txt; [ -f "$CFG" ] || CFG=/boot/config.txt

echo "::progress:: 10 Disabling conflicting legacy gadget config"
# Raspberry Pi's rpi-usb-gadget (g_ether) would grab the UDC first.
rm -f /etc/modules-load.d/usb-gadget.conf
systemctl disable --now rpi-usb-gadget-ics.service 2>/dev/null || true

echo "::progress:: 25 Enabling dwc2 peripheral overlay"
sed -i '/^dtoverlay=dwc2\(,.*\)\?$/d' "$CFG"
# make sure the overlay lands in the [all] section
[ "$(grep -E '^\[' "$CFG" | tail -n1)" = "[all]" ] || printf '\n[all]\n' >> "$CFG"
echo 'dtoverlay=dwc2,dr_mode=peripheral' >> "$CFG"

echo "::progress:: 40 Installing gadget setup script"
install -d /usr/local/sbin
cat > /usr/local/sbin/pinas-usb-gadget <<'EOF'
#!/bin/bash
set -e
G=/sys/kernel/config/usb_gadget/pinas
modprobe libcomposite
mountpoint -q /sys/kernel/config || mount -t configfs none /sys/kernel/config
for _ in $(seq 1 30); do [ -n "$(ls /sys/class/udc 2>/dev/null)" ] && break; sleep 1; done
UDC=$(ls /sys/class/udc | head -n1)
[ -n "$UDC" ] || { echo "no UDC: is dtoverlay=dwc2 active?" >&2; exit 1; }
[ -d "$G" ] && exit 0
SERIAL=$(awk '/Serial/{print $3}' /proc/cpuinfo | tail -c 9)
oct() { echo "$SERIAL" | sed 's/\(..\)\(..\)\(..\).*/\1:\2:\3/'; }
mkdir -p "$G"; cd "$G"
echo 0x1d6b > idVendor; echo 0x0104 > idProduct; echo 0x0100 > bcdDevice; echo 0x0200 > bcdUSB
echo 0xEF > bDeviceClass; echo 0x02 > bDeviceSubClass; echo 0x01 > bDeviceProtocol
mkdir -p strings/0x409
echo "$SERIAL" > strings/0x409/serialnumber
echo "Raspberry Pi" > strings/0x409/manufacturer
echo "PiNAS USB Ethernet" > strings/0x409/product
echo 1 > os_desc/use; echo 0xcd > os_desc/b_vendor_code; echo MSFT100 > os_desc/qw_sign
mkdir -p configs/c.1/strings/0x409 functions/rndis.usb0
echo RNDIS > configs/c.1/strings/0x409/configuration; echo 250 > configs/c.1/MaxPower
echo "02:1a:11:$(oct)" > functions/rndis.usb0/host_addr
echo "06:1a:11:$(oct)" > functions/rndis.usb0/dev_addr
echo RNDIS > functions/rndis.usb0/os_desc/interface.rndis/compatible_id
echo 5162001 > functions/rndis.usb0/os_desc/interface.rndis/sub_compatible_id
ln -s functions/rndis.usb0 configs/c.1/
ln -s configs/c.1 os_desc
mkdir -p configs/c.2/strings/0x409 functions/ecm.usb1
echo "CDC ECM" > configs/c.2/strings/0x409/configuration; echo 250 > configs/c.2/MaxPower
echo "02:1a:22:$(oct)" > functions/ecm.usb1/host_addr
echo "06:1a:22:$(oct)" > functions/ecm.usb1/dev_addr
ln -s functions/ecm.usb1 configs/c.2/
echo "$UDC" > UDC
EOF
chmod 755 /usr/local/sbin/pinas-usb-gadget

cat > /etc/systemd/system/pinas-usb-gadget.service <<'EOF'
[Unit]
Description=PiNAS USB Ethernet gadget (RNDIS + ECM)
After=sys-kernel-config.mount systemd-modules-load.service
Before=NetworkManager.service
[Service]
Type=oneshot
RemainAfterExit=yes
ExecStart=/usr/local/sbin/pinas-usb-gadget
[Install]
WantedBy=multi-user.target
EOF
systemctl daemon-reload
systemctl enable pinas-usb-gadget.service

echo "::progress:: 70 Creating NetworkManager profiles"
for c in pinas-usb-rndis pinas-usb-ecm; do nmcli con delete "$c" >/dev/null 2>&1 || true; done
nmcli con add type ethernet ifname usb0 con-name pinas-usb-rndis autoconnect yes \
  ipv4.method shared ipv4.addresses "$RNDIS_ADDR" ipv6.method link-local >/dev/null
nmcli con add type ethernet ifname usb1 con-name pinas-usb-ecm autoconnect yes \
  ipv4.method shared ipv4.addresses "$ECM_ADDR" ipv6.method link-local >/dev/null

mkdir -p /etc/NetworkManager/dnsmasq-shared.d
if [ "$SHARE" != "true" ]; then
  # Don't hijack the host computer's default route / DNS.
  cat > /etc/NetworkManager/dnsmasq-shared.d/50-pinas-usb-no-gateway.conf <<'EOF'
dhcp-option=tag:usb0,option:router
dhcp-option=tag:usb0,option:dns-server
dhcp-option=tag:usb1,option:router
dhcp-option=tag:usb1,option:dns-server
EOF
else
  rm -f /etc/NetworkManager/dnsmasq-shared.d/50-pinas-usb-no-gateway.conf
fi

mkdir -p /var/lib/pinas/recipes
echo "{\"id\":\"usb-gadget-ethernet\",\"version\":\"${PINAS_RECIPE_VERSION:-1.0.0}\"}" > /var/lib/pinas/recipes/usb-gadget-ethernet.json
echo "::progress:: 100 Done. Reboot required."
