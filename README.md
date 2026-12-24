# Skyward — OnePlus 13T (`pagani`)

English | [简体中文](README.zh-CN.md)

A fork of [kirklin/skyward](https://github.com/kirklin/skyward) 0.6.1 that builds the Skyward recovery for one phone: the OnePlus 13T (PKX110, codename `pagani`, platform `sun`, Snapdragon 8 Elite), on ColorOS 16 / Android 16 (SDK 36).

## Status

Flashed to both slots and booted on the phone. The 37 self-checks on the Advanced page all pass. FTP lists internal storage with `curl.exe ftp://<address>:2121/`. The mirror page has been opened and clicked in a browser, and `ls` typed into the terminal beside it came back. `/metadata/skyward` holds `unlock`, `settings.json` and `networks.json`, each `-rw------- root root`.

Not tried yet: full backup and restore, dual boot, disabling/removing/installing a module, and the built-in browser. The browser needs `msm_kgsl` loaded at start (that is done now) and downloads its runtime on first use; this phone already has `/sdcard/Download/Skyward/runtime.xz` cached.

## The base is ColorOS 16.0.2.503, not updated

The stock recovery image was read from this phone's `recovery_a`. It comes from ColorOS 16.0.2.503; the phone has not been updated since, and the base has stayed on this build. OnePlus publishes no downloadable full package, so the whole partition is the only source.

- `stock/pagani/recovery.img.zst`: `zstd -19`, 31 572 248 bytes
- `stock/pagani/recovery.img.sha256`: `3a4559023b485e2a96844e6385c6eed674b145bc832f55a049a3a2a55096b823`; the image itself is 104 857 600 bytes

CI unpacks the image and checks that hash before packing. The built image differs from the stock one only in `ramdisk_size` in its header. No file of the stock ramdisk is missing; five were changed: `init.rc` (OPPO's `phoenix_recovery` service cut out), `prop.default`, `default.prop`, `system/bin/recovery`, `system/bin/unzip`. The rest is what Skyward adds.

## The phone

| | |
| --- | --- |
| Phone | OnePlus 13T, PKX110 (CN) |
| Codename | `pagani`, platform `sun` (SM8750) |
| Other names | `pagani`, `OP60F5L1` (`ro.product.device`), `PKX110`, `ossi` (the stock recovery's build name) |
| Display | 1216 × 2640, 560 dpi, 6.32″, corner radius 154 px |
| Slots | A/B |
| System | ColorOS 16 / Android 16 (SDK 36) |

## Device setup

All of it is in `devices/pagani.toml`; where each reading came from is in [PORTING.md](PORTING.md) (Chinese).

| | |
| --- | --- |
| Touch | `oplus_bsp_synaptics_tcm2` (Synaptics S3910 over SPI) |
| Vibration | `qcom-hv-haptics`, `t_lra_us` = 5882 µs (170 Hz) |
| WLAN | `qca_cld3_peach_v2` + `rfkill` (system_dlkm), firmware in `modem`, config in `/vendor/etc/wifi/peach_v2`, warmed up at start |
| NFC / secure element | `nxp-nci`, `/dev/nq-nci` handed to `nfc:nfc` at 0660 |
| Battery | ADSP started once `modem` is mounted, so the charger driver finds PMIC GLINK |
| Keys and calibration | `persist` mounted at `/mnt/vendor/persist` |
| Thermals | `/vendor/bin/init.kernel.post_boot.sh` |
| Stock recovery | `phoenix_recovery` cut from the stock `init.rc` at pack time |
| Graphics | `msm_kgsl` loaded at start from `/vendor_dlkm/lib/modules`; the browser's zink wants the `/dev/kgsl-3d0` it makes |
| Display | `low_power = false` — the panel stays out of LP2, so the screen no longer flashes going to sleep |
| Backup / wipe | `modemst1`, `modemst2`, `fsg`, `fsc`, `persist`; a data backup leaves the secure world's folders out |

## What this fork adds

Upstream features are not listed here (dual boot, unlocking with the screen lock, zips and images, `adb sideload`, backup and restore, the file manager, the terminal, adb and file transfer, wiping, replacing the stock recovery, search, About). Added here:

- **FTP file server**: listens from port 2121 upward, anonymous, rooted at internal storage; the Advanced page shows `ftp://<address>:<port>`.
- **Virtual SD card**: the partition made by the multi-system toolbox, mounted at `/rannkiSD` when present. It can be browsed, installed from, used for backups, and offered as a second storage over file transfer while internal storage is still locked.
- **Package name check**: a zip's `pre-device` is matched against `pagani`, `OP60F5L1`, `PKX110` and `ossi`.
- **Kept screen lock**: the password is stored in plain text at `/metadata/skyward/unlock` (0600), so the pages open without asking for it again; there is a switch on the decrypt page and a delete action in settings.
- **WLAN memory**: saved networks and passwords are kept and reconnected automatically (already in upstream 0.6.1).
- **Control centre**: pull down from the top of the screen.
- **Root modules**: read, disable, remove and install Magisk / KernelSU / APatch modules.
- **Built-in browser**: WPE WebKit runtime downloaded on first use (about 41 MB xz), running in a chroot.
- **Settings backup**: saves settings to internal storage and reads them back.
- **Screen mirror**: open `http://<address>:<port>/?k=<token>` in a desktop browser to see the pages and click them.
- **Web terminal**: the xterm.js terminal beside the mirror, backed by a real `/system/bin/sh` on a PTY; full-screen programs work and the log exports in one click.
- **Self-check**: the last row on the Advanced page, 37 checks that read device nodes, partitions and tools one by one; each says what breaks if it fails, and it is read-only.
- **Device info**: CPU load and frequencies, memory, battery, thermals, storage and boot details.

## Things to be careful about

A backup goes in `/sdcard/Skyward/backups/<timestamp>/`, one folder per backup. `backup.toml` is written last, so a folder with one is a complete backup; the archive is `*.tar.000…` parts, with a sha256 per item. Before restoring, every chosen part is checked whole, and a backup that fails the check is not written anywhere. Before that it checks the phone, the charge, any unfinished A/B update, the partition sizes and the Android version. The archives carry uid/gid/mode and the SELinux label; a data backup skips the backups folder itself.

adb is a root shell that asks nothing, so anyone holding the phone and a cable can read its storage. **adb debugging** in Settings turns it off and it stays off across restarts; sideload, file transfer and fastboot still work.

FTP is anonymous and writable. Once data is open and WLAN has an address it starts listening on 2121 by itself, with no switch. Anyone on the same network can read, write and delete files in internal storage — backups included. Do not leave the phone sitting in recovery on a public network.

The mirror's token is made anew each start. Behind the link are the pages, the clicking, the typing and a root shell, so keep it to yourself.

The kept screen lock is in the clear at `/metadata/skyward/unlock` (file 0600, folder 0700). Turn it off on the decrypt page, or delete it on the settings page.

## Flashing

Needs an unlocked bootloader. Take the zip from [Releases](https://github.com/iR4in/skyward-pagani/releases) or from a CI run's Artifacts, and put the phone in fastboot.

The zip is named for the build; the image inside is `skyward-<version>-pagani.img`.

```sh
unzip 'skyward-<version>-pagani-*.zip'
fastboot flash recovery_a 'skyward-<version>-pagani.img'
fastboot flash recovery_b 'skyward-<version>-pagani.img'
fastboot reboot recovery
```

To go back to OPPO's recovery: `zstd -d stock/pagani/recovery.img.zst -o stock.img`, check it against `recovery.img.sha256`, then flash `stock.img` to both slots.

## Building

`.github/workflows/build.yml` builds this one device on every push: clippy and tests on the host, an aarch64 clippy, the phone binary and packer with the NDK, the stock image unpacked and hash-checked, `skyward-pack recovery --stock stock/pagani/recovery.img --config devices/pagani.toml`, and the zip. A push leaves an artifact named with the short commit, device and stock label; pushing a `v<version>` tag publishes a Release. Building locally needs the Android NDK (r29) and `cargo-ndk`; the stock image is not available for download.

## Not done

ColorOS system updates are not wired up: `pagani.toml` has no `[update]`, and upstream 0.6.1 has none either, so the Updates page will not offer a ColorOS update. The base stays at ColorOS 16.0.2.503.

The virtual SD card needs the phone's `rannki` partition (created by the multi-system toolbox). Without it those entries do not appear and a line goes to kmsg.

Dual boot needs its own package: a zip with `system.toml`, `boot.img`, `rootfs.img`, and an optional `init_boot.img`. A full ColorOS package cannot be installed as a second system.

There is no Chinese input method; the terminal and browser both use an English keyboard. WLAN warm-up takes about 20 seconds and has not been sped up.

## Credits

Skyward is [kirklin/skyward](https://github.com/kirklin/skyward). The features taken over here came from [congree-ci/skyward-sun](https://github.com/congree-ci/skyward-sun); the screen mirror, device page and settings backup follow the three AERA Recovery plugins `AERA-Plugins` (mirror, sysinfo, settings-backup); the terminal embeds [xterm.js](https://xtermjs.org/), MIT, licence text in `crates/skyward-net/assets/LICENSE-xterm.txt`. AGPL-3.0, see [LICENSE](LICENSE).
