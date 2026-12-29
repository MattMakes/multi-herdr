use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use super::selfupdate::archive::unpack;

pub const DIR: &str = "complexity-sweep";

pub const ARCHIVE: &str = if cfg!(windows) {
    "complexity-sweep.zip"
} else {
    "complexity-sweep.tar.gz"
};

const CLI: &str = "code/cli/dist/index.js";

pub fn shipped_cli(horch: Option<&Path>) -> Option<PathBuf> {
    let cli = horch?.parent()?.join(DIR).join(CLI);
    cli.is_file().then_some(cli)
}

pub fn install(horch_source: &Path, dir: &Path) -> Result<()> {
    let real = horch_source
        .canonicalize()
        .unwrap_or_else(|_| horch_source.to_path_buf());
    let archive = real.with_file_name(ARCHIVE);
    if !archive.is_file() {
        return Ok(());
    }
    let target = dir.join(DIR);
    let staged = dir.join(format!(".{DIR}.new"));
    let placed = stage(&archive, &staged).and_then(|()| swap_in(&staged.join(DIR), &target));
    let _ = std::fs::remove_dir_all(&staged);
    placed?;
    println!("installed the complexity analyser to {}", target.display());
    Ok(())
}

fn stage(archive: &Path, staged: &Path) -> Result<()> {
    let _ = std::fs::remove_dir_all(staged);
    std::fs::create_dir_all(staged).with_context(|| format!("creating {}", staged.display()))?;
    let packed =
        std::fs::read(archive).with_context(|| format!("opening {}", archive.display()))?;
    unpack(&packed, staged).with_context(|| format!("unpacking {}", archive.display()))?;
    if !staged.join(DIR).join(CLI).is_file() {
        bail!("{} holds no {DIR}/{CLI}", archive.display());
    }
    Ok(())
}

fn swap_in(fresh: &Path, target: &Path) -> Result<()> {
    if target.exists() {
        std::fs::remove_dir_all(target)
            .with_context(|| format!("removing the old {}", target.display()))?;
    }
    std::fs::rename(fresh, target).with_context(|| format!("installing to {}", target.display()))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn release_dir(root: &Path, files: &[(&str, &str)]) -> PathBuf {
        let build = root.join("release");
        std::fs::create_dir_all(&build).unwrap();
        let source = root.join("source");
        for (path, body) in files {
            let file = source.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, body).unwrap();
        }
        let packed = std::process::Command::new("tar")
            .env("COPYFILE_DISABLE", "1")
            .arg("-czf")
            .arg(build.join(ARCHIVE))
            .arg("-C")
            .args([&source, Path::new(DIR)])
            .status()
            .unwrap();
        assert!(packed.success());
        let horch = build.join("horch");
        std::fs::write(&horch, "horch").unwrap();
        horch
    }

    #[test]
    fn install_unpacks_the_archive_next_to_horch_where_shipped_cli_finds_it() {
        let tmp = tempfile::tempdir().unwrap();
        let horch = release_dir(
            tmp.path(),
            &[
                ("complexity-sweep/code/cli/dist/index.js", "new cli"),
                ("complexity-sweep/code/grammars/py.wasm", "wasm"),
            ],
        );
        let bin = tmp.path().join("bin");
        std::fs::create_dir_all(bin.join("complexity-sweep/code/cli/dist")).unwrap();
        std::fs::write(bin.join("complexity-sweep/code/cli/dist/stale.js"), "old").unwrap();

        install(&horch, &bin).unwrap();

        let cli = shipped_cli(Some(&bin.join("horch"))).unwrap();
        assert_eq!(cli, bin.join("complexity-sweep/code/cli/dist/index.js"));
        assert_eq!(std::fs::read_to_string(cli).unwrap(), "new cli");
        assert!(bin.join("complexity-sweep/code/grammars/py.wasm").is_file());
        assert!(!bin.join("complexity-sweep/code/cli/dist/stale.js").exists());
        assert!(!bin.join(".complexity-sweep.new").exists());
    }

    #[test]
    fn install_refuses_an_archive_without_the_cli_and_keeps_the_old_analyser() {
        let tmp = tempfile::tempdir().unwrap();
        let horch = release_dir(tmp.path(), &[("complexity-sweep/README", "no cli")]);
        let bin = tmp.path().join("bin");
        let old = bin.join("complexity-sweep/code/cli/dist/index.js");
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        std::fs::write(&old, "old cli").unwrap();

        let err = install(&horch, &bin).unwrap_err().to_string();

        assert!(err.contains("holds no complexity-sweep/code/cli"), "{err}");
        assert_eq!(std::fs::read_to_string(&old).unwrap(), "old cli");
        assert!(!bin.join(".complexity-sweep.new").exists());
    }

    #[test]
    fn install_without_an_archive_installs_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let horch = tmp.path().join("horch");
        std::fs::write(&horch, "horch").unwrap();
        let bin = tmp.path().join("bin");

        install(&horch, &bin).unwrap();

        assert!(!bin.exists());
        assert_eq!(shipped_cli(Some(&bin.join("horch"))), None);
    }
}
