//! Measures (read-only) and empties well-known cache folders. Deletion never follows links
//! or junctions and silently skips files that are in use.

use crate::facts::Facts;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[derive(Debug, Default, Clone)]
pub struct Spot {
    pub id: &'static str,
    pub dirs: Vec<PathBuf>,
    pub min_age_hours: u64,
    pub admin: bool,
    pub bytes: u64,
    pub files: u64,
    /// At least one folder could not be listed (usually: administrator rights needed).
    pub denied: bool,
}

#[derive(Debug, Default)]
pub struct Storage {
    pub spots: Vec<Spot>,
    pub recycle_bin: u64,
    pub downloads: Option<(PathBuf, u64)>,
    pub windows_old: bool,
    pub hiberfil: u64,
    pub pagefile: u64,
}

#[derive(Default, Debug, PartialEq)]
pub struct Tally {
    pub bytes: u64,
    pub files: u64,
    pub skipped: u64,
    pub denied: bool,
}

fn env(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute())
}

fn old_enough(meta: &std::fs::Metadata, min_age: Duration) -> bool {
    if min_age.is_zero() {
        return true;
    }
    let newest = [meta.modified().ok(), meta.created().ok()]
        .into_iter()
        .flatten()
        .max();
    newest
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age >= min_age)
}

/// Visits every regular file under `dir` (excluding `dir` itself and any reparse point).
fn walk(dir: &Path, tally: &mut Tally, visit: &mut dyn FnMut(&Path, &std::fs::Metadata, &mut Tally)) {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) => {
            if err.kind() == std::io::ErrorKind::PermissionDenied {
                tally.denied = true;
            }
            return;
        }
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_symlink() {
            continue;
        }
        let path = entry.path();
        if kind.is_dir() {
            walk(&path, tally, visit);
        } else if let Ok(meta) = entry.metadata() {
            visit(&path, &meta, tally);
        }
    }
}

pub fn measure_dir(dir: &Path, min_age_hours: u64) -> Tally {
    let min_age = Duration::from_secs(min_age_hours * 3600);
    let mut tally = Tally::default();
    walk(dir, &mut tally, &mut |_, meta, t| {
        if old_enough(meta, min_age) {
            t.bytes += meta.len();
            t.files += 1;
        }
    });
    tally
}

/// Deletes the old-enough files inside `dir`, then the empty sub-folders. `dir` itself is kept.
pub fn empty_dir(dir: &Path, min_age_hours: u64) -> Tally {
    let min_age = Duration::from_secs(min_age_hours * 3600);
    let mut tally = Tally::default();
    walk(dir, &mut tally, &mut |path, meta, t| {
        if !old_enough(meta, min_age) {
            return;
        }
        if meta.permissions().readonly() {
            let mut perms = meta.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            perms.set_readonly(false);
            let _ = std::fs::set_permissions(path, perms);
        }
        match std::fs::remove_file(path) {
            Ok(()) => {
                t.bytes += meta.len();
                t.files += 1;
            }
            Err(_) => t.skipped += 1,
        }
    });
    remove_empty_dirs(dir, true);
    tally
}

fn remove_empty_dirs(dir: &Path, keep: bool) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|k| k.is_dir() && !k.is_symlink()) {
                remove_empty_dirs(&entry.path(), false);
            }
        }
    }
    if !keep {
        let _ = std::fs::remove_dir(dir);
    }
}

fn spot(id: &'static str, dirs: Vec<PathBuf>, min_age_hours: u64, admin: bool) -> Spot {
    let mut s = Spot { id, min_age_hours, admin, ..Default::default() };
    for dir in dirs.into_iter().filter(|d| d.is_dir()) {
        let t = measure_dir(&dir, min_age_hours);
        s.bytes += t.bytes;
        s.files += t.files;
        s.denied |= t.denied;
        s.dirs.push(dir);
    }
    s
}

pub fn spots() -> Vec<(&'static str, Vec<PathBuf>, u64, bool)> {
    let local = env("LOCALAPPDATA");
    let windir = env("SystemRoot");
    let programdata = env("ProgramData");
    let under = |base: &Option<PathBuf>, parts: &[&str]| -> Vec<PathBuf> {
        base.iter().flat_map(|b| parts.iter().map(move |p| b.join(p))).collect()
    };
    let mut shader = under(
        &local,
        &[
            "D3DSCache",
            r"NVIDIA\DXCache",
            r"NVIDIA\GLCache",
            r"AMD\DxCache",
            r"AMD\DxcCache",
            r"AMD\VkCache",
            r"AMD\GLCache",
            r"Intel\ShaderCache",
        ],
    );
    if let Some(low) = local.as_ref().and_then(|l| l.parent()).map(|p| p.join("LocalLow")) {
        shader.push(low.join(r"NVIDIA\PerDriverVersion\DXCache"));
    }
    vec![
        ("temp-user", env("TEMP").into_iter().collect(), 24, false),
        ("temp-windows", under(&windir, &["Temp"]), 24, true),
        ("shader-cache", shader, 0, false),
        ("update-cache", under(&windir, &[r"SoftwareDistribution\Download"]), 0, true),
        (
            "delivery-optimization",
            under(&windir, &[r"ServiceProfiles\NetworkService\AppData\Local\Microsoft\Windows\DeliveryOptimization\Cache"]),
            0,
            true,
        ),
        ("crash-dumps", under(&local, &["CrashDumps"]), 0, false),
        (
            "error-reports",
            under(&programdata, &[r"Microsoft\Windows\WER\ReportArchive", r"Microsoft\Windows\WER\ReportQueue"]),
            0,
            true,
        ),
    ]
}

fn root_file_size(drive: &str, name: &str) -> u64 {
    std::fs::read_dir(format!("{drive}\\"))
        .into_iter()
        .flatten()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name))
        .and_then(|e| e.metadata().ok())
        .map_or(0, |m| m.len())
}

fn downloads_dir() -> Option<PathBuf> {
    let reg = crate::registry::Live;
    use crate::registry::{Hive, RegRead, Val};
    let path = r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders";
    if let Some(Val::Str(p)) = reg.get(Hive::Hkcu, path, "{374DE290-123F-4565-9164-39C4925E467B}") {
        let expanded = p.replace("%USERPROFILE%", &std::env::var("USERPROFILE").unwrap_or_default());
        let dir = PathBuf::from(expanded);
        if dir.is_absolute() && dir.is_dir() {
            return Some(dir);
        }
    }
    env("USERPROFILE").map(|p| p.join("Downloads")).filter(|p| p.is_dir())
}

/// Read-only: sizes only.
pub fn measure(facts: &Facts) -> Storage {
    let spots = spots()
        .into_iter()
        .map(|(id, dirs, age, admin)| spot(id, dirs, age, admin))
        .collect();
    let recycle_bin = facts
        .user_sid
        .as_ref()
        .map(|sid| {
            facts
                .volumes
                .iter()
                .map(|v| {
                    let dir = PathBuf::from(format!("{}\\$Recycle.Bin\\{sid}", v.id));
                    let mut t = Tally::default();
                    walk(&dir, &mut t, &mut |path, meta, t| {
                        // desktop.ini is the folder's own metadata, not recycled content.
                        if !path.file_name().is_some_and(|n| n.eq_ignore_ascii_case("desktop.ini")) {
                            t.bytes += meta.len();
                        }
                    });
                    t.bytes
                })
                .sum()
        })
        .unwrap_or(0);
    let drive = facts.system_drive.clone().unwrap_or_else(|| "C:".into());
    Storage {
        spots,
        recycle_bin,
        downloads: downloads_dir().map(|d| {
            let size = measure_dir(&d, 0).bytes;
            (d, size)
        }),
        windows_old: Path::new(&format!("{drive}\\Windows.old")).is_dir(),
        hiberfil: root_file_size(&drive, "hiberfil.sys"),
        pagefile: root_file_size(&drive, "pagefile.sys"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empties_only_contents_and_respects_age() {
        let root = std::env::temp_dir().join(format!("schennky-clean-{}", std::process::id()));
        let nested = root.join("a").join("b");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(root.join("x.tmp"), [0u8; 100]).unwrap();
        std::fs::write(nested.join("y.tmp"), [0u8; 50]).unwrap();

        assert_eq!(measure_dir(&root, 0), Tally { bytes: 150, files: 2, ..Default::default() });
        // Fresh files are protected by the age filter.
        assert_eq!(empty_dir(&root, 24).files, 0);
        assert!(nested.join("y.tmp").exists());

        let done = empty_dir(&root, 0);
        assert_eq!((done.bytes, done.files), (150, 2));
        assert!(root.is_dir(), "the folder itself is kept");
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0, "empty sub-folders removed");
        std::fs::remove_dir(&root).unwrap();
    }
}
