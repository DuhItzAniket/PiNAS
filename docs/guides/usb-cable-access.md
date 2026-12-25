# Use USB Cable Access

Connect directly to a Raspberry Pi Zero / Zero 2 W / 4 / 5 over a single **USB data cable** — no Wi-Fi router or monitor needed.

## Prerequisites

- A USB **data** cable (many charge-only cables omit data wires).
- On Pi Zero / Zero 2 W, plug into the inner **USB** port (not **PWR IN**).
- On Pi 4 / Pi 5, use the **USB-C** port.

## Option A: Pre-configure on a Fresh SD Card (Flash)

1. Open **Flash** in PiNAS desktop.
2. Select your board and OS image.
3. Keep **Enable USB gadget (`dwc2`)** checked.
4. Write the image (or write pre-config to a mounted `bootfs` partition).
5. Insert the card, plug the USB cable into your computer, and wait ~60–90 seconds for first boot.

## Option B: Enable on an Already-Running Pi

1. Connect once over Wi-Fi or Ethernet and open the device in PiNAS.
2. Open **Recipes → USB Cable Access**.
3. Click **Configure & Run → Apply recipe**.
4. Reboot the Pi from **Dashboard → Reboot**.

PiNAS configures `10.55.0.1` (Windows RNDIS) and `10.55.1.1` (macOS/Linux CDC-ECM) automatically.

## Troubleshooting

- **Device not detected on Windows:** Confirm you used a data cable and the inner USB port. Check Device Manager for **USB Ethernet/RNDIS Gadget** under Network adapters.
- **Still unreachable?** Add `10.55.0.1` manually in **Add Pi → Connect → USB** or check **Dashboard → Access endpoints**.
