//! The self-check page's answers: whether the things the recovery stands on
//! answer, read from the same files the phone's own pages read. Nothing here
//! changes anything — a check opens a file or lists a folder, and a thing
//! that cannot be read fails and says so.
//!
//! Everything is read under `root`, so a computer tests this against files
//! laid out as a phone's are.

use std::fs;
use std::path::{Path, PathBuf};

/// One check: what it asks after, whether that answered, and what it said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub name: &'static str,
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
    let mut add = |name: &'static str, ok: bool, detail: String| checks.push(Check { name, ok, detail });

    // The panel: its backlight, the node the display driver booted with,
    // and the card this recovery draws on.
    match backlight_dir(root) {
        Some(dir) => {
            let top = text(&dir.join("max_brightness"));
            let at = text(&dir.join("brightness"));
            add("Panel backlight", top.is_some() && at.is_some(), format!("max {}, at {}", top.unwrap_or_else(|| UNREAD.into()), at.unwrap_or_else(|| UNREAD.into())));
        }
        None => add("Panel backlight", false, "no /sys/class/backlight".into()),
    }
    let panel = text(&root.join("sys/module/msm_drm/parameters/dsi_display0"));
    let name = panel.as_deref().and_then(|p| p.split(':').next()).unwrap_or("").to_string();
    add("Panel", !name.is_empty(), if name.is_empty() { UNREAD.into() } else { name });
    add("Display card", root.join("dev/dri/card0").exists(), "/dev/dri/card0".into());

    // The touchscreen, as the kernel registers it.
    let devices = text(&root.join("proc/bus/input/devices")).unwrap_or_default();
    let touch = ["synaptics", "touch", "goodix", "focaltech", "novatek"]
        .iter()
        .find(|needle| devices.to_lowercase().contains(**needle))
        .map(|needle| (*needle).to_string());
    add("Touchscreen", touch.is_some(), touch.clone().unwrap_or_else(|| "no touch device".into()));

    // What the phone can still give: charge and heat.
    let charge = text(&root.join("sys/class/power_supply/battery/capacity"));
    add("Battery", charge.is_some(), charge.map(|c| format!("{c}%")).unwrap_or_else(|| UNREAD.into()));
    let zones = fs::read_dir(root.join("sys/class/thermal")).map(|dirs| {
        dirs.flatten()
            .filter(|entry| text(&entry.path().join("temp")).is_some())
            .count()
    });
    let zones = zones.unwrap_or(0);
    add("Thermal zones", zones > 0, format!("{zones} reporting"));

    // The motor, the modules and the folders they come from.
    add("Haptics", root.join("sys/class/qcom-haptics").exists(), "/sys/class/qcom-haptics".into());
    let modules = text(&root.join("proc/modules")).unwrap_or_default();
    let loaded = modules.lines().count();
    add("Kernel modules", loaded > 0, format!("{loaded} loaded"));
    let wlan = modules.lines().find(|line| line.contains("qca_cld") || line.starts_with("wlan")).map(|line| line.split_whitespace().next().unwrap_or("").to_string());
    add("WLAN module", wlan.is_some(), wlan.clone().unwrap_or_else(|| "not loaded".into()));
    for (name, folder) in [("Modules: vendor_dlkm", "vendor_dlkm/lib/modules"), ("Modules: system_dlkm", "system_dlkm/lib/modules")] {
        let ko = count(&root.join(folder), "ko");
        let said = match ko {
            0 => format!("missing /{folder}"),
            n => format!("{n} modules in /{folder}"),
        };
        add(name, ko > 0, said);
    }

    // The USB functions this recovery serves, and where its files are.
    for (name, folder) in [("USB: adb", "dev/usb-ffs/adb"), ("USB: file transfer", "dev/usb-ffs/mtp")] {
        let endpoints = count(&root.join(folder), "ep");
        let said = match endpoints {
            0 => format!("missing /{folder}"),
            n => format!("{n} endpoints in /{folder}"),
        };
        add(name, endpoints > 0, said);
    }
    let storage = fs::read_dir(root.join("sdcard")).ok().map(|entries| entries.flatten().count());
    add("Internal storage", storage.is_some(), match &storage {
        Some(entries) => format!("/sdcard {entries} entries"),
        None => "/sdcard not open".into(),
    });
    let names: Vec<String> = fs::read_dir(root.join("dev/block/by-name"))
        .map(|entries| entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    let needed = ["super", "recovery_a"];
    let missing: Vec<&str> = needed.iter().copied().filter(|n| !names.contains(&n.to_string())).collect();
    add("Partitions", missing.is_empty() && !names.is_empty(), match (names.len(), missing.is_empty()) {
        (0, _) => "no /dev/block/by-name".into(),
        (_, true) => format!("{} partitions", names.len()),
        (_, false) => format!("missing {}", missing.join(", ")),
    });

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
        fs::create_dir_all(root.join("sdcard/DCIM")).unwrap();
        for part in ["super", "recovery_a", "recovery_b"] {
            put(root, &format!("dev/block/by-name/{part}"), "");
        }

        let checks = collect(root);
        let failed: Vec<&Check> = checks.iter().filter(|c| !c.ok).collect();
        assert!(failed.is_empty(), "{failed:?}");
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
        assert_eq!(of("Partitions").detail, "missing recovery_a");
        assert!(!of("Touchscreen").ok && of("Touchscreen").detail == "no touch device");
        assert_eq!(of("Modules: vendor_dlkm").detail, "missing /vendor_dlkm/lib/modules");
        assert_eq!(of("USB: adb").detail, "missing /dev/usb-ffs/adb");
        assert!(!of("Internal storage").ok && of("Internal storage").detail == "/sdcard not open");
    }
}
