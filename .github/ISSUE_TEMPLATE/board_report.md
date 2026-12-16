---
name: Board report
about: Help verify PiNAS on your board
labels: board-support
---

**Board model** (`cat /proc/device-tree/model`):

**OS** (`cat /etc/os-release | head -4` and `uname -m`):

**Wi-Fi interface combinations** (`sudo apt install -y iw && iw list | grep -A6 "valid interface combinations"`):

**USB gadget controller present?** (`ls /sys/class/udc` after adding `dtoverlay=dwc2` and rebooting):

**What did you test and did it work?**
- [ ] SSH over LAN
- [ ] USB cable access (`usb-gadget-ethernet`)
- [ ] Hotspot + Wi-Fi (`wifi-access-point`)
- [ ] ZeroClaw install
