//! The self-check page's answers: whether the things the recovery stands on
//! answer, read from the same files the phone's own pages read. Nothing here
//! changes anything — a check opens a file or lists a folder, and a thing
//! that cannot be read fails and says so.
//!
//! Everything is read under `root`, so a computer tests this against files
//! laid out as a phone's are.

use std::fs;
use std::path::{Path, PathBuf};

/// One check: what it asks after, what stops working where it does not
/// answer, whether it answered, and what it said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub name: &'static str,
    /// What the recovery cannot do while this part is silent.
    pub affects: &'static str,
    pub ok: bool,
    pub detail: String,
}

/// The phone's answers now.
pub fn now() -> Vec<Check> {
    collect(Path::new("/"))
}

/// The answers of the phone laid out under `root`.
pub fn collect(root: &Path) -> Vec<Check> {
    let mut checks = Vec::new();
    let mut add = |name: &'static str, affects: &'static str, ok: bool, detail: String| checks.push(Check { name, affects, ok, detail });

    // The panel: its backlight, the node the display driver booted with,
    // and the card this recovery draws on.
    match backlight_dir(root) {
        Some(dir) => {
            let top = text(&dir.join("max_brightness"));
            let at = text(&dir.join("brightness"));
            add("Panel backlight", "亮度和息屏：背光不来就是一块黑屏", top.is_some() && at.is_some(), format!("max {}, at {}", top.unwrap_or_else(|| UNREAD.into()), at.unwrap_or_else(|| UNREAD.into())));
        }
        None => add("Panel backlight", "亮度和息屏：背光不来就是一块黑屏", false, "no /sys/class/backlight".into()),
    }
    let panel = text(&root.join("sys/module/msm_drm/parameters/dsi_display0"));
    let name = panel.as_deref().and_then(|p| p.split(':').next()).unwrap_or("").to_string();
    add("Panel", "整块显示：面板和驱动对不上就是花屏或黑屏", !name.is_empty(), if name.is_empty() { UNREAD.into() } else { name });
    add("Display card", "画面输出：没有它整页都画不出来", root.join("dev/dri/card0").exists(), "/dev/dri/card0".into());

    // The touchscreen, as the kernel registers it.
    let devices = text(&root.join("proc/bus/input/devices")).unwrap_or_default();
    let touch = ["synaptics", "touch", "goodix", "focaltech", "novatek"]
        .iter()
        .find(|needle| devices.to_lowercase().contains(**needle))
        .map(|needle| (*needle).to_string());
    add("Touchscreen", "触摸：点按、滑动、屏上键盘", touch.is_some(), touch.clone().unwrap_or_else(|| "no touch device".into()));

    // What the phone can still give: charge and heat.
    let charge = text(&root.join("sys/class/power_supply/battery/capacity"));
    add("Battery", "电量显示和充电状态", charge.is_some(), charge.map(|c| format!("{c}%")).unwrap_or_else(|| UNREAD.into()));
    let zones = fs::read_dir(root.join("sys/class/thermal")).map(|dirs| {
        dirs.flatten()
            .filter(|entry| text(&entry.path().join("temp")).is_some())
            .count()
    });
    let zones = zones.unwrap_or(0);
    add("Thermal zones", "温度读数：设备信息页和过热判断", zones > 0, format!("{zones} reporting"));

    // The motor, the modules and the folders they come from.
    add("Haptics", "振动：点按钮和开关的反馈", root.join("sys/class/qcom-haptics").exists(), "/sys/class/qcom-haptics".into());
    let modules = text(&root.join("proc/modules")).unwrap_or_default();
    let loaded = modules.lines().count();
    add("Kernel modules", "驱动来源：触摸、振动、NFC、WLAN", loaded > 0, format!("{loaded} loaded"));
    let wlan = modules.lines().find(|line| line.contains("qca_cld") || line.starts_with("wlan")).map(|line| line.split_whitespace().next().unwrap_or("").to_string());
    add("WLAN module", "WLAN 联网：FTP、镜像、系统更新、浏览器", wlan.is_some(), wlan.clone().unwrap_or_else(|| "not loaded".into()));
    let iface = fs::read_dir(root.join("sys/class/net"))
        .map(|dirs| {
            dirs.flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .find(|name| name.starts_with("wlan"))
        })
        .unwrap_or(None);
    add("WLAN interface", "WLAN 联网：FTP、镜像、系统更新、浏览器", iface.is_some(), iface.clone().unwrap_or_else(|| "no wlan device".into()));
    for (name, folder) in [("Modules: vendor_dlkm", "vendor_dlkm/lib/modules"), ("Modules: system_dlkm", "system_dlkm/lib/modules")] {
        let ko = count(&root.join(folder), "ko");
        let said = match ko {
            0 => format!("missing /{folder}"),
            n => format!("{n} modules in /{folder}"),
        };
        add(name, "驱动加载：模块从这里读出来", ko > 0, said);
    }

    // The phone's own services: the ADSP the battery and thermal readings
    // come through, the clock, the graphics buffers the pages and the
    // browser are drawn in, and the kernel's input events.
    let adsp = fs::read_dir(root.join("sys/class/remoteproc"))
        .map(|dirs| {
            dirs.flatten().any(|entry| {
                // The folder is numbered; what it is called is in `name`.
                let name = text(&entry.path().join("name")).unwrap_or_default();
                let state = text(&entry.path().join("state")).unwrap_or_default();
                name.contains("adsp") && state == "running"
            })
        })
        .unwrap_or(false);
    add("ADSP", "电量和温度读数：充电与温控的 PMIC 服务在 ADSP 上", adsp, if adsp { "running".into() } else { "not running".into() });
    let clock = text(&root.join("sys/class/rtc/rtc0/since_epoch")).and_then(|t| t.parse::<u64>().ok());
    add("Clock (RTC)", "时间：日志时间戳和文件时间", clock.is_some(), match clock {
        Some(seconds) => format!("{seconds} s since epoch"),
        None => UNREAD.into(),
    });
    // A graphics node of either kind is what the browser's driver opens:
    // kgsl where the kernel has it, the render node where it does not.
    let gpu = ["dev/kgsl-3d0", "dev/dri/renderD128"].into_iter().find(|path| root.join(path).exists());
    add("Graphics: GPU", "内置浏览器的图形加速（Zink 要有设备可开）", gpu.is_some(), match gpu {
        Some(path) => format!("/{path}"),
        None => "no /dev/kgsl-3d0 or /dev/dri/renderD128".into(),
    });
    add("Graphics: dma-heap", "显示缓冲和内置浏览器的内存分配", root.join("dev/dma_heap/system").exists(), "/dev/dma_heap/system".into());
    let inputs = fs::read_dir(root.join("dev/input"))
        .map(|dirs| dirs.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("event")).count())
        .unwrap_or(0);
    add("Input events", "触摸事件：点按和滑动送到页面的那条路", inputs > 0, format!("{inputs} event devices"));

    // The modem partition the drivers read their firmware from: the WLAN
    // chip, the ADSP, and the graphics driver all ask for images there.
    let firmware = root.join("firmware").exists();
    add("Firmware mount", "固件来源：WLAN、ADSP、GPU 的镜像都在 modem 分区上", firmware, "/firmware".into());

    // The USB functions this recovery serves, and where its files are.
    for (name, folder) in [("USB: adb", "dev/usb-ffs/adb"), ("USB: file transfer", "dev/usb-ffs/mtp")] {
        let endpoints = count(&root.join(folder), "ep");
        let said = match endpoints {
            0 => format!("missing /{folder}"),
            n => format!("{n} endpoints in /{folder}"),
        };
        add(name, if name.contains("adb") { "adb 调试、导出日志、抓现场数据" } else { "文件传输：电脑上看到手机存储" }, endpoints > 0, said);
    }
    let udcs = fs::read_dir(root.join("sys/class/udc"))
        .map(|dirs| dirs.flatten().count())
        .unwrap_or(0);
    add("USB controller (UDC)", "USB 枚举：adb 和文件传输都要绑到它上面", udcs > 0, format!("{udcs} controllers"));
    let storage = fs::read_dir(root.join("sdcard")).ok().map(|entries| entries.flatten().count());
    add("Internal storage", "文件管理、备份与恢复、设置备份、浏览器运行时", storage.is_some(), match &storage {
        Some(entries) => format!("/sdcard {entries} entries"),
        None => "/sdcard not open".into(),
    });
    let names: Vec<String> = fs::read_dir(root.join("dev/block/by-name"))
        .map(|entries| entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    let needed = ["super", "recovery_a", "userdata"];
    let missing: Vec<&str> = needed.iter().copied().filter(|n| !names.contains(&n.to_string())).collect();
    add("Partitions", "安装、备份、恢复、清除数据", missing.is_empty() && !names.is_empty(), match (names.len(), missing.is_empty()) {
        (0, _) => "no /dev/block/by-name".into(),
        (_, true) => format!("{} partitions", names.len()),
        (_, false) => format!("missing {}", missing.join(", ")),
    });

    // 这个分区不在启动时挂上，是用到的时候才挂：问的是它有没有。
    let metadata = root.join("dev/block/by-name/metadata").exists();
    add("Metadata partition", "保存的解锁、设置备份、双系统的系统表都在 metadata 分区", metadata, "/dev/block/by-name/metadata".into());
    let persist = root.join("mnt/vendor/persist").exists();
    add("Persist mount", "persist 分区：传感器校准与指纹数据，刷机时要挂上", persist, "/mnt/vendor/persist".into());

    // What the recovery hands the installed system: SELinux labels, the
    // root solution's modules, and the tools that install, wipe and log use.
    let selinux = root.join("sys/fs/selinux").exists();
    add("SELinux", "装包后修复文件上下文、让系统能开机", selinux, "/sys/fs/selinux".into());
    let modules_dir = root.join("data/adb/modules");
    add("Root modules", "root 模块管理：列出和安装模块（需先解密）", modules_dir.is_dir(), "/data/adb/modules".into());
    // 解锁 data 要走 binder 上的 gatekeeper，super 里的逻辑分区要经
    // device-mapper，sparse 镜像要经 loop，系统自带的程序要 system 分区。
    let normal = root.join("dev/binder").exists();
    let hardware = root.join("dev/hwbinder").exists() || root.join("dev/binderfs/hwbinder").exists();
    add("Binder devices", "解锁 data、记住的锁屏密码：gatekeeper 走 binder", normal && hardware, format!("binder {}, hwbinder {}", if normal { "ok" } else { "missing" }, if hardware { "ok" } else { "missing" }));
    add("NFC / secure element", "解锁与保存的密码：安全元件在 NFC 芯片里，服务靠它应答", root.join("dev/nq-nci").exists(), "/dev/nq-nci".into());
    add("Device mapper", "super 里的逻辑分区：安装、备份、挂载都要经它", root.join("dev/device-mapper").exists(), "/dev/device-mapper".into());
    add("Loop devices", "sparse 镜像安装：losetup 要靠它", root.join("dev/loop-control").exists(), "/dev/loop-control".into());
    add("System mount", "system 分区：系统自带的工具与 OTA 从这里读", root.join("mnt/system").exists(), "/mnt/system".into());
    let tools: Vec<&str> = ["fsck.f2fs", "e2fsck", "make_f2fs", "mke2fs"]
        .into_iter()
        .filter(|t| root.join(format!("system/bin/{t}")).exists() || root.join(format!("mnt/system/system/bin/{t}")).exists())
        .collect();
    add("Filesystem tools", "挂载页的检查与格式化：fsck 与 mkfs", tools.len() == 4, match tools.len() {
        0 => "none of fsck.f2fs, e2fsck, make_f2fs, mke2fs".into(),
        n => format!("{n} of 4: {}", tools.join(", ")),
    });
    let metadata = text(&root.join("metadata/skyward/unlock")).is_some();
    add("Saved unlock", "记住的锁屏密码：下次解密 data 不用再输入", metadata, "/metadata/skyward/unlock".into());
    for (name, path) in [("Tool: losetup", "system/bin/losetup"), ("Tool: sh", "system/bin/sh"), ("Tool: logcat", "system/bin/logcat")] {
        add(name, "安装镜像、终端、导出日志", root.join(path).exists(), format!("/{path}"));
    }

    checks
}

/// A dash reads the same in every language.
const UNREAD: &str = "—";

/// What a file says, trimmed; none where it is not there or cannot be read.
fn text(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok().map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

/// The panel's backlight folder: the one Qualcomm panels expose, or the
/// first one there.
fn backlight_dir(root: &Path) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(root.join("sys/class/backlight"))
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .collect();
    dirs.sort();
    dirs.iter()
        .find(|dir| dir.file_name().is_some_and(|name| name == "panel0-backlight"))
        .or_else(|| dirs.first())
        .cloned()
}

/// How many entries of `dir` hold `extension` in their name, or are named
/// with a number after `extension` — `ep0`, `qca_cld3.ko`.
fn count(dir: &Path, extension: &str) -> usize {
    fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| entry.file_name().to_string_lossy().contains(extension))
                .count()
        })
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct At(PathBuf);

    impl Drop for At {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn at(name: &str) -> At {
        let dir = std::env::temp_dir().join(format!("skyward-ui-checkup-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        At(dir)
    }

    fn put(root: &Path, path: &str, text: &str) {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn every_part_that_answers_is_passed_and_every_part_that_is_not_is_named() {
        let phone = at("phone");
        let root = &phone.0;
        put(root, "sys/class/backlight/panel0-backlight/max_brightness", "4094\n");
        put(root, "sys/class/backlight/panel0-backlight/brightness", "1626\n");
        put(root, "sys/module/msm_drm/parameters/dsi_display0", "qcom,mdss_dsi_panel_AA594_P_7_A0020_dsc_cmd:PanelID-0x00900401\n");
        fs::create_dir_all(root.join("dev/dri")).unwrap();
        fs::write(root.join("dev/dri/card0"), "").unwrap();
        put(root, "proc/bus/input/devices", "I: Bus=0018 Vendor=06cb\nN: Name=\"synaptics-s3910\"\n");
        put(root, "sys/class/power_supply/battery/capacity", "90\n");
        put(root, "sys/class/thermal/thermal_zone0/temp", "42000\n");
        put(root, "sys/class/thermal/thermal_zone1/temp", "35000\n");
        fs::create_dir_all(root.join("sys/class/qcom-haptics")).unwrap();
        put(root, "proc/modules", "qca_cld3_peach_v2 1234 0 - Live 0x0\ntouch 12 0 - Live 0x0\n");
        put(root, "vendor_dlkm/lib/modules/modules.dep", "a.ko:\n");
        fs::write(root.join("vendor_dlkm/lib/modules/a.ko"), "").unwrap();
        put(root, "system_dlkm/lib/modules/rfkill.ko", "");
        for ep in ["ep0", "ep1"] {
            put(root, &format!("dev/usb-ffs/adb/{ep}"), "");
            put(root, &format!("dev/usb-ffs/mtp/{ep}"), "");
        }
        put(root, "sys/class/remoteproc/remoteproc3/name", "3000000.remoteproc-adsp\n");
        put(root, "sys/class/remoteproc/remoteproc3/state", "running\n");
        put(root, "sys/class/rtc/rtc0/since_epoch", "1766300000\n");
        for device in ["dev/kgsl-3d0", "dev/dma_heap/system", "dev/input/event0", "dev/input/event1"] {
            put(root, device, "");
        }
        for device in ["dev/binder", "dev/hwbinder", "dev/device-mapper", "dev/loop-control"] {
            put(root, device, "");
        }
        fs::create_dir_all(root.join("mnt/system/system/bin")).unwrap();
        for tool in ["fsck.f2fs", "e2fsck", "make_f2fs", "mke2fs"] {
            put(root, &format!("mnt/system/system/bin/{tool}"), "");
        }
        fs::create_dir_all(root.join("firmware/image")).unwrap();
        fs::create_dir_all(root.join("sys/class/udc/a600000.dwc3")).unwrap();
        fs::create_dir_all(root.join("sys/class/net/wlan0")).unwrap();
        fs::create_dir_all(root.join("mnt/vendor/persist")).unwrap();
        fs::create_dir_all(root.join("sys/fs/selinux")).unwrap();
        fs::create_dir_all(root.join("data/adb/modules")).unwrap();
        put(root, "metadata/skyward/unlock", "1234");
        for tool in ["losetup", "sh", "logcat"] {
            put(root, &format!("system/bin/{tool}"), "");
        }
        fs::create_dir_all(root.join("sdcard/DCIM")).unwrap();
        put(root, "dev/nq-nci", "");
        put(root, "dev/block/by-name/metadata", "");
        for part in ["super", "recovery_a", "recovery_b", "userdata"] {
            put(root, &format!("dev/block/by-name/{part}"), "");
        }

        let checks = collect(root);
        let failed: Vec<&Check> = checks.iter().filter(|c| !c.ok).collect();
        assert!(failed.is_empty(), "{failed:?}");
        assert!(checks.iter().all(|c| !c.affects.is_empty()), "every check says what it breaks");
        assert_eq!(checks.len(), 37, "every part the recovery reads is checked once");
        let detail = |name: &str| checks.iter().find(|c| c.name == name).map(|c| c.detail.clone());
        assert_eq!(detail("Panel backlight").as_deref(), Some("max 4094, at 1626"));
        assert_eq!(detail("Panel").as_deref(), Some("qcom,mdss_dsi_panel_AA594_P_7_A0020_dsc_cmd"));
        assert_eq!(detail("Battery").as_deref(), Some("90%"));
        assert_eq!(detail("WLAN module").as_deref(), Some("qca_cld3_peach_v2"));
        assert_eq!(detail("Thermal zones").as_deref(), Some("2 reporting"));

        // A phone with nothing in place fails every check and says why
        // instead of guessing.
        let bare = at("broken");
        let root = &bare.0;
        fs::create_dir_all(root.join("dev/block/by-name")).unwrap();
        fs::write(root.join("dev/block/by-name/super"), "").unwrap();
        let checks = collect(root);
        let of = |name: &str| checks.iter().find(|c| c.name == name).cloned().expect("a check of that name");
        assert!(!of("Panel backlight").ok && of("Panel backlight").detail.contains("no /sys/class/backlight"));
        assert!(!of("Panel").ok);
        assert_eq!(of("Partitions").detail, "missing recovery_a, userdata");
        assert!(!of("Touchscreen").ok && of("Touchscreen").detail == "no touch device");
        assert_eq!(of("Modules: vendor_dlkm").detail, "missing /vendor_dlkm/lib/modules");
        assert_eq!(of("USB: adb").detail, "missing /dev/usb-ffs/adb");
        assert!(!of("Internal storage").ok && of("Internal storage").detail == "/sdcard not open");
    }
}
