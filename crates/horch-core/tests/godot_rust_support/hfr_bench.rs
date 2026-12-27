use std::path::{Path, PathBuf};
use std::process::Command;

use horch_core::roster::{ProjectFacts, Roster};
use horch_core::skills::SkillCatalog;

use super::csharp_seats::domain_skill_count;

const BENCH: &str = "skills/godot-hfr-hunt/scripts/hfr_bench.py";

const COMMENTS_OF: &str = "import sys; sys.path.insert(0, sys.argv[1]); \
import comment_lint; from pathlib import Path; \
src, comments = comment_lint.scan(Path(sys.argv[2])); \
print('\\n'.join(c.text for c in comments if not c.exempt))";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(repo().join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"))
}

fn run(program: &str, args: &[&str]) -> (bool, String) {
    let out = Command::new(program)
        .current_dir(repo())
        .args(args)
        .env_remove("GODOT_PATH")
        .output()
        .unwrap_or_else(|e| panic!("{program} runs: {e}"));
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.success(), text)
}

#[test]
fn grs_43_performance_engineer_expects_hfr_hunt_within_the_skill_cap() {
    let roster =
        Roster::load_layered(None, None, Some(repo().join("teammates").to_str().unwrap())).unwrap();
    let t = roster.get("godot-performance-engineer").unwrap();
    assert!(t.skills.iter().any(|s| s == "godot-hfr-hunt"));
    assert!(!t.skills.iter().any(|s| s == "godot-assets-pipeline"));
    assert!(t
        .available_skills
        .iter()
        .any(|s| s == "godot-assets-pipeline"));
    assert_eq!(domain_skill_count(&t.skills), 3, "{:?}", t.skills);

    for (facts, expected) in [
        (vec!["project.godot", "player.gd"], 3),
        (vec!["project.godot", "Game.csproj", "Player.cs"], 5),
    ] {
        let launch = roster
            .clone()
            .with_project_facts(ProjectFacts::from_names(facts.clone()))
            .for_launch(t.clone());
        assert_eq!(
            domain_skill_count(&launch.skills),
            expected,
            "{facts:?}: {:?}",
            launch.skills
        );
    }

    for seat in ["godot-release-engineer", "godot-technical-artist"] {
        let other = roster.get(seat).unwrap();
        assert!(
            other
                .available_skills
                .iter()
                .any(|s| s == "godot-assets-pipeline"),
            "{seat}"
        );
    }
}

#[test]
fn grs_44_hfr_hunt_is_registered_exempt_and_executable() {
    let catalog = SkillCatalog::bundled().unwrap();
    let skill = catalog.lookup("godot-hfr-hunt").expect("it is bundled");
    let copied = skill.copied.as_ref().expect("a bundled skill has a record");
    assert!(copied.copied_files.is_empty(), "{:?}", copied.copied_files);

    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(repo().join(BENCH))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o755);
    assert!(read(BENCH).starts_with("#!/usr/bin/env python3\n"));

    let lint_dir = repo().join("scripts/comments");
    let (ok, out) = run(
        "python3",
        &[
            "-I",
            "-c",
            COMMENTS_OF,
            lint_dir.to_str().unwrap(),
            repo().join(BENCH).to_str().unwrap(),
        ],
    );
    assert!(ok, "{out}");
    assert_eq!(out.trim(), "", "hfr_bench.py holds comments: {out}");

    let (ok, out) = run("python3", &[BENCH, "compare", "--help"]);
    assert!(ok, "{out}");
    assert!(out.contains("--target-fps"), "{out}");
}
