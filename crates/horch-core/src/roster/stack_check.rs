use std::path::Path;

const GODOT: &str =
    r#"bash "$(horch skills path godot-build-verify --script scripts/godot-check.sh)""#;

type Command = fn(Option<&str>) -> String;

pub fn suggested_check(root: &Path) -> Option<String> {
    let stacks: [(&str, Command); 3] = [
        ("Cargo.toml", rust),
        ("project.godot", godot),
        ("Package.swift", swift),
    ];
    stacks
        .into_iter()
        .find_map(|(marker, command)| check_of(root, marker, command))
}

fn check_of(root: &Path, marker: &str, command: Command) -> Option<String> {
    if root.join(marker).is_file() {
        return Some(command(None));
    }
    let commands: Vec<String> = nested_dirs(root, marker)
        .iter()
        .map(|dir| command(Some(dir)))
        .collect();
    (!commands.is_empty()).then(|| commands.join(" && "))
}

fn nested_dirs(root: &Path, marker: &str) -> Vec<String> {
    let mut dirs: Vec<String> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().join(marker).is_file())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| is_plain(name))
        .collect();
    dirs.sort();
    dirs
}

fn is_plain(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn rust(dir: Option<&str>) -> String {
    let manifest = dir
        .map(|d| format!(" --manifest-path {d}/Cargo.toml"))
        .unwrap_or_default();
    format!(
        "cargo test --workspace{manifest} && cargo clippy --workspace --all-targets{manifest} -- -D warnings"
    )
}

fn godot(dir: Option<&str>) -> String {
    match dir {
        Some(d) => format!("(cd {d} && {GODOT})"),
        None => GODOT.to_string(),
    }
}

fn swift(dir: Option<&str>) -> String {
    let path = dir
        .map(|d| format!(" --package-path {d}"))
        .unwrap_or_default();
    format!("swift test{path}")
}
