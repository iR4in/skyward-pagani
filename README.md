# Skyward — OnePlus 13T (`pagani`)

English | [简体中文](README.zh-CN.md)

A fork of [kirklin/skyward](https://github.com/kirklin/skyward) 0.6.1 that builds the
Skyward recovery for one phone: the OnePlus 13T (PKX110, codename `pagani`, platform `sun`,
Snapdragon 8 Elite) on ColorOS 16 / Android 16 (SDK 36).

## Where it stands

Flashed to both slots and booted on the phone.

The 37 self-checks on the Advanced page all pass now. FTP lists internal storage with
`curl.exe ftp://<address>:2121/`. The mirror page is seen and clicked in a browser, and
`ls` typed into the terminal beside it comes back. `/metadata/skyward` holds `unlock`,
`settings.json` and `networks.json`, each `-rw------- root root`.

Not touched yet: backup and restore, dual boot, disabling/removing/installing a module, the
built-in browser. On the browser, one thing to know: it needs `msm_kgsl` loaded at start
(that is done now) and a download on first use — `/sdcard/Download/Skyward/runtime.xz` is
already cached on this phone.

## The phone

| | |
| --- | --- |
| Phone | OnePlus 13T, PKX110 (CN) |
| Codename | `pagani`, platform `sun` (SM8750) |
| Names it answers to | `pagani`, `OP60F5L1` (`ro.product.device`), `PKX110`, `ossi` (its stock recovery's build) |
| Display | 1216 × 2640, 560 dpi, 6.32″, corner radius 154 px |
| Slots | A/B |
| Built against | ColorOS 16 / Android 16 (SDK 36), `PKX110_16.0.3.502(CN01)` |

## The base is ColorOS 16.0.2.503

OnePlus publishes nothing downloadable to take a recovery partition out of, so the base can
only be the whole partition read off this phone's `recovery_a`, which comes from ColorOS
16.0.2.503.

- `stock/pagani/recovery.img.zst`, `zstd -19`, 31 572 248 bytes
- `stock/pagani/recovery.img.sha256` — `3a4559023b485e2a96844e6385c6eed674b145bc832f55a049a3a2a55096b823`, the image itself 104 857 600 bytes

CI unpacks it and checks that hash first. The built image differs from the stock one only in
`ramdisk_size` in its header. No file of the stock ramdisk is missing; five are changed:
`init.rc` (OPPO's `phoenix_recovery` service cut out), `prop.default`, `default.prop`,
`system/bin/recovery`, `system/bin/unzip`. The rest is what Skyward adds.

## What is set up for it

All of it in `devices/pagani.toml`; where each reading came from is in
[PORTING.md](PORTING.md) (Chinese).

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

Upstream's own features are not listed (dual boot, unlocking with the screen lock, zips and
images, `adb sideload`, backup and restore, the file manager, the terminal, adb and file
transfer, wiping, replacing the stock recovery, search, About). Added here:

| | |
| --- | --- |
| FTP file server | Listens from 2121 up, anonymous, root is internal storage; the Advanced page shows `ftp://<address>:<port>` |
| Virtual SD card | The multi-system toolbox's partition, mounted at `/rannkiSD` where the phone has one: browse it, install from it, keep backups on it, and a second storage over file transfer (offered while internal storage is still locked) |
| Packages checked by every name | A zip's `pre-device` is matched against `pagani`, `OP60F5L1`, `PKX110`, `ossi` |
| Kept screen lock | The lock sits on `/metadata/skyward/unlock` (0600, in the clear) so the pages come up without it; a switch on the decrypt page, deletion on the settings page |
| Memory of WLAN | Networks and passwords are kept and joined again (upstream 0.6.1) |
| Control centre | Pulled down from the top of the screen |
| Root solution modules | Read, disable, remove and install Magisk / KernelSU / APatch modules |
| Built-in browser | WPE WebKit runtime, fetched on first use (≈41 MB xz), runs in a chroot jail |
| Settings backup | Save the settings to internal storage and read them back |
| Screen mirror | Open `http://<address>:<port>/?k=<token>` on a computer: see the pages and click them |
| Terminal in the browser | The terminal beside the mirror (xterm.js), a real `/system/bin/sh` on a PTY, full-screen programs run, the log exports in one click |
| Self-check | Last row of the Advanced page: 37 parts read one by one — device nodes, partitions, tools — each saying what breaks when it does not answer; read-only |
| Device info | CPU load and frequencies, memory, battery, thermals, storage, boot details |

## Things to be careful about

A backup goes in `/sdcard/Skyward/backups/<timestamp>/`, one folder per backup. `backup.toml`
is written last, so a folder with one is a whole backup; the archive is `*.tar.000…` parts,
with a sha256 per item. Before restoring, every chosen part is checked whole, and a backup
that does not check is not written anywhere. Before that it checks the phone, the charge, any
unfinished A/B update, the partition sizes and the Android version. The archives carry
uid/gid/mode and the SELinux label; a data backup skips the backups folder itself.

adb is a root shell that asks nothing, so anyone holding the phone and a cable can read its
storage. **adb debugging** in Settings turns it off and it stays off across restarts;
sideload, file transfer and fastboot still work.

FTP is anonymous and writable. Once data is open and WLAN has an address it listens on 2121
by itself, with no switch. Anyone on the same network can read, write and delete files in
internal storage — backups included. Do not leave the phone sitting in recovery on a public
network.

The mirror's token is made anew each start. Behind the link are the pages, the clicking, the
typing and a root shell, so keep it to yourself.

The kept screen lock is in the clear, at `/metadata/skyward/unlock` (file 0600, folder 0700).
Turn it off on the decrypt page, or delete it on the settings page.

## Flashing

Needs an unlocked bootloader. Take the zip from
[Releases](https://github.com/iR4in/skyward-pagani/releases) or from a CI run's Artifacts,
and put the phone in fastboot.

The zip is named for the build it was made on; the image inside is
`skyward-<version>-pagani.img`.

```sh
unzip 'skyward-…-pagani-PKX110_16.0.3.502(CN01).zip'
fastboot flash recovery_a 'skyward-…-pagani.img'
fastboot flash recovery_b 'skyward-…-pagani.img'
fastboot reboot recovery
```

Back to OPPO's recovery: `zstd -d stock/pagani/recovery.img.zst -o stock.img`, check it
against `recovery.img.sha256`, flash `stock.img` to both slots.

## Building

`.github/workflows/build.yml` builds this one device on every push: clippy and tests on the
host, an aarch64 clippy, the phone binary and packer with the NDK, the stock image unpacked
and hash-checked, `skyward-pack recovery --stock stock/pagani/recovery.img --config
devices/pagani.toml`, and the zip. A push leaves an artifact named
`skyward-<short sha>-pagani-PKX110_16.0.3.502(CN01).zip`; a tag `v<version>` publishes a
release. Building locally needs the Android NDK (r29) and `cargo-ndk`; the stock image is not
downloadable.

## Not done

ColorOS system updates are not carried over — `pagani.toml` has no `[update]`, and upstream
0.6.1 has none either, so the Updates page will not offer you a ColorOS update.

The virtual SD card needs a `rannki` partition to exist on the phone (the multi-system
toolbox makes it). Without it those rows do not appear and a line goes to kmsg.

Dual boot needs a package of its own: a zip with `system.toml`, `boot.img`, `rootfs.img` and
optionally `init_boot.img`. A full ColorOS package cannot be installed as a second system.

No Chinese input method — the terminal and the browser both have an English keyboard. The
WLAN warm-up takes about 20 seconds and has not been sped up.

## Credits

Skyward is [kirklin/skyward](https://github.com/kirklin/skyward). The features taken over
here came from [congree-ci/skyward-sun](https://github.com/congree-ci/skyward-sun); the screen
mirror, the device page and the settings backup follow the three AERA Recovery plugins
`AERA-Plugins` (mirror, sysinfo, settings-backup); the terminal embeds
[xterm.js](https://xtermjs.org/), MIT, licence text in
`crates/skyward-net/assets/LICENSE-xterm.txt`. AGPL-3.0, see [LICENSE](LICENSE).
