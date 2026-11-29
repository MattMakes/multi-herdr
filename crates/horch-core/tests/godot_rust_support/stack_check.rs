use std::path::{Path, PathBuf};

use horch_core::roster::suggested_check;

const RUST: &str =
    "cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings";
const NESTED_RUST: &str = "cargo test --workspace --manifest-path rust/Cargo.toml && cargo clippy --workspace --all-targets --manifest-path rust/Cargo.toml -- -D warnings";
const GODOT: &str =
    r#"bash "$(horch skills path godot-build-verify --script scripts/godot-check.sh)""#;
const NESTED_GODOT: &str = r#"(cd godot && bash "$(horch skills path godot-build-verify --script scripts/godot-check.sh)")"#;
const SWIFT: &str = "swift test";

fn project(files: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for file in files {
        let path = dir.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }
    dir
}

fn assert_check(files: &[&str], want: Option<&str>) {
    let dir = project(files);
    assert_eq!(suggested_check(dir.path()).as_deref(), want, "{files:?}");
}

#[test]
fn grs_14_suggested_check_proposes_canonical_command_per_stack() {
    for (files, want) in [
        (&["Cargo.toml", "src/lib.rs"][..], Some(RUST)),
        (&["project.godot", "player.gd"], Some(GODOT)),
        (&["project.godot", "Cargo.toml"], Some(RUST)),
        (&["Package.swift", "Sources/a.swift"], Some(SWIFT)),
        (&["package.json", "README.md"], None),
        (&[], None),
    ] {
        assert_check(files, want);
    }
}

#[test]
fn grs_14_suggested_check_names_the_folder_of_a_nested_stack() {
    for (files, want) in [
        (
            &["rust/Cargo.toml", "godot/project.godot"][..],
            Some(NESTED_RUST),
        ),
        (&["rust/Cargo.toml", "project.godot"], Some(NESTED_RUST)),
        (&["Cargo.toml", "rust/Cargo.toml"], Some(RUST)),
        (&["godot/project.godot"], Some(NESTED_GODOT)),
        (
            &["app/Package.swift"],
            Some("swift test --package-path app"),
        ),
        (
            &["b/Package.swift", "a/Package.swift"],
            Some("swift test --package-path a && swift test --package-path b"),
        ),
    ] {
        assert_check(files, want);
    }
}

#[test]
fn grs_14_suggested_check_skips_hidden_folders_and_names_that_a_shell_expands() {
    for file in [
        ".cache/Cargo.toml",
        "a b/Cargo.toml",
        "$(x)/project.godot",
        "-x/Package.swift",
        "deep/er/Cargo.toml",
    ] {
        assert_check(&[file], None);
    }
}

#[test]
fn grs_14_stack_check_table_names_each_command() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let table: PathBuf = root.join("skills/orchestrate/references/stack-checks.md");
    let table = std::fs::read_to_string(table).unwrap();
    for command in [RUST, NESTED_RUST, GODOT, NESTED_GODOT, SWIFT] {
        assert!(
            table.contains(&format!("`{command}`")),
            "skills/orchestrate/references/stack-checks.md must name `{command}`"
        );
    }
    let script = root.join("skills/godot-build-verify/scripts/godot-check.sh");
    assert!(script.is_file(), "{}", script.display());
}
