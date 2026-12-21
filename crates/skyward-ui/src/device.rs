//! The device page's readings, taken from the kernel's own files: the
//! processor's load and how fast each of its cores runs now, the memory, the
//! hottest thermal zones, and how long the phone has been up. They move by
//! the second, so the page is read again each second it is open, and each
//! reading's load is counted from the one before it.
//!
//! Nothing here fails: a file that is missing or says what cannot be read is
//! left out, and the page shows a dash there. Everything is read under
//! `root`, so a computer tests this against files laid out as a phone's are.

use std::fs;
use std::path::Path;

/// Where the kernel keeps the cores the phone has, and their frequencies.
const CPU: &str = "sys/devices/system/cpu";
/// Where it counts the processor's time, the memory and the seconds since
/// the phone started.
const STAT: &str = "proc/stat";
const MEMINFO: &str = "proc/meminfo";
const UPTIME: &str = "proc/uptime";
/// Where the thermal zones are.
const THERMAL: &str = "sys/class/thermal";

/// A core of the processor, and how fast it runs now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Core {
    pub id: u32,
    /// In kHz, absent until the cpufreq driver answers.
    pub khz: Option<u32>,
}

/// The memory in KiB: all the kernel has to give, and what a program can
/// still be given, as the kernel counts it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mem {
    pub total: u64,
    pub available: u64,
}

impl Mem {
    /// What programs hold and the kernel keeps for itself.
    pub fn used(&self) -> u64 {
        self.total.saturating_sub(self.available)
    }
}

/// A thermal zone: what the kernel calls it, and its temperature in tenths
/// of a degree Celsius, as the battery's driver counts it too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thermal {
    pub name: String,
    pub tenths: i32,
}

/// The processor's time so far, as `/proc/stat` counts it, in jiffies: those
/// it was busy and all those it counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CpuTime {
    pub busy: u64,
    pub total: u64,
}

impl CpuTime {
    /// How busy the processor was between `before` and this reading, as a
    /// percentage: none where it counted no time in between, or counted
    /// less than it had, as a restart makes it.
    pub fn load(&self, before: &CpuTime) -> Option<u8> {
        let busy = self.busy.checked_sub(before.busy)?;
        let total = self.total.checked_sub(before.total)?;
        (total > 0).then(|| ((busy * 100 + total / 2) / total) as u8)
    }
}

/// One reading of the phone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diag {
    pub cores: Vec<Core>,
    /// How busy the processor was since the reading before this one, as a
    /// percentage; none on the first reading, and where the kernel's count
    /// of the time had started over.
    pub load: Option<u8>,
    pub mem: Option<Mem>,
    /// The thermal zones, hottest first.
    pub thermals: Vec<Thermal>,
    /// Seconds since the phone started.
    pub uptime: Option<u64>,
    /// The processor's time so far, which the next reading counts its load
    /// from.
    pub time: Option<CpuTime>,
}

/// The phone's readings now, and the reading before them, whose processor
/// time the load is counted from.
pub fn now(since: Option<&Diag>) -> Diag {
    collect(Path::new("/"), since)
}

/// The readings of the phone laid out under `root`.
pub fn collect(root: &Path, since: Option<&Diag>) -> Diag {
    let time = read(&root.join(STAT)).and_then(|text| cpu_time(&text));
    Diag {
        cores: cores(root),
        load: time.zip(since.and_then(|d| d.time)).and_then(|(now, before)| now.load(&before)),
        mem: read(&root.join(MEMINFO)).and_then(|text| mem(&text)),
        thermals: thermals(&root.join(THERMAL)),
        uptime: read(&root.join(UPTIME)).and_then(|text| uptime(&text)),
        time,
    }
}

/// What a file says, trimmed; none where it is not there or cannot be read.
/// A recovery has to show its pages whatever the kernel's files say, and the
/// reading is taken again a second later, so a file being replaced under it
/// costs one dash on the page and no more.
fn read(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok().map(|text| text.trim().to_string())
}

/// The cores the phone has, and how fast each runs now: those `present`
/// names, or `possible` where the first says nothing.
fn cores(root: &Path) -> Vec<Core> {
    let cpu = root.join(CPU);
    let ids = ["present", "possible"]
        .iter()
        .find_map(|file| read(&cpu.join(file)).and_then(|text| skyward_info::cpulist(&text).ok()));
    let Some(ids) = ids else { return Vec::new() };
    ids.into_iter()
        .map(|id| {
            let dir = cpu.join(format!("cpu{id}/cpufreq"));
            // `scaling_cur_freq` is what the governor set, which every core
            // answers; `cpuinfo_cur_freq` is what the hardware runs at, which
            // some drivers only tell when asked as root.
            let khz = ["scaling_cur_freq", "cpuinfo_cur_freq"].iter().find_map(|file| read(&dir.join(file))?.parse().ok());
            Core { id, khz }
        })
        .collect()
}

/// `/proc/stat`'s `cpu` line, which counts every core together: `user nice
/// system idle iowait irq softirq steal guest guest_nice`. The first eight
/// are the time itself; `guest` and `guest_nice` are counted in `user` and
/// `nice` already, so counting them again would count that time twice.
fn cpu_time(text: &str) -> Option<CpuTime> {
    let line = text.lines().find(|l| l.starts_with("cpu "))?;
    let counts: Vec<u64> = line["cpu ".len()..].split_whitespace().map(|n| n.parse().ok()).collect::<Option<_>>()?;
    // `idle` and `iowait` are the times it did nothing.
    let idle = counts.get(3..5)?.iter().sum::<u64>();
    let total: u64 = counts.iter().take(8).sum();
    let busy = total.checked_sub(idle)?;
    Some(CpuTime { busy, total })
}

/// The memory `/proc/meminfo` counts, in KiB.
fn mem(text: &str) -> Option<Mem> {
    let total = meminfo(text, "MemTotal")?;
    // `MemAvailable` is what a program can still be given without the phone
    // swapping; kernels before 3.14 count only what is free.
    let available = meminfo(text, "MemAvailable").or_else(|| meminfo(text, "MemFree"))?;
    Some(Mem { total, available })
}

/// One count of `/proc/meminfo`, such as `MemTotal:  15472464 kB`.
fn meminfo(text: &str, name: &str) -> Option<u64> {
    let line = text.lines().find(|l| l.starts_with(name) && l[name.len()..].starts_with(':'))?;
    line[name.len() + 1..].trim().strip_suffix("kB")?.trim().parse().ok()
}

/// The seconds since the phone started, the first of `/proc/uptime`'s two
/// counts.
fn uptime(text: &str) -> Option<u64> {
    let seconds: f64 = text.split_whitespace().next()?.parse().ok()?;
    // A count that is not a count, or one the phone's clock cannot hold.
    (seconds.is_finite() && seconds >= 0.0 && seconds < u64::MAX as f64).then_some(seconds as u64)
}

/// The thermal zones under `dir`, hottest first. A phone reports dozens of
/// them, most within a degree of their neighbours', so the page shows the
/// hottest few; a zone that says no temperature is left out.
fn thermals(dir: &Path) -> Vec<Thermal> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    let mut zones: Vec<Thermal> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let tenths = read(&path.join("temp")).and_then(|text| tenths(&text))?;
            let name = read(&path.join("type")).unwrap_or_else(|| entry.file_name().to_string_lossy().into_owned());
            Some(Thermal { name, tenths })
        })
        .collect();
    zones.sort_by(|a, b| b.tenths.cmp(&a.tenths).then_with(|| a.name.cmp(&b.name)));
    zones
}

/// A thermal zone's temperature in tenths of a degree. The kernel counts the
/// zones in thousandths of a degree, and the battery's driver counts itself
/// in tenths, which is how the pages show both.
fn tenths(text: &str) -> Option<i32> {
    let milli: i32 = text.parse().ok()?;
    Some(milli / 100)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A folder of the test's own under the temporary one, taken away with
    /// what is in it once the test is done: this crate builds no fixtures of
    /// its own, and a test gives the files the phone's name instead.
    struct At(PathBuf);

    impl Drop for At {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn at(name: &str) -> At {
        let dir = std::env::temp_dir().join(format!("skyward-ui-device-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        At(dir)
    }

    /// The lines of `/proc/stat` and `/proc/meminfo` a phone answers with,
    /// cut to those this reads: the second of the two counts a second more.
    const BEFORE: &str = "cpu  1188685 28311 490271 9920038 61042 0 12085 0 0 0\ncpu0 100 20 30 400 5 0 1 0 0 0\n";
    const AFTER: &str = "cpu  1198685 28311 490271 10020038 61042 0 12085 0 0 0\n";
    const MEM_TEXT: &str = "MemTotal:       15472464 kB\nMemFree:         2381608 kB\nMemAvailable:    9182734 kB\n";

    #[test]
    fn cpu_time_counts_every_core_and_leaves_the_idle_time_out_of_the_load() {
        let first = cpu_time(BEFORE).expect("a count");
        assert_eq!(first.total, 1188685 + 28311 + 490271 + 9920038 + 61042 + 12085);
        assert_eq!(first.busy, first.total - (9920038 + 61042));
        let later = cpu_time(AFTER).expect("a count");
        assert_eq!(later.load(&first), Some(9), "10000 of the 110000 jiffies counted in between were busy");
        // A tenth of the time busy, to the nearest percent.
        let busy = CpuTime { busy: 110, total: 1100 };
        let idle = CpuTime { busy: 100, total: 1000 };
        assert_eq!(busy.load(&idle), Some(10));
        assert_eq!(CpuTime { busy: 1050, total: 2000 }.load(&idle), Some(95));
        assert_eq!(later.load(&later), None, "no time counted in between");
        assert_eq!(first.load(&later), None, "a count that went backwards, as a restart makes it");
        assert_eq!(cpu_time("cpu0 1 2 3 4 5 6 7 8 9 10\n"), None, "no line for every core together");
        assert_eq!(cpu_time("cpu  nought 1 2 3\n"), None);
        assert_eq!(cpu_time(""), None);
    }

    #[test]
    fn the_memory_is_what_the_kernel_has_to_give_and_what_can_still_be_given() {
        let m = mem(MEM_TEXT).expect("the memory");
        assert_eq!((m.total, m.available, m.used()), (15_472_464, 9_182_734, 6_289_730));
        let older = mem("MemTotal: 1000 kB\nMemFree: 400 kB\n").expect("a kernel that counts only what is free");
        assert_eq!((older.available, older.used()), (400, 600));
        assert_eq!(mem("MemFree: 400 kB\n"), None, "no total");
        assert_eq!(mem("MemTotal: 1000 kB\n"), None, "nothing to count what is available from");
        assert_eq!(mem("MemTotal: 1000 MB\n"), None, "a unit this does not know");
        assert_eq!(mem("MemTotal: many kB\n"), None);
        assert_eq!(meminfo(MEM_TEXT, "MemTota"), None, "a name is the whole name of its count");
    }

    #[test]
    fn the_uptime_is_the_seconds_the_kernel_counts() {
        assert_eq!(uptime("12345.67 45678.90\n"), Some(12345));
        assert_eq!(uptime("0.00 0.00"), Some(0));
        assert_eq!(uptime("inf 0"), None);
        assert_eq!(uptime("-1 0"), None);
        assert_eq!(uptime(""), None);
        assert_eq!(uptime("seconds"), None);
    }

    #[test]
    fn a_thermal_zone_reads_in_thousandths_and_shows_in_tenths() {
        assert_eq!(tenths("42000"), Some(420), "42.0°C");
        assert_eq!(tenths("-500"), Some(-5), "-0.5°C");
        assert_eq!(tenths(""), None);
        assert_eq!(tenths("hot"), None);
    }

    /// A phone's files under `root`: eight cores with the first four at one
    /// frequency and the rest at another, its memory, three thermal zones.
    fn phone(root: &Path) {
        let cpu = root.join(CPU);
        fs::create_dir_all(&cpu).unwrap();
        fs::write(cpu.join("present"), "0-7\n").unwrap();
        fs::write(cpu.join("possible"), "0-7\n").unwrap();
        for id in 0..8 {
            let dir = cpu.join(format!("cpu{id}/cpufreq"));
            fs::create_dir_all(&dir).unwrap();
            if id < 4 {
                fs::write(dir.join("scaling_cur_freq"), "1804800\n").unwrap();
            } else {
                // Some drivers tell only what the hardware runs at.
                fs::write(dir.join("cpuinfo_cur_freq"), "2649600\n").unwrap();
            }
        }
        fs::create_dir_all(root.join("proc")).unwrap();
        fs::write(root.join(STAT), BEFORE).unwrap();
        fs::write(root.join(MEMINFO), MEM_TEXT).unwrap();
        fs::write(root.join(UPTIME), "8123.45 12000.00\n").unwrap();
        for (id, (name, temp)) in [("cpu-0-0-usr", "42000"), ("battery", "35000"), ("skin", "kind of warm")].into_iter().enumerate() {
            let dir = root.join(THERMAL).join(format!("thermal_zone{id}"));
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("type"), format!("{name}\n")).unwrap();
            fs::write(dir.join("temp"), format!("{temp}\n")).unwrap();
        }
    }

    #[test]
    fn a_reading_tells_what_the_phone_file_says() {
        let at = at("phone");
        phone(&at.0);
        let first = collect(&at.0, None);
        assert_eq!(first.load, None, "the first reading has none to count from");
        let freqs: Vec<Option<u32>> = first.cores.iter().map(|c| c.khz).collect();
        assert_eq!(first.cores.iter().map(|c| c.id).collect::<Vec<_>>(), (0..8).collect::<Vec<_>>());
        assert_eq!(&freqs[..4], [Some(1_804_800); 4]);
        assert_eq!(&freqs[4..], [Some(2_649_600); 4], "the cores whose driver tells only what the hardware runs at");
        assert_eq!(first.mem.map(|m| m.total), Some(15_472_464));
        assert_eq!(first.uptime, Some(8123));
        let named: Vec<(&str, i32)> = first.thermals.iter().map(|z| (z.name.as_str(), z.tenths)).collect();
        assert_eq!(named, [("cpu-0-0-usr", 420), ("battery", 350)], "hottest first, and the zone that said no temperature left out");

        // A second later, with one more second counted on the processor.
        fs::write(at.0.join(STAT), AFTER).unwrap();
        let second = collect(&at.0, Some(&first));
        assert_eq!(second.load, Some(9), "counted from the reading before it");
    }

    #[test]
    fn a_phone_that_tells_nothing_gives_a_reading_of_nothing_and_no_failure() {
        let at = at("bare");
        let bare = collect(&at.0, None);
        assert_eq!(bare, Diag { cores: Vec::new(), load: None, mem: None, thermals: Vec::new(), uptime: None, time: None });
        // Half a phone: the cores there, and nothing else.
        fs::create_dir_all(at.0.join(CPU)).unwrap();
        fs::write(at.0.join(CPU).join("present"), "0-1\n").unwrap();
        let half = collect(&at.0, None);
        assert_eq!(half.cores, [Core { id: 0, khz: None }, Core { id: 1, khz: None }], "the cpufreq driver not loaded");
        assert_eq!((half.load, half.mem, half.uptime), (None, None, None));
        // A file that holds what no text does, as one being rewritten can.
        fs::create_dir_all(at.0.join("proc")).unwrap();
        fs::write(at.0.join(MEMINFO), [0xff, 0xfe]).unwrap();
        assert_eq!(collect(&at.0, None).mem, None);
    }
}
