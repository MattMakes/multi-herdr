use std::io::Read;
use std::path::{Component, Path, PathBuf};

use anyhow::{bail, Context, Result};

pub fn exe_name() -> &'static str {
    if cfg!(windows) {
        "herdr.exe"
    } else {
        "herdr"
    }
}

pub fn unix_install_dir(home: &Path, override_dir: Option<&Path>) -> PathBuf {
    match override_dir {
        Some(dir) => dir.to_path_buf(),
        None => home.join(".local").join("bin"),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowsLayout {
    pub releases_dir: PathBuf,
    pub release_dir: PathBuf,
    pub current_dir: PathBuf,
    pub visible_bin: PathBuf,
}

pub fn windows_layout(
    herdr_home: &Path,
    local_app_data: Option<&Path>,
    install_dir_override: Option<&Path>,
    version: &str,
    triple: &str,
) -> WindowsLayout {
    let standalone_root = herdr_home.join("packages").join("standalone");
    let releases_dir = standalone_root.join("releases");
    let release_name = format!("{}-{triple}", crate::manifest::safe_version(version));
    let default_visible = local_app_data
        .map(|base| base.join("Programs").join("Herdr").join("bin"))
        .unwrap_or_else(|| standalone_root.join("bin"));
    WindowsLayout {
        release_dir: releases_dir.join(release_name),
        releases_dir,
        current_dir: standalone_root.join("current"),
        visible_bin: install_dir_override
            .map(Path::to_path_buf)
            .unwrap_or(default_visible),
    }
}

pub fn place_binary(bytes: &[u8], target: &Path) -> Result<()> {
    let dir = target.parent().context("install target has no parent")?;
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let staged = dir.join(format!(
        ".{}.download",
        target.file_name().unwrap_or_default().to_string_lossy()
    ));
    std::fs::write(&staged, bytes).with_context(|| format!("writing {}", staged.display()))?;
    make_executable(&staged)?;
    std::fs::rename(&staged, target).with_context(|| {
        format!(
            "installing to {} (is herdr currently running from there?)",
            target.display()
        )
    })
}

pub fn make_executable(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(path)?.permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(path, perms)
            .with_context(|| format!("marking {} executable", path.display()))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

pub fn extract_zip(bytes: &[u8], dest: &Path) -> Result<()> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .context("the download is not a valid zip archive")?;
    std::fs::create_dir_all(dest).with_context(|| format!("creating {}", dest.display()))?;

    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let name = entry.name()?.into_owned();
        let relative = match entry.enclosed_name() {
            Some(relative) if !is_rooted(&name) => relative,
            _ => bail!(
                "archive entry '{name}' escapes the extraction directory; refusing to install"
            ),
        };
        write_entry(&mut entry, &dest.join(relative))?;
    }
    Ok(())
}

fn is_rooted(name: &str) -> bool {
    matches!(
        Path::new(name).components().next(),
        Some(Component::Prefix(_) | Component::RootDir)
    )
}

fn write_entry(entry: &mut zip::read::ZipFile<'_, impl Read>, out_path: &Path) -> Result<()> {
    if entry.is_dir() {
        std::fs::create_dir_all(out_path)?;
    } else {
        write_file(entry, out_path)?;
    }
    Ok(())
}

fn write_file(entry: &mut impl Read, out_path: &Path) -> Result<()> {
    out_path.parent().map(std::fs::create_dir_all).transpose()?;
    let mut buf = Vec::new();
    entry.read_to_end(&mut buf)?;
    std::fs::write(out_path, &buf).with_context(|| format!("writing {}", out_path.display()))?;
    if out_path.extension().is_some_and(|e| e == "exe") {
        make_executable(out_path)?;
    }
    Ok(())
}

pub fn promote_release(staging: &Path, release_dir: &Path) -> Result<()> {
    if let Some(parent) = release_dir.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let backup = backup_path(release_dir);
    let had_previous = release_dir.exists();
    if had_previous {
        let _ = std::fs::remove_dir_all(&backup);
        std::fs::rename(release_dir, &backup)
            .with_context(|| format!("moving aside {}", release_dir.display()))?;
    }
    let result = std::fs::rename(staging, release_dir);
    finish_swap(
        result,
        release_dir,
        had_previous.then_some(backup.as_path()),
    )
}

fn backup_path(release_dir: &Path) -> PathBuf {
    release_dir.with_file_name(format!(
        ".backup.{}",
        release_dir
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
    ))
}

fn finish_swap(
    result: std::io::Result<()>,
    release_dir: &Path,
    backup: Option<&Path>,
) -> Result<()> {
    if let Err(e) = result {
        if let Some(backup) = backup.filter(|_| !release_dir.exists()) {
            let _ = std::fs::rename(backup, release_dir);
        }
        return Err(e).with_context(|| format!("installing {}", release_dir.display()));
    }
    if let Some(backup) = backup {
        let _ = std::fs::remove_dir_all(backup);
    }
    Ok(())
}

pub fn prune_old_releases(releases_dir: &Path, current: &Path, keep: usize) {
    let Ok(entries) = std::fs::read_dir(releases_dir) else {
        return;
    };
    let mut others: Vec<(std::time::SystemTime, PathBuf)> = entries
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir() && e.path() != current)
        .filter_map(|e| {
            let modified = e.metadata().and_then(|m| m.modified()).ok()?;
            Some((modified, e.path()))
        })
        .collect();
    others.sort_by_key(|o| std::cmp::Reverse(o.0));
    for (_, path) in others.into_iter().skip(keep) {
        let _ = std::fs::remove_dir_all(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip_with(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Vec::new();
        {
            let mut writer = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            for (name, contents) in entries {
                writer.start_file(*name, options).unwrap();
                writer.write_all(contents).unwrap();
            }
            writer.finish().unwrap();
        }
        buf
    }

    #[test]
    fn unix_install_dir_defaults_to_local_bin() {
        let home = Path::new("/Users/a");
        assert_eq!(
            unix_install_dir(home, None),
            PathBuf::from("/Users/a/.local/bin")
        );
        assert_eq!(
            unix_install_dir(home, Some(Path::new("/opt/bin"))),
            PathBuf::from("/opt/bin")
        );
    }

    #[test]
    fn windows_layout_matches_the_official_installer() {
        let layout = windows_layout(
            Path::new(r"C:\Users\a\.herdr"),
            Some(Path::new(r"C:\Users\a\AppData\Local")),
            None,
            "0.8.0-preview.2026-08-04-abc",
            "x86_64-pc-windows-msvc",
        );
        assert!(layout
            .release_dir
            .ends_with("0.8.0-preview.2026-08-04-abc-x86_64-pc-windows-msvc"));
        assert!(layout.release_dir.starts_with(&layout.releases_dir));
        assert!(layout.current_dir.ends_with("current"));
        assert_eq!(
            layout.visible_bin,
            PathBuf::from(r"C:\Users\a\AppData\Local")
                .join("Programs")
                .join("Herdr")
                .join("bin")
        );
    }

    #[test]
    fn windows_layout_honours_an_install_dir_override() {
        let layout = windows_layout(
            Path::new(r"C:\h"),
            Some(Path::new(r"C:\lad")),
            Some(Path::new(r"D:\tools\herdr")),
            "1.0",
            "x86_64-pc-windows-msvc",
        );
        assert_eq!(layout.visible_bin, PathBuf::from(r"D:\tools\herdr"));
    }

    #[test]
    fn windows_release_dir_stays_directly_inside_releases() {
        for version in ["../../etc/evil", r"..\..\evil", "0.8.0"] {
            let layout = windows_layout(
                Path::new("/h"),
                None,
                None,
                version,
                "x86_64-pc-windows-msvc",
            );
            assert!(
                layout.release_dir.starts_with(&layout.releases_dir),
                "{version}"
            );
            assert_eq!(
                layout.release_dir.parent(),
                Some(layout.releases_dir.as_path()),
                "{version} must not add path components"
            );
        }
    }

    #[test]
    fn place_binary_creates_and_replaces() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("nested").join("herdr");

        place_binary(b"v1", &target).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"v1");

        place_binary(b"v2", &target).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"v2");

        let leftovers: Vec<_> = std::fs::read_dir(target.parent().unwrap())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with('.'))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    #[cfg(unix)]
    #[test]
    fn place_binary_marks_the_result_executable() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("herdr");
        place_binary(b"#!/bin/sh\n", &target).unwrap();
        let mode = std::fs::metadata(&target).unwrap().permissions().mode();
        assert_ne!(mode & 0o111, 0, "mode was {mode:o}");
    }

    #[test]
    fn extract_zip_writes_every_entry_including_nested_ones() {
        let tmp = tempfile::tempdir().unwrap();
        let bytes = zip_with(&[
            ("herdr.exe", b"binary"),
            ("conpty/conpty.dll", b"dll"),
            ("conpty/x64/OpenConsole.exe", b"console"),
            ("docs/readme.txt", b"docs"),
        ]);

        extract_zip(&bytes, tmp.path()).unwrap();
        assert_eq!(
            std::fs::read(tmp.path().join("herdr.exe")).unwrap(),
            b"binary"
        );
        assert_eq!(
            std::fs::read(tmp.path().join("conpty").join("conpty.dll")).unwrap(),
            b"dll"
        );
        assert!(tmp
            .path()
            .join("conpty")
            .join("x64")
            .join("OpenConsole.exe")
            .exists());
        assert!(tmp.path().join("docs").join("readme.txt").exists());
    }

    #[test]
    fn extract_zip_refuses_path_traversal() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = tmp.path().join("dest");
        let bytes = zip_with(&[("../escaped.txt", b"pwned")]);

        let err = extract_zip(&bytes, &dest).unwrap_err().to_string();
        assert!(err.contains("escapes the extraction directory"), "{err}");
        assert!(!tmp.path().join("escaped.txt").exists());
    }

    #[test]
    fn extract_zip_refuses_an_absolute_path() {
        let tmp = tempfile::tempdir().unwrap();
        let bytes = zip_with(&[("/rooted.txt", b"pwned")]);

        let err = extract_zip(&bytes, tmp.path()).unwrap_err().to_string();
        assert!(err.contains("escapes the extraction directory"), "{err}");
        assert!(!tmp.path().join("rooted.txt").exists());
    }

    #[test]
    fn extract_zip_rejects_a_non_archive() {
        let tmp = tempfile::tempdir().unwrap();
        let err = extract_zip(b"not a zip at all", tmp.path())
            .unwrap_err()
            .to_string();
        assert!(err.contains("not a valid zip archive"), "{err}");
    }

    #[test]
    fn promote_release_replaces_an_existing_version() {
        let tmp = tempfile::tempdir().unwrap();
        let release = tmp.path().join("releases").join("v1");
        std::fs::create_dir_all(&release).unwrap();
        std::fs::write(release.join("herdr.exe"), b"old").unwrap();

        let staging = tmp.path().join("releases").join(".staging");
        std::fs::create_dir_all(&staging).unwrap();
        std::fs::write(staging.join("herdr.exe"), b"new").unwrap();

        promote_release(&staging, &release).unwrap();
        assert_eq!(std::fs::read(release.join("herdr.exe")).unwrap(), b"new");
        assert!(!staging.exists());
        let leftovers: Vec<_> = std::fs::read_dir(release.parent().unwrap())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with(".backup"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    #[test]
    fn promote_release_installs_when_nothing_was_there() {
        let tmp = tempfile::tempdir().unwrap();
        let release = tmp.path().join("releases").join("v1");
        let staging = tmp.path().join(".staging");
        std::fs::create_dir_all(&staging).unwrap();
        std::fs::write(staging.join("herdr.exe"), b"new").unwrap();

        promote_release(&staging, &release).unwrap();
        assert_eq!(std::fs::read(release.join("herdr.exe")).unwrap(), b"new");
        assert!(!staging.exists());
    }

    #[test]
    fn promote_release_restores_the_previous_release_when_the_swap_fails() {
        let tmp = tempfile::tempdir().unwrap();
        let release = tmp.path().join("releases").join("v1");
        std::fs::create_dir_all(&release).unwrap();
        std::fs::write(release.join("herdr.exe"), b"old").unwrap();
        let missing_staging = tmp.path().join("no-such-staging");

        let err = promote_release(&missing_staging, &release).unwrap_err();
        assert!(format!("{err:#}").contains("installing"), "{err:#}");
        assert_eq!(std::fs::read(release.join("herdr.exe")).unwrap(), b"old");
        assert!(!backup_path(&release).exists(), "backup was renamed back");
    }

    fn set_dir_mtime(dir: &Path, time: std::time::SystemTime) {
        let mut opts = std::fs::OpenOptions::new();
        opts.read(true);
        #[cfg(windows)]
        opts.write(true);
        opts.open(dir).unwrap().set_modified(time).unwrap();
    }

    #[test]
    fn prune_keeps_the_current_release_and_the_newest_others() {
        let tmp = tempfile::tempdir().unwrap();
        let releases = tmp.path().to_path_buf();
        let current = releases.join("v3");
        let epoch = std::time::UNIX_EPOCH;
        for (name, secs) in [("v3", 3_000), ("v2", 2_000), ("v1", 1_000)] {
            let dir = releases.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("herdr.exe"), name).unwrap();
            set_dir_mtime(&dir, epoch + std::time::Duration::from_secs(secs));
        }

        prune_old_releases(&releases, &current, 1);
        assert!(current.exists(), "current release must survive");
        assert!(releases.join("v2").exists(), "newest other must survive");
        assert!(!releases.join("v1").exists(), "oldest must be pruned");
    }
}
