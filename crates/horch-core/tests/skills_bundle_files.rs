use std::path::Path;

use horch_core::roster::{OperatorSkills, Teammate};
use horch_core::skills::catalog::content_digest_dir;
use horch_core::skills::{reading, MaterializedSkills, SkillCatalog, SkillResolution};
use horch_marketplace::integrity::tree_digest;

use crate::w4_145_build_script_pins::build_script;

const CACHE_FILES: [&str; 3] = [
    "probe-op/scripts/a.pyc",
    "probe-op/scripts/__pycache__/a.cpython-314.pyc",
    "probe-op/scripts/__pycache__/notes.txt",
];

fn write_files(root: &Path, files: &[&str]) {
    for relative in files {
        write_file(root, relative, relative);
    }
}

fn write_file(root: &Path, relative: &str, body: &str) {
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

fn probe_skill(root: &Path) {
    let skill_md = "---\nname: probe-op\ndescription: Probe skill probe-op.\n---\nBody.\n";
    write_file(root, "probe-op/SKILL.md", skill_md);
    write_file(root, "probe-op/scripts/a.py", "print()\n");
    write_file(root, "probe-op/graph/logic.yaml", "nodes: []\n");
}

fn build_files(root: &Path) -> Vec<(String, String)> {
    let mut files = Vec::new();
    build_script::collect_skill_files(root, root, &mut files);
    files.sort();
    files
}

fn bundled_paths(root: &Path) -> Vec<String> {
    build_files(root)
        .into_iter()
        .map(|(path, _)| path)
        .collect()
}

fn digests(root: &Path) -> [String; 3] {
    let skill = root.join("probe-op");
    let built = build_script::skill_digests(&build_files(root), &[]);
    let built: String = built[0].1.iter().map(|b| format!("{b:02x}")).collect();
    [
        format!("sha256:{built}"),
        tree_digest(&skill).unwrap(),
        content_digest_dir(&skill).unwrap().to_string(),
    ]
}

fn probe_teammate(dir: &Path) -> Teammate {
    Teammate {
        name: "probe".into(),
        operator_skills: Some(OperatorSkills {
            dir: dir.display().to_string(),
            names: vec!["probe-op".into()],
        }),
        ..Teammate::default()
    }
}

#[test]
fn the_build_leaves_python_cache_files_out_of_a_skill() {
    let tmp = tempfile::tempdir().unwrap();
    write_files(
        tmp.path(),
        &[
            "alpha/SKILL.md",
            "alpha/scripts/a.py",
            "alpha/scripts/a.pyc",
            "alpha/scripts/__pycache__/a.cpython-314.pyc",
            "alpha/scripts/__pycache__/notes.txt",
            "alpha/scripts/lib/__pycache__/b.cpython-314.pyc",
        ],
    );
    assert_eq!(
        bundled_paths(tmp.path()),
        ["alpha/SKILL.md", "alpha/scripts/a.py"]
    );
}

#[test]
fn the_build_keeps_a_file_whose_name_only_looks_like_a_python_cache() {
    let tmp = tempfile::tempdir().unwrap();
    let kept = [
        "alpha/__pycache__",
        "alpha/__pycache__-notes/a.md",
        "alpha/a.pyc.md",
        "alpha/pyc/b.md",
    ];
    write_files(tmp.path(), &kept);
    assert_eq!(bundled_paths(tmp.path()), kept);
}

#[test]
#[should_panic(expected = "only.pyc' is Python bytecode with no .py source")]
fn the_build_refuses_bytecode_that_has_no_source() {
    let tmp = tempfile::tempdir().unwrap();
    write_files(tmp.path(), &["alpha/SKILL.md", "alpha/scripts/only.pyc"]);
    bundled_paths(tmp.path());
}

#[test]
fn a_folder_with_no_python_cache_keeps_the_digests_recorded_before() {
    let tmp = tempfile::tempdir().unwrap();
    probe_skill(tmp.path());
    let full = "sha256:35af6eb6fa95d0bc07c570125b8ccbb5143e6d0a27b626346a21da91784e46e8";
    let content = "sha256:8029dc2a71e8eda0058939264690c187e1ca88f6b5a908c88314c1adbbe2a0a0";
    assert_eq!(digests(tmp.path()), [full, full, content]);
}

#[test]
fn a_python_cache_changes_no_digest() {
    let tmp = tempfile::tempdir().unwrap();
    probe_skill(tmp.path());
    let clean = digests(tmp.path());
    write_files(tmp.path(), &CACHE_FILES);
    assert_eq!(digests(tmp.path()), clean);
}

#[test]
fn a_digest_refuses_bytecode_that_has_no_source() {
    let tmp = tempfile::tempdir().unwrap();
    probe_skill(tmp.path());
    write_files(tmp.path(), &["probe-op/scripts/only.pyc"]);
    let skill = tmp.path().join("probe-op");
    for message in [
        tree_digest(&skill).unwrap_err().to_string(),
        format!("{:#}", content_digest_dir(&skill).unwrap_err()),
    ] {
        assert!(message.contains("only.pyc' is Python bytecode with no .py source"));
    }
}

#[test]
fn a_launch_copies_no_python_cache_and_lists_none() {
    let ops = tempfile::tempdir().unwrap();
    probe_skill(ops.path());
    write_files(ops.path(), &CACHE_FILES);
    let teammate = probe_teammate(ops.path());
    let bundled = SkillCatalog::bundled().unwrap();
    let resolution = SkillResolution::read(bundled, Some(&teammate), None, |_| Ok(())).unwrap();
    let plan = resolution.plan(&teammate).unwrap();
    let catalog = resolution.into_catalog();
    let state = tempfile::tempdir().unwrap();

    let bundle = MaterializedSkills::materialize(&plan, &catalog, state.path(), "run-1")
        .unwrap()
        .unwrap();

    let copy = bundle.skills_dir().join("probe-op/scripts");
    let copied: Vec<_> = std::fs::read_dir(copy)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(copied, ["a.py"]);
    assert_eq!(
        reading::files(&catalog, "probe-op").unwrap(),
        ["SKILL.md", "graph/logic.yaml", "scripts/a.py"]
    );
}
