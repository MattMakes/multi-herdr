use std::fs;
use std::path::Path;

fn read_repo_file(rel: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

#[test]
fn grs_15_worktree_creation_seeds_no_godot_cache_and_shares_no_target_dir() {
    for source in [
        "crates/horch-core/src/taskledger/finish/mod.rs",
        "crates/horch-core/src/taskledger/worktree_ops.rs",
        "crates/horch-core/src/taskledger/prestage.rs",
        "crates/horch-core/src/vcs/landing.rs",
    ] {
        let code = read_repo_file(source);
        assert!(
            !code.contains(".godot") && !code.contains("CARGO_TARGET_DIR"),
            "{source} must not seed .godot or share CARGO_TARGET_DIR"
        );
    }
}
