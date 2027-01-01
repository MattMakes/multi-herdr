use std::path::{Path, PathBuf};

use horch_core::roster::Roster;
use horch_core::routing::runs_on::Computer;
use horch_core::skills::SkillCatalog;
use horch_core::taskledger::contention::god_files::GodFileJudgement;
use horch_core::taskledger::contention::grouping::{WorktreeGroupJudgement, WorktreeOverride};
use horch_core::taskledger::map::{self, own};

fn template() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../teammates/ticket-writer.md");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()))
}

fn fenced_after(text: &str, marker: &str) -> String {
    let mut lines = text.lines().skip_while(|l| l.trim() != marker);
    assert!(
        lines.next().is_some(),
        "the template has no '{marker}' line"
    );
    let mut lines = lines.skip_while(|l| !l.trim_start().starts_with("```"));
    assert!(lines.next().is_some(), "no fenced block after '{marker}'");
    let body: Vec<&str> = lines
        .take_while(|l| !l.trim_start().starts_with("```"))
        .collect();
    assert!(!body.is_empty(), "the block after '{marker}' is empty");
    body.join("\n") + "\n"
}

fn lay_out(dir: &Path, ticket: &str, map_text: &str) -> PathBuf {
    let tickets = dir.join("ai_docs/plans/example/tickets");
    std::fs::create_dir_all(&tickets).unwrap();
    let mut linked = 0;
    for (_, target) in map::links(map_text) {
        if target.ends_with(".md") {
            std::fs::write(tickets.join(&target), ticket).unwrap();
            linked += 1;
        }
    }
    assert!(
        linked >= 2,
        "the example MAP links {linked} ticket files; want 2 or more"
    );
    let map_path = tickets.join("MAP.md");
    std::fs::write(&map_path, map_text).unwrap();
    map_path
}

#[test]
fn trf_02_template_example_ticket_has_the_c1_field_block() {
    let ticket = fenced_after(&template(), "== Example ticket ==");
    let mut lines = ticket.lines().filter(|l| !l.trim().is_empty());
    assert!(lines.next().unwrap().starts_with("# 01: "));
    let block: Vec<&str> = lines.take(8).collect();
    let want = [
        "<!-- horch-ticket: 1 -->",
        "**Persona:**",
        "**Kind:**",
        "**Category:**",
        "**Review:**",
        "**Check:**",
        "**Skills:**",
        "**Own:**",
    ];
    for (line, prefix) in block.iter().zip(want) {
        assert!(line.starts_with(prefix), "want '{prefix}', got '{line}'");
    }

    let facts = map::ticket_facts(&ticket);
    assert!(facts.primary.is_some(), "no primary persona");
    assert!(facts.fallback.is_some(), "no fallback persona");
    assert!(facts.category.is_some(), "no known Category");
    assert!(facts.check.is_some(), "no Check command");
    assert!(!facts.skills.is_empty(), "no Skills ids");
    assert!(!facts.own.is_empty(), "no Own paths");
}

#[test]
fn trf_02_template_example_map_parses_with_the_ticket() {
    let text = template();
    let ticket = fenced_after(&text, "== Example ticket ==");
    let map_text = fenced_after(&text, "== Example MAP.md ==");
    assert!(
        !map_text.to_lowercase().contains("| areas"),
        "the example MAP has an Areas column"
    );
    let dir = tempfile::tempdir().unwrap();
    let map_path = lay_out(dir.path(), &ticket, &map_text);

    let selector = map::Selector::new(
        SkillCatalog::bundled().unwrap(),
        Roster::builtin().unwrap(),
        None,
        Computer::with_every_harness(),
    )
    .unwrap();
    let (_, problems) = map::check(&map_path, dir.path(), &selector).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    let parsed = map::read(&map_path, dir.path(), &selector).expect("the example MAP parses");
    assert!(parsed
        .spec_ref
        .as_deref()
        .is_some_and(|s| s == "ai_docs/plans/retry-limit/spec.md"));
    assert!(parsed.items.len() >= 2);
    for item in &parsed.items {
        let t = &item.task;
        assert!(
            !t.primary.is_empty(),
            "ticket {} has no primary persona",
            item.key
        );
        assert!(t.land_check.is_some(), "ticket {} has no Check", item.key);
        assert!(!t.own.is_empty(), "ticket {} has no Own paths", item.key);
        assert!(
            t.task_file.starts_with("ai_docs/plans/example/tickets/"),
            "{}",
            t.task_file
        );
    }
    assert!(
        parsed.items.iter().any(|i| !i.task.blocked_by.is_empty()),
        "the example MAP shows no blocking edge"
    );
}

fn c1_contract() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/specs/ticket-format.md");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()))
}

#[test]
fn trf_02_template_break_down_ticket_follows_the_own_and_worktree_rules() {
    let ticket = fenced_after(&template(), "== Example break-down ticket ==");
    let dir = tempfile::tempdir().unwrap();
    let problems = own::validate_item_own_breaks_down_and_worktree(&ticket, dir.path());
    assert!(problems.is_empty(), "{problems:?}");

    let facts = map::ticket_facts(&ticket);
    assert_eq!(facts.breaks_down.len(), 1);
    assert!(facts.own.contains(&facts.breaks_down[0]));
    assert!(
        facts.own.iter().any(|path| path.ends_with('/')),
        "the example shows no folder with a reason"
    );
    assert_eq!(facts.worktree_override, Some(WorktreeOverride::Isolated));
}

#[test]
fn trf_02_template_judgements_are_read_by_add_map() {
    let text = template();
    let sections = fenced_after(&text, "== Example judgements ==");
    let broken_down =
        map::ticket_facts(&fenced_after(&text, "== Example break-down ticket ==")).breaks_down;

    let god_files = own::parse_god_file_judgements(&sections);
    assert!(
        matches!(
            god_files.get(&broken_down[0]),
            Some(GodFileJudgement::BreakDown { by_keys, .. }) if by_keys == &["01"]
        ),
        "{god_files:?}"
    );
    assert!(
        god_files
            .values()
            .any(|j| matches!(j, GodFileJudgement::Leave { .. })),
        "{god_files:?}"
    );

    let groups = own::parse_worktree_group_judgements(&sections);
    assert!(
        groups
            .values()
            .any(|j| matches!(j, WorktreeGroupJudgement::Group { keys, .. } if keys.len() >= 2)),
        "{groups:?}"
    );
    assert!(
        groups
            .values()
            .any(|j| matches!(j, WorktreeGroupJudgement::Isolated { .. })),
        "{groups:?}"
    );
}

#[test]
fn trf_02_template_and_contract_c1_show_the_same_examples() {
    for (in_template, in_contract) in [
        ("== Example ticket ==", "### 1.3 Example ticket"),
        (
            "== Example break-down ticket ==",
            "### 1.4 Example break-down ticket",
        ),
        ("== Example MAP.md ==", "### 2.1 Example map"),
        ("== Example judgements ==", "### 2.3 Example judgements"),
    ] {
        assert_eq!(
            fenced_after(&template(), in_template),
            fenced_after(&c1_contract(), in_contract),
            "{in_template}"
        );
    }
}

#[test]
fn trf_02_template_names_every_ticket_field_in_the_c1_order() {
    let text = template();
    let start = text.find("== Ticket file contract ==").unwrap();
    let end = text.find("== Example ticket ==").unwrap();
    let fields: Vec<&str> = text[start..end]
        .lines()
        .filter_map(|line| line.strip_prefix("- **")?.split_once(":**"))
        .map(|(name, _)| name)
        .collect();
    assert_eq!(
        fields,
        [
            "Persona",
            "Kind",
            "Category",
            "Review",
            "Check",
            "Skills",
            "Own",
            "Breaks down",
            "Worktree",
            "Do not touch",
        ]
    );
}
