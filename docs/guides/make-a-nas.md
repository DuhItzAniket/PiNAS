# Make a NAS

Turn any Raspberry Pi + external USB drive into a quiet home file server with **Samba (Windows/macOS/Linux)**, **Time Machine**, and **NFS**.

## 1. Connect & Check Your Drive

1. Plug your external SSD/HDD into the Pi (use a powered USB hub for spinning drives on Zero-class boards).
2. Open your Pi in PiNAS and select the **Storage** tab.
3. Your OS SD card (`mmcblk0`) is marked **System Disk (protected)** and cannot be erased.

## 2. Optional: Format a New Drive

> **Warning:** Formatting erases everything on the selected external drive.

1. Click **Format drive…** on the external drive.
2. Choose **ext4** (recommended for Linux/PiNAS) or **exFAT**.
3. Type the exact disk name (e.g. `sda`) to unlock **Erase & Format**.

## 3. Mount Permanently (`nofail`)

1. Click **Mount…** on the partition.
2. Keep the target under `/mnt/nas` (or `/srv/...`).
3. Leave **Auto-mount at boot (`nofail`)** checked so the Pi still boots cleanly even if the drive is unplugged.

## 4. Create a Samba / Time Machine Share

1. Under **Samba & Time Machine Shares**, enter a share name (e.g. `media`) and folder path (e.g. `/mnt/nas`).
2. Optionally toggle **Guest access**, **Read-only**, or **Time Machine**, and set a Samba password.
3. Click **Save share**.

Connect from your devices:
- **Windows File Explorer:** `\\<pi-ip-or-hostname>\media`
- **macOS Finder (`Cmd+K`):** `smb://<pi-ip-or-hostname>/media`

## 5. Health Checks

Click **SMART check** on any USB/SATA drive that reports SMART capability to inspect pass/fail status, temperature, and power-on hours.
