# Skyward — OnePlus 13T (`pagani`)

English | [简体中文](README.zh-CN.md)

A fork of [kirklin/skyward](https://github.com/kirklin/skyward) 0.6.1 that builds the
Skyward recovery for one phone: the **OnePlus 13T** (PKX110, codename `pagani`, platform
`sun`, Snapdragon 8 Elite) on ColorOS 16 / Android 16 (SDK 36).

## Already run on this phone

The image has been flashed to both slots and booted on the phone. Seen working there:

- **All 37 self-checks green**: panel and backlight, display card, touchscreen, vibration,
  battery, thermals, input events, GPU (`kgsl-3d0`), dma-heap, ADSP, RTC, WLAN module and
  interface, kernel modules, USB adb and file transfer, UDC, internal storage, partitions,
  the `persist` / `metadata` / `firmware` / `system` mounts, device-mapper, loop,
  filesystem tools, binder, the NFC secure element, SELinux, the saved lock, the root
  modules folder, three tools
- **FTP file server**: `curl.exe ftp://<phone address>:2121/` lists internal storage, and
  uploads and downloads
- **Screen mirror and terminal in the browser**: pages are seen and clicked, keys type;
  the terminal beside them is a real `/system/bin/sh`, and its log exports in one click
- **The phone's parts**: display and brightness, touchscreen, vibration, WLAN, USB adb and
  file transfer
- **What `/metadata/skyward` holds**: `unlock`, `settings.json` and `networks.json` were
  written, each `-rw------- root root`

Not yet tried on the phone (the code is read and tested, but not run there): backup and
restore, dual boot (there is no second system package at hand), disabling/removing/installing
a module on the modules page, and the built-in browser (it needs `msm_kgsl` loaded and, on
first use, a download; here `/sdcard/Download/Skyward/runtime.xz` is already cached).

## The phone

| | |
| --- | --- |
| Phone | OnePlus 13T, PKX110 (CN) |
| Codename | `pagani`; the platform is `sun` (SM8750) |
| Names it answers to | `pagani`, `OP60F5L1` (`ro.product.device`), `PKX110`, `ossi` (its stock recovery's build) |
| System it is built against | ColorOS 16 / Android 16 (SDK 36), `PKX110_16.0.3.502(CN01)` |
| Display | 1216 × 2640, 560 dpi, 6.32″, corner radius 154 px |
| Slots | A/B |

## The base is ColorOS 16.0.2.503

OnePlus publishes no package the packer can read a `recovery` partition out of, so the base
is the whole partition **read off this phone's `recovery_a`** — it comes from ColorOS
16.0.2.503:

- `stock/pagani/recovery.img.zst` — that partition, `zstd -19`, 31 572 248 bytes
- `stock/pagani/recovery.img.sha256` —
  `3a4559023b485e2a96844e6385c6eed674b145bc832f55a049a3a2a55096b823`
  (the image is 104 857 600 bytes: the whole partition)

CI unpacks it and checks that hash before packing. Against the stock image the built one
differs in its header only in `ramdisk_size`; every file of the stock ramdisk is still
there and five are changed — `init.rc` with OPPO's `phoenix_recovery` service cut out,
`prop.default`, `default.prop`, `system/bin/recovery` (Skyward itself) and
`system/bin/unzip` — the rest being the files Skyward adds.

## What is set up for the phone

`devices/pagani.toml`, from what the phone itself reported; the readings and where they
came from are in [PORTING.md](PORTING.md) (Chinese).

| | |
| --- | --- |
| Touch | `oplus_bsp_synaptics_tcm2` (Synaptics S3910 over SPI) |
| Vibration | `qcom-hv-haptics`, `t_lra_us` = 5882 µs (170 Hz) |
| WLAN | `qca_cld3_peach_v2` + `rfkill` (system_dlkm), firmware in `modem`, config in `/vendor/etc/wifi/peach_v2`, brought up at start |
| NFC / secure element | `nxp-nci`, `/dev/nq-nci` handed to `nfc:nfc` at 0660 |
| Battery | ADSP started once `modem` is mounted, so the charger driver finds PMIC GLINK |
| Keys and calibration | `persist` mounted at `/mnt/vendor/persist` |
| Thermals | `/vendor/bin/init.kernel.post_boot.sh` |
| Stock recovery | `phoenix_recovery` cut from the stock `init.rc` at pack time |
| Graphics | `msm_kgsl`, loaded at start from `/vendor_dlkm/lib/modules`; the browser's zink needs the `/dev/kgsl-3d0` it makes |
| Display | `low_power = false`: the panel stays out of LP2, so the screen no longer flashes when it sleeps |
| Backup / wipe | `modemst1`, `modemst2`, `fsg`, `fsc`, `persist`; the data backup leaves the secure world's folders out |

## Features

Upstream's: dual boot (a second system kept in the data partition), decryption with the
screen lock, installing zips and images (also over `adb sideload`), backup and restore of
the system, apps, photos and IMEI, the file manager, the terminal, file transfer and adb,
wiping data, replacing the stock recovery, search, and the About page.

Added by this fork:

| | |
| --- | --- |
| FTP file server | Listens from 2121 up, anonymous, root is internal storage; the Advanced page shows `ftp://<address>:<port>` |
| Virtual SD card | The multi-system toolbox's partition, mounted at `/rannkiSD` where the phone has one: browse it, install from it, keep backups on it, and a second storage over file transfer — offered while internal storage is still locked |
| Packages checked by every name | A zip's `pre-device` is matched against `pagani`, `OP60F5L1`, `PKX110`, `ossi` |
| Kept screen lock | The lock is kept on `/metadata/skyward/unlock` (0600, in the clear) so the pages come up without it; a switch on the decrypt page, deletion on the settings page |
| Memory of WLAN | Networks and passwords are kept and joined again (upstream 0.6.1) |
| Control centre | Pulled down from the top of the screen |
| Root solution modules | Read, serve, remove and install the modules of Magisk, KernelSU and APatch |
| Built-in browser | WPE WebKit runtime, fetched on first use (≈41 MB xz) into a chroot jail |
| Settings backup | Save the settings to internal storage and read them back |
| Screen mirror | Open `http://<address>:<port>/?k=<token>` on the computer: see the pages and click them |
| Terminal in the browser | The embedded terminal (xterm.js) beside the mirror: a real `/system/bin/sh` on a PTY, full-screen programs work, the log exports in one click |
| Self-check | Last row of the Advanced page: 37 parts read one by one — device nodes, partitions, tools — each saying what breaks when it does not answer; nothing is changed |
| Device info | CPU load and frequencies, memory, battery, thermals, storage, boot details |

## Data and safety

- **A backup's integrity**: one backup is a folder `/sdcard/Skyward/backups/<timestamp>/`
  holding `backup.toml` (written last, so a folder with one is a whole backup) and its
  archive parts `*.tar.000…`, with a sha256 for each item. **Before restoring, every part
  chosen is checked whole** — a backup that does not check is not written anywhere — and the
  phone, the charge, any unfinished A/B update, the partition sizes and the Android version
  are checked first. The archives carry uid/gid/mode and the SELinux label, and a data
  backup leaves the backups folder itself out.
- **adb is a root shell that asks nothing**: anyone holding the phone and a cable can reach
  its storage while it is in recovery. **adb debugging** in Settings turns it off and it
  stays off across restarts; `adb sideload`, file transfer and fastboot work either way.
- **FTP is anonymous and writable**: once data is open and WLAN has an address it listens
  on 2121, **with no switch to turn it off**. Anyone on the same network can read, write
  and delete files in internal storage — backups included. Do not leave the phone sitting in
  recovery on a public network; drop the WLAN and nobody can reach it.
- **Screen mirror** uses a one-run token `?k=<8 hex digits>`, made anew each start; behind
  that token are the pages, the clicking, the typing and a root shell, so keep the link to
  yourself.
- **The kept screen lock is in the clear**, in `/metadata/skyward/unlock` (file 0600, folder
  0700); the decrypt page's switch turns the keeping off, and the settings page deletes it.

## Flashing

Needs an unlocked bootloader. Take the zip from
[Releases](https://github.com/iR4in/skyward-pagani/releases) — or from a CI run's
Artifacts — and, with the phone in fastboot mode:

The zip is named for the build it was made on; the image inside is `skyward-<version>-pagani.img`.

```sh
unzip 'skyward-…-pagani-PKX110_16.0.3.502(CN01).zip'
fastboot flash recovery_a 'skyward-…-pagani.img'
fastboot flash recovery_b 'skyward-…-pagani.img'
fastboot reboot recovery
```

To go back to OPPO's recovery, `zstd -d stock/pagani/recovery.img.zst -o stock.img`
(check it against `recovery.img.sha256`) and flash `stock.img` to both slots.

## Building

`.github/workflows/build.yml` builds this one device on every push: clippy and tests on
the host, an aarch64 clippy, the phone binary and packer with the NDK, then the stock
image unpacked and hash-checked, `skyward-pack recovery --stock stock/pagani/recovery.img
--config devices/pagani.toml`, and the zip. A push leaves an artifact named
`skyward-<short sha>-pagani-PKX110_16.0.3.502(CN01).zip`; a tag `v<version>` publishes a
release. Building by hand needs the Android NDK (r29) and `cargo-ndk`; there is no stock
image to download.

## Not done

- **ColorOS system updates**: not carried over (`devices/pagani.toml` has no `[update]`), and
  upstream 0.6.1 has none either — the Updates page therefore offers no ColorOS update.
- **The virtual SD card** needs the phone to actually have a `rannki` partition (made by the
  multi-system toolbox). Without it those rows do not appear and only a line goes to kmsg —
  by design, not a fault.
- **Dual boot** needs a package of its own: a zip with `system.toml`, `boot.img`, `rootfs.img`
  and optionally `init_boot.img`. A full ColorOS package cannot be installed as a second
  system.
- **No Chinese input method** (the terminal and the browser both have an English keyboard),
  and **the WLAN warm-up** takes about 20 seconds — not sped up.

## Credits and license

Skyward is [kirklin/skyward](https://github.com/kirklin/skyward). The features this fork
took over came from [congree-ci/skyward-sun](https://github.com/congree-ci/skyward-sun);
the screen mirror, the device page and the settings backup follow the ideas of AERA
Recovery's `AERA-Plugins` (mirror, sysinfo, settings-backup); the terminal in the browser
embeds [xterm.js](https://xtermjs.org/) (MIT, licence in
`crates/skyward-net/assets/LICENSE-xterm.txt`). GNU Affero General Public License 3.0 —
see [LICENSE](LICENSE).
