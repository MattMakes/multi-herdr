use std::path::Path;
use std::process::Command;

use horch_core::roster::{
    fallback_problems, offered_in, Phase, ProjectFacts, Requirement, Roster, Teammate,
};
use horch_core::skills::{stable_skill_dir, SkillCatalog, BUNDLED_SKILL_FILES};

struct Persona {
    name: &'static str,
    phase: Phase,
    model: &'static str,
    effort: &'static str,
    system_prompt: Option<&'static str>,
    compact_window: u64,
    fallback: &'static str,
    disallowed: &'static [&'static str],
    skills: &'static [&'static str],
    available: &'static [&'static str],
}

const OPUS: Option<&str> = Some("sr_eng_system_prompt");
const AGENT: &[&str] = &["Agent"];

const fn opus(
    name: &'static str,
    phase: Phase,
    effort: &'static str,
    skill: &'static [&'static str],
) -> Persona {
    Persona {
        name,
        phase,
        model: "opus",
        effort,
        system_prompt: OPUS,
        compact_window: 200_000,
        fallback: "codex-sol",
        disallowed: AGENT,
        skills: skill,
        available: &[],
    }
}

const fn sonnet(name: &'static str, phase: Phase, skill: &'static [&'static str]) -> Persona {
    Persona {
        name,
        phase,
        model: "sonnet",
        effort: "medium",
        system_prompt: None,
        compact_window: 150_000,
        fallback: "codex-terra",
        disallowed: AGENT,
        skills: skill,
        available: &[],
    }
}

const PERSONAS: [Persona; 11] = [
    opus(
        "ddd-understand",
        Phase::Research,
        "medium",
        &["ddd-understand"],
    ),
    opus("ddd-discover", Phase::Research, "medium", &["ddd-discover"]),
    opus("ddd-decompose", Phase::Plan, "high", &["ddd-decompose"]),
    Persona {
        available: &["book-team-topologies", "book-good-strategy-bad-strategy"],
        ..opus("ddd-strategize", Phase::Plan, "high", &["ddd-strategize"])
    },
    opus("ddd-connect", Phase::Plan, "high", &["ddd-connect"]),
    Persona {
        available: &["book-team-topologies"],
        ..opus("ddd-organise", Phase::Plan, "high", &["ddd-organise"])
    },
    opus("ddd-balance", Phase::Validation, "high", &["ddd-balance"]),
    Persona {
        disallowed: &["Agent", "Edit", "NotebookEdit"],
        available: &["decision-options"],
        ..opus("ddd-decision-strategist", Phase::Plan, "high", &[])
    },
    sonnet("ddd-define", Phase::Plan, &["ddd-define"]),
    sonnet("ddd-code", Phase::Implementation, &["ddd-code"]),
    sonnet("ddd-contracts", Phase::Implementation, &["ddd-contracts"]),
];

const DDD_SKILLS: [&str; 11] = [
    "ddd-orchestrate",
    "ddd-understand",
    "ddd-discover",
    "ddd-decompose",
    "ddd-strategize",
    "ddd-connect",
    "ddd-organise",
    "ddd-balance",
    "ddd-define",
    "ddd-code",
    "ddd-contracts",
];

fn builtin() -> Roster {
    Roster::builtin().expect("the built-in roster loads")
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn assert_launch_fields(t: &Teammate, p: &Persona) {
    assert_eq!(t.phase, Some(p.phase), "{}", p.name);
    assert_eq!(t.model.as_deref(), Some(p.model), "{}", p.name);
    assert_eq!(t.effort.as_deref(), Some(p.effort), "{}", p.name);
    assert_eq!(t.system_prompt.as_deref(), p.system_prompt, "{}", p.name);
    assert_eq!(t.compact_window, Some(p.compact_window), "{}", p.name);
    assert_eq!(t.compact_at, Some(300_000), "{}", p.name);
    assert_eq!(t.fallbacks, strings(&[p.fallback]), "{}", p.name);
}

fn assert_access_fields(t: &Teammate, p: &Persona) {
    assert_eq!(t.disallowed_tools, strings(p.disallowed), "{}", p.name);
    assert_eq!(t.skills, strings(p.skills), "{}", p.name);
    assert_eq!(t.available_skills, strings(p.available), "{}", p.name);
    assert_eq!(t.requires, [Requirement::Node], "{}", p.name);
    assert_eq!(t.offer_when, strings(&["ddd"]), "{}", p.name);
}

#[test]
fn every_ddd_persona_loads_checks_and_matches_its_row() {
    let roster = builtin();
    assert_eq!(roster.check(), Vec::<String>::new());
    assert_eq!(fallback_problems(&roster), Vec::<String>::new());
    for p in &PERSONAS {
        let t = roster.require(p.name).expect("persona is in the roster");
        assert_launch_fields(t, p);
        assert_access_fields(t, p);
    }
}

#[test]
fn ddd_personas_are_offered_only_in_a_ddd_project() {
    let roster = builtin();
    let plain = ProjectFacts::from_names(["Cargo.toml", "src"]);
    let ddd = ProjectFacts::from_names(["Cargo.toml", "ddd"]);
    for p in &PERSONAS {
        let t = roster.require(p.name).unwrap();
        assert!(
            !offered_in(t, Some(&plain)),
            "{} offered without ddd",
            p.name
        );
        assert!(offered_in(t, Some(&ddd)), "{} hidden with ddd", p.name);
    }
}

#[test]
fn ddd_orchestrate_belongs_to_the_orchestrators_only() {
    let mut roster = builtin();
    for name in ["orchestrator", "orchestrator-codex"] {
        let t = roster.require(name).unwrap();
        assert!(
            t.available_skills.iter().any(|s| s == "ddd-orchestrate"),
            "{name}"
        );
    }
    let mut opus = roster.require("opus").unwrap().clone();
    opus.skills.push("ddd-orchestrate".into());
    crate::common::insert_teammate(&mut roster, opus);
    let problems = roster.check();
    assert!(
        problems
            .iter()
            .any(|p| p.contains("opus: skill 'ddd-orchestrate' belongs to the orchestrator only")),
        "{problems:?}"
    );
}

fn markdown_of(skill: &str) -> Vec<(&'static str, &'static str)> {
    let prefix = format!("{skill}/");
    BUNDLED_SKILL_FILES
        .iter()
        .filter(|(path, _)| path.starts_with(&prefix) && path.ends_with(".md"))
        .map(|&(path, bytes)| (path, std::str::from_utf8(bytes).expect("markdown is utf-8")))
        .collect()
}

fn all_ddd_markdown() -> Vec<(&'static str, &'static str)> {
    DDD_SKILLS.iter().flat_map(|s| markdown_of(s)).collect()
}

fn hits(files: &[(&str, &str)], needles: &[&str]) -> Vec<String> {
    files
        .iter()
        .flat_map(|(path, text)| {
            needles
                .iter()
                .filter(|n| text.contains(**n))
                .map(move |n| format!("{path}: {n}"))
        })
        .collect()
}

#[test]
fn every_ddd_skill_is_bundled() {
    let catalog = SkillCatalog::bundled().unwrap();
    for skill in DDD_SKILLS {
        assert!(catalog.lookup(skill).is_some(), "{skill} is not bundled");
        assert!(!markdown_of(skill).is_empty(), "{skill} has no markdown");
    }
}

#[test]
fn ddd_skill_markdown_names_no_plugin_root_or_home_path() {
    let found = hits(&all_ddd_markdown(), &["${CLAUDE_PLUGIN_ROOT}", "/Users/"]);
    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn ddd_skill_files_ask_for_no_skill_tool_or_subagent() {
    let skill_files: Vec<_> = all_ddd_markdown()
        .into_iter()
        .filter(|(path, _)| path.ends_with("/SKILL.md"))
        .collect();
    assert_eq!(skill_files.len(), DDD_SKILLS.len());
    let forbidden = [
        "Skill tool",
        "invoke the Skill",
        "Use the Skill",
        "Agent tool",
        "subagent_type",
        "spawn a subagent",
    ];
    assert_eq!(hits(&skill_files, &forbidden), Vec::<String>::new());
}

fn referenced_paths(prefix: &str) -> Vec<String> {
    let mut paths: Vec<String> = all_ddd_markdown()
        .iter()
        .flat_map(|(_, text)| text.split(prefix).skip(1))
        .map(|rest| {
            rest.split(|c: char| c.is_whitespace() || "`\"')".contains(c))
                .next()
                .unwrap_or_default()
                .to_string()
        })
        .filter(|path| !path.contains('<'))
        .collect();
    paths.sort();
    paths.dedup();
    paths
}

fn assert_bundled_in_orchestrate(paths: &[String]) {
    assert!(!paths.is_empty(), "no reference found");
    for rel in paths {
        let full = format!("ddd-orchestrate/{rel}");
        assert!(
            BUNDLED_SKILL_FILES.iter().any(|(path, _)| *path == full),
            "{full} is not a bundled file"
        );
    }
}

#[test]
fn every_named_ddd_script_is_a_bundled_file() {
    let scripts = referenced_paths("horch skills path ddd-orchestrate --script ");
    assert!(
        scripts.contains(&"scripts/bin/ddd.mjs".to_string()),
        "{scripts:?}"
    );
    assert_bundled_in_orchestrate(&scripts);
}

#[test]
fn every_named_ddd_reference_is_a_bundled_file() {
    let references = referenced_paths("horch skills read ddd-orchestrate ");
    assert!(
        references.contains(&"references/artifact-contract.md".to_string()),
        "{references:?}"
    );
    assert_bundled_in_orchestrate(&references);
}

fn assert_materialized(dir: &Path) {
    assert!(dir.join("scripts/bin/ddd.mjs").is_file());
    assert!(dir.join("scripts/vendor/elkjs").is_dir());
    assert!(dir.join("scripts/schemas/balance.schema.json").is_file());
}

#[test]
fn ddd_orchestrate_materializes_a_runnable_cli() {
    let state = tempfile::tempdir().unwrap();
    let catalog = SkillCatalog::bundled().unwrap();
    let dir = stable_skill_dir(&catalog, state.path(), "ddd-orchestrate").unwrap();
    assert!(
        dir.starts_with(state.path().canonicalize().unwrap()),
        "{dir:?}"
    );
    assert_materialized(&dir);
    let output = Command::new("node")
        .arg(dir.join("scripts/bin/ddd.mjs"))
        .arg("--help")
        .current_dir(state.path())
        .output()
        .expect("node runs");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
