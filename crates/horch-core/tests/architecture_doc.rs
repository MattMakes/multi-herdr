use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn architecture_doc() -> String {
    let path = repo().join("docs/architecture.md");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()))
}

fn first_cells(doc: &str) -> Vec<String> {
    doc.lines()
        .filter_map(|line| line.strip_prefix("| `"))
        .filter_map(|rest| rest.split_once('`'))
        .map(|(cell, _)| cell.to_string())
        .collect()
}

fn core_modules() -> Vec<String> {
    let lib = std::fs::read_to_string(repo().join("crates/horch-core/src/lib.rs")).unwrap();
    lib.lines()
        .filter_map(|l| l.trim().strip_prefix("pub mod "))
        .filter_map(|l| l.strip_suffix(';'))
        .map(str::to_string)
        .collect()
}

#[test]
fn every_core_module_has_a_row_in_the_architecture_doc() {
    let cells = first_cells(&architecture_doc());
    let modules = core_modules();
    assert!(modules.len() > 20, "lib.rs lists {} modules", modules.len());
    let missing: Vec<_> = modules.iter().filter(|m| !cells.contains(m)).collect();
    assert!(
        missing.is_empty(),
        "docs/architecture.md has no module row for {missing:?}"
    );
}

#[test]
fn every_cli_file_has_a_row_in_the_architecture_doc() {
    let cells = first_cells(&architecture_doc());
    let dir = repo().join("crates/horch/src/cmd");
    let mut missing = Vec::new();
    let mut seen = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().to_string_lossy().into_owned();
        seen += 1;
        let listed = if entry.file_type().unwrap().is_dir() {
            cells.contains(&format!("{name}/")) || cells.contains(&format!("{name}.rs"))
        } else {
            cells.contains(&name)
        };
        if !listed {
            missing.push(name);
        }
    }
    assert!(seen > 20, "crates/horch/src/cmd has {seen} entries");
    missing.sort();
    assert!(
        missing.is_empty(),
        "docs/architecture.md has no CLI row for {missing:?}"
    );
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn no_core_type_is_named_plain_ledger() {
    let mut files = Vec::new();
    rust_files(&repo().join("crates/horch-core/src"), &mut files);
    let mut found = Vec::new();
    for file in &files {
        let text = std::fs::read_to_string(file).unwrap();
        for (n, line) in text.lines().enumerate() {
            let words: Vec<&str> = line
                .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                .filter(|w| !w.is_empty())
                .collect();
            let declares = words
                .windows(2)
                .any(|w| matches!(w[0], "struct" | "enum" | "type" | "trait") && w[1] == "Ledger");
            if declares {
                found.push(format!("{}:{}", file.display(), n + 1));
            }
        }
    }
    assert!(files.len() > 100, "scanned {} files", files.len());
    assert!(
        found.is_empty(),
        "name the store (ExecutionStore, taskledger::store::Store): {found:?}"
    );
}

const ADR_NUMBERS_THAT_2_FILES_ALREADY_SHARE: [u32; 10] =
    [199, 200, 201, 202, 205, 206, 207, 220, 232, 233];

#[test]
fn adr_numbers_are_unique() {
    let files = adr_files_by_number();
    assert!(files.len() > 200, "docs/adr has {} numbers", files.len());
    let next_free = files.keys().max().unwrap() + 1;
    let reused: Vec<String> = files
        .iter()
        .filter(|(number, names)| names.len() > allowed_adr_files(**number))
        .map(|(number, names)| format!("{number:04}: {}", names.join(", ")))
        .collect();
    assert!(
        reused.is_empty(),
        "a new file in docs/adr/ has a number that is already used, so a reference such as \
         \"ADR 0042\" does not say which one it means. Give the new file the next free number, \
         {next_free:04}:\n{}",
        reused.join("\n")
    );
    let no_longer_shared: Vec<u32> = ADR_NUMBERS_THAT_2_FILES_ALREADY_SHARE
        .into_iter()
        .filter(|number| files.get(number).map_or(0, Vec::len) < 2)
        .collect();
    assert!(
        no_longer_shared.is_empty(),
        "remove {no_longer_shared:?} from ADR_NUMBERS_THAT_2_FILES_ALREADY_SHARE: 2 files no \
         longer share the number, and the entry would let a new file take it again"
    );
}

fn allowed_adr_files(number: u32) -> usize {
    if ADR_NUMBERS_THAT_2_FILES_ALREADY_SHARE.contains(&number) {
        2
    } else {
        1
    }
}

fn adr_files_by_number() -> BTreeMap<u32, Vec<String>> {
    let mut files: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    for entry in std::fs::read_dir(repo().join("docs/adr")).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        let number = name.split_once('-').and_then(|(n, _)| n.parse().ok());
        if let Some(number) = number {
            files.entry(number).or_default().push(name);
        }
    }
    files.values_mut().for_each(|names| names.sort());
    files
}
