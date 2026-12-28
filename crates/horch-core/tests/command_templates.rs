use std::path::{Path, PathBuf};

const TEMPLATES: &[(&str, &str)] = &[
    ("--request ", "<"),
    ("--answer ", "<"),
    ("--check ", "<c"),
    ("set-check T-<n> ", "<"),
    ("recreate acquire ", "<"),
    ("intake run ", "<"),
    ("--text ", "<"),
    ("--prompt ", "<"),
    ("--query ", "<"),
    ("--alts ", "<"),
    ("hark rank ", "<"),
    ("hark find <file> ", "<"),
    ("echo ", "<"),
    ("materials.mjs\" . ", "<"),
    ("materials.mjs)\" . ", "<"),
    ("--section ", "<"),
    ("--include=", "<"),
    ("--export-pack ", "<"),
    ("--export-release ", "<"),
    ("--sign ", "Developer ID Application: <"),
    ("--keychain-profile ", "<"),
    ("git lfs lock ", "<"),
    ("git lfs unlock ", "<"),
    ("git lfs locks --path=", "<"),
    ("lockable -- ", "<"),
    ("git ls-files ", "<"),
    ("git show ", "<"),
    ("git show ", "HEAD:<"),
    ("git checkout ", "<"),
    ("git checkout -- ", "<"),
    ("git grep -w ", "<"),
    ("grep -rw ", "<"),
    ("HEAD -- ", "<"),
    ("--source=<id> -- ", "<"),
    ("<start commit> -- ", "<"),
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("crates/horch-core is 2 levels below the root")
        .to_path_buf()
}

fn read_docs(dir: &Path, out: &mut Vec<(PathBuf, String)>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            read_docs(&path, out);
        } else if path.extension().is_some_and(|e| e == "md" || e == "yaml") {
            let text = std::fs::read_to_string(&path).unwrap();
            let one_line = text
                .replace("\\\"", "\"")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            out.push((path, one_line));
        }
    }
}

fn docs() -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    for dir in ["skills", "teammates", "workflows"] {
        read_docs(&repo_root().join(dir), &mut out);
    }
    out
}

fn answer_in_double_quotes(text: &str) -> bool {
    text.split("--answer ").skip(1).any(|rest| {
        rest.split(['\'', ' '])
            .next()
            .is_some_and(|word| word.contains('"'))
    })
}

#[test]
fn a_command_template_puts_the_text_it_gets_in_single_quotes() {
    let docs = docs();
    let mut faults = Vec::new();
    let mut unused = Vec::new();
    for (before, value) in TEMPLATES {
        for open in ["", "\""] {
            let unquoted = format!("{before}{open}{value}");
            for (path, text) in &docs {
                if text.contains(&unquoted) {
                    faults.push(format!("{}: {unquoted}", path.display()));
                }
            }
        }
        let quoted = format!("{before}'{value}");
        if !docs.iter().any(|(_, text)| text.contains(&quoted)) {
            unused.push(quoted);
        }
    }
    assert!(
        faults.is_empty(),
        "put the value in single quotes:\n{}",
        faults.join("\n")
    );
    assert!(
        unused.is_empty(),
        "no template has these, remove their rows from TEMPLATES: {unused:?}"
    );
}

#[test]
fn a_workflow_command_quotes_the_request_and_each_answer_in_single_quotes() {
    let faults: Vec<_> = docs()
        .into_iter()
        .filter(|(_, text)| text.contains("--request \"") || answer_in_double_quotes(text))
        .map(|(path, _)| path)
        .collect();
    assert!(
        faults.is_empty(),
        "put the request and each answer in single quotes: {faults:?}"
    );
}
