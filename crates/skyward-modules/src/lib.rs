use anyhow::{anyhow, bail, Context, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

pub mod modprobe;

/// Where a module source's files are in the recovery: the vendor_boot
/// ramdisk's modules under /lib/modules, the vendor_dlkm and vendor
/// partitions where they are mounted, and the kernel's own modules in
/// system_dlkm.
pub fn source_dir(source: &str) -> Result<PathBuf> {
    source_dir_at(Path::new("/"), source)
}

/// [`source_dir`], with `root` where the phone's filesystems stand.
pub fn source_dir_at(root: &Path, source: &str) -> Result<PathBuf> {
    let at = |rel: &str| root.join(rel);
    Ok(match source {
        "vendor_boot" => at("lib/modules"),
        "vendor_dlkm" => at("vendor_dlkm/lib/modules"),
        "vendor" => at("vendor/lib/modules"),
        // The kernel's own modules are in system_dlkm, which some builds
        // flatten into one folder under `flatten/` and others keep where
        // the partition has them, under `lib/modules/`, as the OnePlus 13T
        // does: whichever folder the partition holds is the one used.
        "system_dlkm" if at("system_dlkm/flatten/lib/modules").is_dir() => at("system_dlkm/flatten/lib/modules"),
        "system_dlkm" => at("system_dlkm/lib/modules"),
        _ => bail!("unknown module source {source:?}"),
    })
}

/// Load `names` (module names without `.ko`) with their dependencies, each
/// from the first of `dirs` that holds it. A module the kernel already has
/// counts as loaded. Returns the files loaded, dependencies first.
pub fn load(dirs: &[PathBuf], names: &[String]) -> Result<Vec<PathBuf>> {
    let mut loaded = Vec::new();
    for path in resolve(dirs, names)? {
        insmod(&path, "")?;
        loaded.push(path);
    }
    Ok(loaded)
}

/// The files [`load`] loads, in the order it loads them: the modules and
/// their dependencies, dependencies first.
///
/// A dependency is looked for in every directory, not only the one the
/// module asking for it came from: a `modules.dep` names its modules by the
/// path the installed system mounts them at, which puts modules of
/// system_dlkm under `/system/lib/modules/` there — the 13T's vendor_dlkm
/// does that for `rfkill.ko`, which this recovery has in system_dlkm's own
/// folder.
pub fn resolve(dirs: &[PathBuf], names: &[String]) -> Result<Vec<PathBuf>> {
    // Whichever directory's modules.dep names a module first tells what it
    // depends on; the module itself may be in another one.
    let mut deps: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for dir in dirs {
        if !dir.join("modules.dep").is_file() {
            continue;
        }
        for (module, needs) in parse_dep(dir)?.deps {
            deps.entry(module).or_insert(needs);
        }
    }
    let graph = ModuleGraph { base: PathBuf::new(), deps };
    let mut paths = Vec::new();
    for name in names {
        let file = format!("{name}.ko");
        if locate(dirs, &file).is_none() {
            bail!("{file} is in none of {dirs:?}");
        }
        for m in graph.load_order(std::slice::from_ref(&file)) {
            let path = locate(dirs, &m)
                .ok_or_else(|| anyhow!("{m} is listed in modules.dep but missing from all of {dirs:?}"))?;
            paths.push(path);
        }
    }
    Ok(paths)
}

/// The file `module` in the first of `dirs` that holds it, at its top or
/// under a subfolder, as some builds keep them.
fn locate(dirs: &[PathBuf], module: &str) -> Option<PathBuf> {
    dirs.iter().find_map(|dir| {
        let direct = dir.join(module);
        if direct.exists() { Some(direct) } else { find_file(dir, module) }
    })
}

/// A `modules.dep` graph: each module file mapped to the module files it
/// depends on. Keys and values are reduced to bare file names so the graph is
/// independent of where the modules were sourced from (GKI devices keep them
/// in several places: vendor_boot ramdisk, vendor_dlkm, vendor).
#[derive(Debug, Default)]
pub struct ModuleGraph {
    pub base: PathBuf,
    pub deps: BTreeMap<String, Vec<String>>,
}

pub fn parse_dep(base: impl AsRef<Path>) -> Result<ModuleGraph> {
    let base = base.as_ref().to_path_buf();
    let dep_path = base.join("modules.dep");
    let text = fs::read_to_string(&dep_path)
        .with_context(|| format!("read {}", dep_path.display()))?;
    let mut deps = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((lhs, rhs)) = line.split_once(':') else {
            continue;
        };
        let name = basename(lhs.trim());
        let ds = rhs.split_whitespace().map(basename).collect();
        deps.insert(name, ds);
    }
    Ok(ModuleGraph { base, deps })
}

fn basename(p: &str) -> String {
    Path::new(p)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.to_string())
}

impl ModuleGraph {
    /// Topologically ordered load list. With an empty `requested`, every module
    /// in the graph is scheduled; otherwise only the requested modules and
    /// their transitive dependencies, dependencies first.
    pub fn load_order(&self, requested: &[String]) -> Vec<String> {
        let mut order = Vec::new();
        let mut seen = BTreeSet::new();
        let list: Vec<String> = if requested.is_empty() {
            self.deps.keys().cloned().collect()
        } else {
            requested.to_vec()
        };
        for m in list {
            self.visit(&m, &mut seen, &mut order);
        }
        order
    }

    fn visit(&self, m: &str, seen: &mut BTreeSet<String>, order: &mut Vec<String>) {
        if !seen.insert(m.to_string()) {
            return;
        }
        if let Some(ds) = self.deps.get(m) {
            for d in ds {
                self.visit(d, seen, order);
            }
        }
        order.push(m.to_string());
    }

    pub fn resolve_path(&self, module: &str) -> Option<PathBuf> {
        let direct = self.base.join(module);
        if direct.exists() {
            return Some(direct);
        }
        find_file(&self.base, module)
    }
}

fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    let rd = fs::read_dir(dir).ok()?;
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(f) = find_file(&p, name) {
                return Some(f);
            }
        } else if p.file_name().map(|s| s == name).unwrap_or(false) {
            return Some(p);
        }
    }
    None
}

/// Hand the open module `file` to the kernel with the settings `params`.
#[cfg(target_os = "android")]
fn finit_module(file: &fs::File, params: &str) -> std::io::Result<()> {
    use std::os::unix::io::AsRawFd;
    let params = std::ffi::CString::new(params).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    let rc = unsafe { libc::syscall(libc::SYS_finit_module, file.as_raw_fd(), params.as_ptr(), 0 as libc::c_int) };
    if rc != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(target_os = "android"))]
fn finit_module(_file: &fs::File, _params: &str) -> std::io::Result<()> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "modules are loaded only on the phone"))
}

pub fn insmod(path: impl AsRef<Path>, params: &str) -> Result<()> {
    let path = path.as_ref();
    let f = fs::File::open(path).with_context(|| format!("open {}", path.display()))?;
    match finit_module(&f, params) {
        Ok(()) => Ok(()),
        // Already loaded is success for our purposes.
        Err(e) if e.raw_os_error() == Some(libc::EEXIST) => Ok(()),
        Err(e) => Err(e).with_context(|| format!("finit_module {}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_dependencies_first() {
        let mut deps = BTreeMap::new();
        deps.insert("a.ko".to_string(), vec!["b.ko".to_string()]);
        deps.insert("b.ko".to_string(), vec!["c.ko".to_string()]);
        deps.insert("c.ko".to_string(), vec![]);
        let g = ModuleGraph { base: PathBuf::new(), deps };
        let order = g.load_order(&["a.ko".to_string()]);
        assert_eq!(order, vec!["c.ko", "b.ko", "a.ko"]);
    }

    #[test]
    fn strips_paths_to_basenames() {
        assert_eq!(basename("kernel/drivers/foo/bar.ko"), "bar.ko");
    }
}


#[cfg(test)]
mod source_dir_tests {
    use super::*;

    /// A phone's filesystems under `root`, with `rels` made as folders.
    fn root_with(rels: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for rel in rels {
            fs::create_dir_all(dir.path().join(rel)).unwrap();
        }
        dir
    }

    #[test]
    fn the_kernel_modules_are_found_whichever_way_the_partition_lays_them_out() {
        // As the 13T keeps them: the partition's own lib/modules.
        let flat = root_with(&["system_dlkm/flatten/lib/modules"]);
        assert_eq!(
            source_dir_at(flat.path(), "system_dlkm").unwrap(),
            flat.path().join("system_dlkm/flatten/lib/modules"),
            "a build that flattens them is read from the flatten folder"
        );
        let top = root_with(&["system_dlkm/lib/modules"]);
        assert_eq!(
            source_dir_at(top.path(), "system_dlkm").unwrap(),
            top.path().join("system_dlkm/lib/modules"),
            "a build that keeps them as the partition has them is read from lib/modules"
        );
        // Nothing mounted there yet: the path is the partition's own, so the
        // message about a missing module names a folder the phone knows.
        let bare = root_with(&[]);
        assert_eq!(
            source_dir_at(bare.path(), "system_dlkm").unwrap(),
            bare.path().join("system_dlkm/lib/modules")
        );
    }

    #[test]
    fn the_other_sources_are_where_the_phone_has_them() {
        let root = root_with(&[]);
        assert_eq!(source_dir_at(root.path(), "vendor_boot").unwrap(), root.path().join("lib/modules"));
        assert_eq!(source_dir_at(root.path(), "vendor_dlkm").unwrap(), root.path().join("vendor_dlkm/lib/modules"));
        assert_eq!(source_dir_at(root.path(), "vendor").unwrap(), root.path().join("vendor/lib/modules"));
        let err = source_dir_at(root.path(), "system").unwrap_err().to_string();
        assert!(err.contains("unknown module source"), "{err}");
    }
}


#[cfg(test)]
mod resolve_tests {
    use super::*;

    fn phone(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let path = dir.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        dir
    }

    #[test]
    fn a_dependency_in_another_source_is_still_loaded_before_its_requester() {
        // As the 13T's vendor_dlkm names rfkill: an absolute path in the
        // installed system's terms, while the recovery keeps the file in
        // system_dlkm's folder.
        let root = phone(&[
            ("vendor_dlkm/lib/modules/modules.dep", "/vendor/lib/modules/cfg80211.ko: /system/lib/modules/rfkill.ko\n/vendor/lib/modules/qca_cld3_peach_v2.ko: /vendor/lib/modules/cfg80211.ko\n"),
            ("vendor_dlkm/lib/modules/cfg80211.ko", ""),
            ("vendor_dlkm/lib/modules/qca_cld3_peach_v2.ko", ""),
            ("system_dlkm/lib/modules/rfkill.ko", ""),
        ]);
        let dirs: Vec<PathBuf> = ["vendor_dlkm/lib/modules", "system_dlkm/lib/modules"]
            .iter()
            .map(|rel| root.path().join(rel))
            .collect();
        let order = resolve(&dirs, &["qca_cld3_peach_v2".into()]).unwrap();
        let names: Vec<&str> = order.iter().map(|p| p.file_name().unwrap().to_str().unwrap()).collect();
        assert_eq!(names, ["rfkill.ko", "cfg80211.ko", "qca_cld3_peach_v2.ko"], "dependencies first, from whichever source holds them");
    }

    #[test]
    fn a_module_in_no_source_and_a_dependency_in_none_are_named() {
        let root = phone(&[("vendor_dlkm/lib/modules/modules.dep", "a.ko: gone.ko\n"), ("vendor_dlkm/lib/modules/a.ko", "")]);
        let dirs = vec![root.path().join("vendor_dlkm/lib/modules")];
        let err = resolve(&dirs, &["missing".into()]).unwrap_err().to_string();
        assert!(err.contains("missing.ko is in none of"), "{err}");
        let err = resolve(&dirs, &["a".into()]).unwrap_err().to_string();
        assert!(err.contains("gone.ko is listed in modules.dep but missing"), "{err}");
    }
}
