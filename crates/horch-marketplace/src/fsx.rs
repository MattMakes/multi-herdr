use std::collections::hash_map::RandomState;
use std::fs::{self, File};
use std::hash::{BuildHasher, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::{MarketplaceError, Result};
use crate::integrity::{classify, read_entries, Kind};

pub fn random_hex() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut out = String::with_capacity(32);
    for salt in [0u64, 1] {
        let mut h = RandomState::new().build_hasher();
        h.write_u128(nanos);
        h.write_u32(std::process::id());
        h.write_u64(n);
        h.write_u64(salt);
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| MarketplaceError::io(path.display().to_string(), no_parent()))?;
    fs::create_dir_all(dir).map_err(|e| MarketplaceError::io(dir.display().to_string(), e))?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = dir.join(format!(".{name}.tmp-{}", random_hex()));
    let write = || -> std::io::Result<()> {
        let mut f = File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        fs::rename(&tmp, path)?;
        sync_dir(dir)
    };
    write().map_err(|e| {
        let _ = fs::remove_file(&tmp);
        MarketplaceError::io(format!("write {}", path.display()), e)
    })
}

pub fn sync_dir(dir: &Path) -> std::io::Result<()> {
    File::open(dir)?.sync_all()
}

fn no_parent() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidInput, "path has no parent")
}

pub fn remove_dir_if_exists(dir: &Path) -> Result<()> {
    match fs::remove_dir_all(dir) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(MarketplaceError::io(format!("remove {}", dir.display()), e)),
    }
}

pub fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    refuse_copy_into_itself(from, to, "HORCH_DATA_DIR")?;
    copy_tree_at(from, to, "")
}

pub fn refuse_copy_into_itself(from: &Path, to: &Path, folder_variable: &str) -> Result<()> {
    let source =
        fs::canonicalize(from).map_err(|e| MarketplaceError::io(from.display().to_string(), e))?;
    let target = real_path(to).map_err(|e| MarketplaceError::io(to.display().to_string(), e))?;
    if target.starts_with(&source) {
        return Err(MarketplaceError::BadSource(format!(
            "horch cannot copy '{}' to '{}', because the copy would be inside the folder that it copies. \
             Set {folder_variable} to a folder outside '{}', or use a source folder that does not hold it",
            source.display(),
            target.display(),
            source.display()
        )));
    }
    Ok(())
}

fn real_path(path: &Path) -> std::io::Result<PathBuf> {
    match (fs::canonicalize(path), path.parent(), path.file_name()) {
        (Err(e), Some(parent), Some(name)) if e.kind() == std::io::ErrorKind::NotFound => {
            Ok(real_path(parent)?.join(name))
        }
        (real, ..) => real,
    }
}

fn copy_tree_at(from: &Path, to: &Path, rel: &str) -> Result<()> {
    make_dir(to)?;
    for entry in read_entries(from)? {
        let (child_rel, kind, _) = classify(&entry, rel)?;
        let target = to.join(entry.file_name());
        match kind {
            Kind::Dir => copy_tree_at(&entry.path(), &target, &format!("{child_rel}/"))?,
            Kind::File => copy_file(&entry.path(), &target, &child_rel)?,
        }
    }
    Ok(())
}

fn make_dir(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir).map_err(|e| MarketplaceError::io(dir.display().to_string(), e))
}

fn copy_file(from: &Path, to: &Path, child_rel: &str) -> Result<()> {
    fs::copy(from, to)
        .map(drop)
        .map_err(|e| MarketplaceError::io(format!("copy {child_rel}"), e))
}

pub fn now_rfc3339() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20_728), (2026, 10, 2));
        assert_eq!(civil_from_days(11_016), (2000, 2, 29));
    }

    #[test]
    fn random_names_differ() {
        assert_ne!(random_hex(), random_hex());
        assert_eq!(random_hex().len(), 32);
    }

    #[test]
    fn copy_tree_copies_nested_files() {
        let tmp = tempfile::tempdir().unwrap();
        let from = tmp.path().join("from");
        fs::create_dir_all(from.join("a/b")).unwrap();
        fs::write(from.join("top"), "1").unwrap();
        fs::write(from.join("a/b/deep"), "2").unwrap();
        let to = tmp.path().join("to");
        copy_tree(&from, &to).unwrap();
        assert_eq!(fs::read_to_string(to.join("top")).unwrap(), "1");
        assert_eq!(fs::read_to_string(to.join("a/b/deep")).unwrap(), "2");
    }

    fn skill_folder() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let from = tmp.path().join("from");
        fs::create_dir(&from).unwrap();
        fs::write(from.join("SKILL.md"), "doc").unwrap();
        (tmp, from)
    }

    fn refusal(from: &Path, to: &Path) -> String {
        let err = copy_tree(from, to).unwrap_err();
        assert!(matches!(err, MarketplaceError::BadSource(_)), "{err:?}");
        err.to_string()
    }

    #[test]
    fn copy_tree_refuses_a_target_below_the_source_and_writes_nothing() {
        let (_tmp, from) = skill_folder();
        let message = refusal(&from, &from.join("data/tree"));
        let source = fs::canonicalize(&from).unwrap();
        let target = source.join("data/tree");
        assert!(
            message.contains(&format!("'{}'", source.display())),
            "{message}"
        );
        assert!(
            message.contains(&format!("'{}'", target.display())),
            "{message}"
        );
        assert!(message.contains("HORCH_DATA_DIR"), "{message}");
        assert!(!from.join("data").exists());
    }

    #[test]
    fn copy_tree_refuses_the_source_as_its_own_target() {
        let (_tmp, from) = skill_folder();
        refusal(&from, &from);
        assert_eq!(fs::read_to_string(from.join("SKILL.md")).unwrap(), "doc");
    }

    #[cfg(unix)]
    #[test]
    fn copy_tree_refuses_a_target_that_a_link_puts_below_the_source() {
        let (tmp, from) = skill_folder();
        let link = tmp.path().join("link");
        std::os::unix::fs::symlink(&from, &link).unwrap();
        refusal(&from, &link.join("tree"));
        refusal(&link, &from.join("tree"));
        assert!(!from.join("tree").exists());
    }

    #[test]
    fn copy_tree_copies_to_a_sibling_that_shares_the_name_prefix() {
        let (tmp, from) = skill_folder();
        let to = tmp.path().join("from-data/tree");
        copy_tree(&from, &to).unwrap();
        assert_eq!(fs::read_to_string(to.join("SKILL.md")).unwrap(), "doc");
    }

    #[cfg(unix)]
    #[test]
    fn copy_tree_refuses_links_special_files_and_odd_names() {
        use std::os::unix::ffi::OsStrExt;
        let tmp = tempfile::tempdir().unwrap();
        let from = tmp.path().join("from");
        fs::create_dir_all(from.join("d")).unwrap();
        let to = tmp.path().join("to");

        std::os::unix::fs::symlink("/etc", from.join("d/link")).unwrap();
        let err = copy_tree(&from, &to).unwrap_err();
        assert!(matches!(err, MarketplaceError::Symlink(p) if p == Path::new("d/link")));
        fs::remove_file(from.join("d/link")).unwrap();

        let socket = std::os::unix::net::UnixListener::bind(from.join("sock")).unwrap();
        let err = copy_tree(&from, &to).unwrap_err();
        assert!(matches!(err, MarketplaceError::NotRegularFile(p) if p == Path::new("sock")));
        drop(socket);
        fs::remove_file(from.join("sock")).unwrap();

        let bad = std::ffi::OsStr::from_bytes(b"bad\xff");
        if fs::write(from.join(bad), "x").is_ok() {
            let err = copy_tree(&from, &to).unwrap_err();
            assert!(matches!(err, MarketplaceError::Traversal(_)), "{err:?}");
        }
    }
}
