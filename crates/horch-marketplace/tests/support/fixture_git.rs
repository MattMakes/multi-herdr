use std::path::{Path, PathBuf};

pub(crate) fn fixture_git(folder: &Path) -> PathBuf {
    let script = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../horch-marketplace/tests/support/fixture-git");
    let git = folder.join("fixture-git");
    std::os::unix::fs::symlink(script, &git).unwrap();
    git
}
