use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger::store;
use sha2::{Digest, Sha256};

use super::install::exe_name;
use super::selfupdate::CURRENT;

const BIN_DIR_FILE: &str = "bin-dir";

pub fn root(ctx: &RuntimeContext) -> PathBuf {
    ctx.paths.data_root.join("versions")
}

fn key(version: &str, exe: &Path) -> Result<String> {
    let bytes = std::fs::read(exe).with_context(|| format!("reading {}", exe.display()))?;
    let digest: String = Sha256::digest(bytes)
        .iter()
        .take(6)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok(format!("{version}-{digest}"))
}

pub fn dir_for(ctx: &RuntimeContext, exe: &Path) -> Result<PathBuf> {
    Ok(root(ctx).join(key(CURRENT, exe)?))
}

pub fn holds(ctx: &RuntimeContext, exe: &Path) -> bool {
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    real(exe).starts_with(real(&root(ctx)))
}

pub fn kept_copy(ctx: &RuntimeContext) -> Option<PathBuf> {
    let exe = ctx.bins.current_exe.as_deref()?;
    if holds(ctx, exe) || !keeps_this_version(ctx) {
        return None;
    }
    let copy = dir_for(ctx, exe).ok()?.join(exe_name("horch"));
    copy.is_file().then_some(copy)
}

fn keeps_this_version(ctx: &RuntimeContext) -> bool {
    let prefix = format!("{CURRENT}-");
    std::fs::read_dir(root(ctx)).is_ok_and(|entries| {
        entries
            .filter_map(|entry| entry.ok())
            .any(|entry| entry.file_name().to_string_lossy().starts_with(&prefix))
    })
}

pub fn record_bin_dir(kept: &Path, dir: &Path) -> Result<()> {
    let file = kept.join(BIN_DIR_FILE);
    std::fs::write(&file, dir.to_string_lossy().as_bytes())
        .with_context(|| format!("writing {}", file.display()))
}

pub fn bin_dir(ctx: &RuntimeContext, exe: &Path) -> Option<PathBuf> {
    if !holds(ctx, exe) {
        return None;
    }
    let kept = exe.canonicalize().ok()?.parent()?.to_path_buf();
    let text = std::fs::read_to_string(kept.join(BIN_DIR_FILE)).ok()?;
    Some(PathBuf::from(text))
}

pub fn prune(ctx: &RuntimeContext, keep: &Path) -> Vec<PathBuf> {
    let is_idle = store::running(&ctx.paths.ledger_db).is_ok_and(|live| live.is_empty());
    let Ok(entries) = std::fs::read_dir(root(ctx)) else {
        return Vec::new();
    };
    entries
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|dir| is_idle && dir != keep && dir.is_dir())
        .filter(|dir| std::fs::remove_dir_all(dir).is_ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use horch_core::runtime::MapEnv;

    fn world() -> (tempfile::TempDir, RuntimeContext, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let data = root.join("data").to_string_lossy().into_owned();
        let env = MapEnv::new("/")
            .with("HOME", "/h")
            .with("XDG_DATA_HOME", &data);
        let mut ctx = RuntimeContext::from_env(&env).unwrap();
        ctx.paths.ledger_db = root.join("ledger.sqlite3");
        (tmp, ctx, root)
    }

    fn build(dir: &Path, bytes: &str) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let exe = dir.join(exe_name("horch"));
        std::fs::write(&exe, bytes).unwrap();
        exe
    }

    #[test]
    fn a_build_has_1_folder_named_by_its_version_and_its_bytes() {
        let (_tmp, ctx, root) = world();
        let a = build(&root.join("a"), "build a");
        let b = build(&root.join("b"), "build b");

        let dir = dir_for(&ctx, &a).unwrap();

        assert_eq!(
            dir.parent(),
            Some(root.join("data/horch/versions").as_path())
        );
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with(&format!("{CURRENT}-")), "{name}");
        assert_eq!(
            dir,
            dir_for(&ctx, &build(&root.join("c"), "build a")).unwrap()
        );
        assert_ne!(dir, dir_for(&ctx, &b).unwrap());
    }

    #[test]
    fn the_kept_copy_is_found_from_the_installed_copy_and_not_from_itself() {
        let (_tmp, mut ctx, root) = world();
        let installed = build(&root.join("bin"), "build a");
        ctx.bins.current_exe = Some(installed.clone());
        assert_eq!(kept_copy(&ctx), None, "nothing is kept yet");

        let kept = build(&dir_for(&ctx, &installed).unwrap(), "build a");
        assert_eq!(kept_copy(&ctx), Some(kept.clone()));
        assert!(holds(&ctx, &kept) && !holds(&ctx, &installed));

        ctx.bins.current_exe = Some(kept);
        assert_eq!(kept_copy(&ctx), None, "a kept copy does not start itself");
    }

    #[test]
    fn the_bin_dir_of_a_kept_copy_is_the_folder_it_was_installed_to() {
        let (_tmp, ctx, root) = world();
        let installed = build(&root.join("bin"), "build a");
        let kept = build(&dir_for(&ctx, &installed).unwrap(), "build a");
        assert_eq!(bin_dir(&ctx, &kept), None, "no folder is recorded yet");

        record_bin_dir(kept.parent().unwrap(), &root.join("bin")).unwrap();

        assert_eq!(bin_dir(&ctx, &kept), Some(root.join("bin")));
        assert_eq!(bin_dir(&ctx, &installed), None);
    }
}
