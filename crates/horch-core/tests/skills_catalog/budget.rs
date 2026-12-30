use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use horch_core::skills::catalog::is_graph_path;
use horch_core::skills::{SkillCatalog, BUNDLED_SKILL_FILES};

use super::{MAX_SKILL_DIR_BYTES, MAX_SKILL_MD_BYTES};

fn budget_exempt() -> BTreeSet<String> {
    let catalog = SkillCatalog::bundled().unwrap();
    catalog
        .entries()
        .filter(|e| {
            e.copied
                .as_ref()
                .is_some_and(|c| c.verbatim || c.budget_exempt.is_some())
        })
        .map(|e| e.id.to_string())
        .collect()
}

fn skill_sizes<'a>(files: &[(&'a str, &[u8])]) -> BTreeMap<&'a str, (usize, usize)> {
    let mut sizes: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for (path, bytes) in files {
        let Some((id, rel)) = path.split_once('/') else {
            continue;
        };
        if is_graph_path(rel) {
            continue;
        }
        let size = sizes.entry(id).or_default();
        size.1 += bytes.len();
        if rel == "SKILL.md" {
            size.0 = bytes.len();
        }
    }
    sizes
}

#[test]
fn skills_budget_exempt_only_over_budget() {
    let catalog = SkillCatalog::bundled().unwrap();
    let sizes = skill_sizes(BUNDLED_SKILL_FILES);
    for entry in catalog.entries() {
        if entry
            .copied
            .as_ref()
            .is_some_and(|c| c.budget_exempt.is_some())
        {
            let (md, dir) = sizes[entry.id.as_str()];
            assert!(
                md > MAX_SKILL_MD_BYTES || dir > MAX_SKILL_DIR_BYTES,
                "{}: within the budget ({md} / {dir} bytes); drop budget_exempt",
                entry.id
            );
        }
    }
}

#[test]
fn skills_bundled_size_budget() {
    let exempt = budget_exempt();
    for (id, (md, total)) in skill_sizes(BUNDLED_SKILL_FILES) {
        if !exempt.contains(id) {
            assert!(md <= MAX_SKILL_MD_BYTES, "{id}/SKILL.md: {md} bytes");
            assert!(total <= MAX_SKILL_DIR_BYTES, "{id}: {total} bytes");
        }
    }
}

const EVERY_FILE: &str = "*";

fn text_only_exemptions() -> BTreeMap<String, Vec<String>> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/skills_catalog/not_text_only");
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            let id = path.file_stem().unwrap().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(&path).unwrap();
            (id, text.lines().map(str::to_owned).collect())
        })
        .collect()
}

fn is_text(rel: &str) -> bool {
    let graph_yaml = is_graph_path(rel) && rel.ends_with(".yaml");
    rel.ends_with(".md") || rel.ends_with(".txt") || graph_yaml
}

fn text_only_problems(
    files: &[(&str, &[u8])],
    exempt: &BTreeMap<String, Vec<String>>,
) -> Vec<String> {
    let skill_files: Vec<(&str, &str, &[u8])> = files
        .iter()
        .filter_map(|&(path, bytes)| path.split_once('/').map(|(id, rel)| (id, rel, bytes)))
        .collect();
    let covers = |line: &str, rel: &str| line == EVERY_FILE || line == rel;
    let refused = skill_files
        .iter()
        .filter(|(id, rel, _)| {
            let lines = exempt.get(*id).map(Vec::as_slice).unwrap_or_default();
            !lines.iter().any(|line| covers(line, rel))
        })
        .filter(|(_, rel, bytes)| !is_text(rel) || std::str::from_utf8(bytes).is_err())
        .map(|(id, rel, _)| format!("{id}/{rel} is not a text file"));
    let unused = exempt
        .iter()
        .flat_map(|(id, lines)| lines.iter().map(move |line| (id, line)))
        .filter(|(id, line)| {
            !skill_files
                .iter()
                .any(|(skill, rel, _)| skill == id && covers(line, rel) && !is_text(rel))
        })
        .map(|(id, line)| format!("not_text_only/{id}.txt: '{line}' covers no file"));
    refused.chain(unused).collect()
}

#[test]
fn skills_bundled_text_only() {
    let problems = text_only_problems(BUNDLED_SKILL_FILES, &text_only_exemptions());
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn skills_text_only_problems_finds_each_wrong_file_and_exemption() {
    let files: [(&str, &[u8]); 7] = [
        ("README.md", b"not a skill"),
        ("whole/SKILL.md", b"body"),
        ("whole/scripts/a.py", b"pass"),
        ("part/scripts/listed.sh", b"true"),
        ("part/scripts/other.sh", b"true"),
        ("plain/graph/logic.yaml", b"nodes: []"),
        ("plain/references/bytes.md", b"\xff"),
    ];
    let lines = |lines: &[&str]| lines.iter().map(|l| (*l).to_owned()).collect();
    let exempt = BTreeMap::from([
        ("gone".to_owned(), lines(&[EVERY_FILE])),
        (
            "part".to_owned(),
            lines(&["scripts/listed.sh", "scripts/old.sh"]),
        ),
        ("plain".to_owned(), lines(&[EVERY_FILE])),
        ("whole".to_owned(), lines(&[EVERY_FILE])),
    ]);
    assert_eq!(
        text_only_problems(&files, &exempt),
        [
            "part/scripts/other.sh is not a text file",
            "not_text_only/gone.txt: '*' covers no file",
            "not_text_only/part.txt: 'scripts/old.sh' covers no file",
            "not_text_only/plain.txt: '*' covers no file",
        ]
    );
    assert_eq!(
        text_only_problems(&files[5..], &BTreeMap::new()),
        ["plain/references/bytes.md is not a text file"]
    );
}
