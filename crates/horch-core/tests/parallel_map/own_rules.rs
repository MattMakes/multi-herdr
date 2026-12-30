use std::collections::BTreeMap;
use std::path::Path;

use horch_core::roster::Roster;
use horch_core::routing::runs_on::Computer;
use horch_core::skills::SkillCatalog;
use horch_core::taskledger::contention::god_files::GodFileJudgement;
use horch_core::taskledger::contention::grouping::{WorktreeGroupJudgement, WorktreeOverride};
use horch_core::taskledger::map::{self, Map, MapItem, Problem, Selector};
use horch_core::taskledger::model::Actor;
use horch_core::taskledger::runs::{self, NewRun};
use horch_core::taskledger::tasks::{self, NewTask, Task};
use horch_core::taskledger::Store;

const OWN_LINE: usize = 6;
const WORKSPACE: &str = "[workspace]\nresolver = \"2\"\nmembers = [\n    \"crates/horch-core\", # core\n    'tools/lint/checker',\n    \"plugins/*\",\n]\n\n[workspace.package]\nversion = \"1.0.0\"\n";

struct Project {
    dir: tempfile::TempDir,
    selector: Selector,
}

impl Project {
    fn with_manifest(manifest: Option<&str>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        if let Some(text) = manifest {
            std::fs::write(dir.path().join("Cargo.toml"), text).unwrap();
        }
        let selector = Selector::new(
            SkillCatalog::bundled().unwrap(),
            Roster::builtin().unwrap(),
            None,
            Computer::with_every_harness(),
        )
        .unwrap();
        Project { dir, selector }
    }

    fn workspace() -> Self {
        let project = Self::with_manifest(Some(WORKSPACE));
        std::fs::create_dir_all(project.root().join("crates/horch-core/src/skill_graph")).unwrap();
        project
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn write_map(&self, ticket: &str, sections: &str) -> std::path::PathBuf {
        std::fs::write(self.root().join("01-a.md"), ticket).unwrap();
        let path = self.root().join("MAP.md");
        let map = format!("# Map\n\n{sections}\n| # | Title |\n|---|---|\n| 01 | [A](01-a.md) |\n");
        std::fs::write(&path, map).unwrap();
        path
    }

    fn check(&self, ticket: &str) -> (Map, Vec<Problem>) {
        let path = self.write_map(ticket, "");
        map::check(&path, self.root(), &self.selector).unwrap()
    }

    fn accepted(&self, fields: &str) -> MapItem {
        let (map, problems) = self.check(&ticket(fields));
        assert_eq!(problems, Vec::new(), "{fields}");
        map.items.into_iter().next().unwrap()
    }

    fn refusal(&self, fields: &str) -> (usize, String) {
        let (_, problems) = self.check(&ticket(fields));
        assert_eq!(problems.len(), 1, "{fields}: {problems:?}");
        assert_eq!(problems[0].file, "01-a.md");
        (problems[0].line, problems[0].problem.clone())
    }

    fn assert_refused(&self, fields: &str, line: usize, parts: &[&str]) {
        let (at, problem) = self.refusal(fields);
        assert_eq!(at, line, "{fields}: {problem}");
        for part in parts {
            assert!(problem.contains(part), "{fields}: {problem}");
        }
    }

    fn judgements(&self, sections: &str) -> Map {
        let path = self.write_map(&ticket("**Own:** `src/a.rs`"), sections);
        let (map, problems) = map::check(&path, self.root(), &self.selector).unwrap();
        assert_eq!(problems, Vec::new());
        map
    }
}

fn ticket(fields: &str) -> String {
    ticket_with("yes", "feature", fields)
}

fn ticket_with(parallel: &str, kind: &str, fields: &str) -> String {
    format!(
        "# 01: A\n\n<!-- horch-ticket: 1 -->\n\
         **Persona:** primary `opus` · **Parallel:** {parallel}\n\
         **Kind:** {kind}\n{fields}\n\n## Goal\n\nDo A.\n"
    )
}

#[test]
fn own_stores_clean_paths_and_drops_the_reasons() {
    let project = Project::workspace();
    let item = project.accepted(
        "**Own:** `./src//a.rs`, `docs/adr/` (new ADRs, 1 per `decision, made` (see `spec(`)), \
         `docs/x/../b.md`, `src/new.rs` (new)",
    );
    assert_eq!(
        item.task.own,
        ["src/a.rs", "docs/adr/", "docs/b.md", "src/new.rs"]
    );
}

#[test]
fn a_narrow_source_folder_with_a_reason_is_accepted() {
    let project = Project::workspace();
    let item =
        project.accepted("**Own:** `crates/horch-core/src/skill_graph/` (new search submodule)");
    assert_eq!(item.task.own, ["crates/horch-core/src/skill_graph/"]);
}

#[test]
fn a_folder_needs_a_slash_and_a_reason_on_its_own_line() {
    let project = Project::workspace();
    for own in [
        "`docs/adr/`",
        "`docs/adr/` ()",
        "`docs/adr/` (  )",
        "`src/a.rs`, `docs/adr/`",
    ] {
        project.assert_refused(
            &format!("**Own:** {own}"),
            OWN_LINE,
            &["'docs/adr/'", "no reason", "exact files"],
        );
    }
    project.assert_refused(
        "**Own:** `crates/horch-core/src/skill_graph` (new search submodule)",
        OWN_LINE,
        &[
            "'crates/horch-core/src/skill_graph'",
            "without a trailing /",
        ],
    );
}

#[test]
fn a_malformed_own_line_is_refused_once() {
    let project = Project::workspace();
    for own in [
        "none",
        "`src/a.rs`,, `src/b.rs`",
        "`src/a.rs` and `src/b.rs`",
        "`src/a.rs`, src/b.rs",
        "`docs/` (open reason",
        "`src/a.rs",
        "` `",
    ] {
        project.assert_refused(&format!("**Own:** {own}"), OWN_LINE, &["Own"]);
    }
}

#[test]
fn own_refuses_every_spelling_of_ai_docs() {
    let project = Project::workspace();
    let absolute = |root: &Path| format!("{}/ai_docs/plans/x.md", root.display());
    for path in [
        "ai_docs".to_string(),
        "ai_docs/plans/x.md".to_string(),
        "./ai_docs/reports/".to_string(),
        "src/../ai_docs/x.md".to_string(),
        absolute(project.root()),
        absolute(&project.root().canonicalize().unwrap()),
    ] {
        project.assert_refused(
            &format!("**Own:** `{path}` (the report)"),
            OWN_LINE,
            &["ai_docs", "outside git", "Kind: report"],
        );
    }
    let item = project.accepted("**Own:** `ai_docs_tool.rs`, `src/ai_docs/x.md`");
    assert_eq!(item.task.own, ["ai_docs_tool.rs", "src/ai_docs/x.md"]);
}

fn assert_whole_crate_refused(project: &Project, paths: &[&str]) {
    for path in paths {
        project.assert_refused(
            &format!("**Own:** `{path}` (a big rewrite)"),
            OWN_LINE,
            &["a reason does not allow it", "narrower folder"],
        );
    }
}

#[test]
fn own_refuses_a_whole_workspace_crate_even_with_a_reason() {
    let project = Project::workspace();
    std::fs::create_dir_all(project.root().join("fuzz")).unwrap();
    std::fs::write(project.root().join("fuzz/Cargo.toml"), "[package]\n").unwrap();
    let absolute = format!("{}/crates/horch-core/", project.root().display());
    assert_whole_crate_refused(
        &project,
        &[
            ".",
            "./",
            "crates/",
            "crates",
            "crates/horch-core/",
            "crates/horch-core",
            "crates/horch-core/src/",
            "crates/horch-core/src/skill_graph/..",
            "tools/lint/",
            "tools/lint/checker/src/",
            "plugins/new/",
            "plugins/new/src",
            "fuzz/",
            "fuzz/src/",
            &absolute,
        ],
    );
}

#[test]
fn files_beside_the_crates_and_a_plain_src_folder_are_not_a_crate() {
    let project = Project::workspace();
    let item = project.accepted(
        "**Own:** `crates/README.md`, `plugins/README.md`, `src/` (web page), \
         `crates/horch-core/tests/` (new suite)",
    );
    assert_eq!(item.task.own.len(), 4);
}

#[test]
fn own_refuses_the_source_root_of_a_single_crate_repository() {
    let project = Project::with_manifest(Some("[package]\nname = \"one\"\n"));
    assert_whole_crate_refused(&project, &[".", "src/", "src"]);
    let item = project.accepted("**Own:** `src/parser/` (new module), `src/lib.rs`");
    assert_eq!(item.task.own, ["src/parser/", "src/lib.rs"]);
}

#[test]
fn own_refuses_the_crates_folder_when_the_repository_has_no_workspace_manifest() {
    let project = Project::with_manifest(None);
    assert_whole_crate_refused(&project, &["crates/", "crates/any/", "crates/any/src/"]);
    let item = project.accepted("**Own:** `crates/any/src/part/` (new module), `src/` (all)");
    assert_eq!(item.task.own, ["crates/any/src/part/", "src/"]);
}

#[test]
fn breaks_down_takes_files_that_the_ticket_owns() {
    let project = Project::workspace();
    let item = project.accepted(
        "**Own:** `src/big.rs`, `src/parts/` (the split files)\n\
         **Breaks down:** `./src/big.rs`, `src/parts/old.rs`",
    );
    assert_eq!(item.task.breaks_down, ["src/big.rs", "src/parts/old.rs"]);
}

#[test]
fn breaks_down_refuses_folders_ai_docs_unowned_and_empty_values() {
    let project = Project::workspace();
    let own = "**Own:** `src/big.rs`, `docs/adr/` (new ADRs)";
    let folder = "crates/horch-core/src/skill_graph";
    for (value, part) in [
        ("", "Breaks down"),
        ("src/big.rs", "Breaks down"),
        ("`src/big.rs` (too long)", "no reason"),
        ("`docs/adr/`", "is a folder"),
        (&format!("`{folder}`"), "is a folder"),
        ("`ai_docs/x.md`", "outside git"),
        ("`src/other.rs`", "Own does not cover"),
        ("`src/big.rs.bak`", "Own does not cover"),
    ] {
        let fields = format!("{own}\n**Breaks down:** {value}");
        project.assert_refused(&fields, OWN_LINE + 1, &[part]);
    }
}

#[test]
fn worktree_takes_isolated_shared_or_a_group_name() {
    let project = Project::workspace();
    let longest = "a".repeat(40);
    let group = |name: &str| WorktreeOverride::Group(name.to_string());
    for (value, expected) in [
        ("isolated", WorktreeOverride::Isolated),
        ("`shared`", WorktreeOverride::Shared),
        ("split-2", group("split-2")),
        ("`9lives`", group("9lives")),
        (longest.as_str(), group(&longest)),
    ] {
        let item = project.accepted(&format!("**Own:** `src/a.rs`\n**Worktree:** {value}"));
        assert_eq!(item.worktree_override, Some(expected));
    }
}

#[test]
fn worktree_refuses_any_other_value() {
    let project = Project::workspace();
    let too_long = "a".repeat(41);
    for value in [
        "", "``", "Isolated", "-a", "a_b", "a b", "a/b", "é", &too_long,
    ] {
        project.assert_refused(
            &format!("**Own:** `src/a.rs`\n**Worktree:** {value}"),
            OWN_LINE + 1,
            &["Worktree", "isolated", "shared", "1 to 40"],
        );
    }
}

#[test]
fn worktree_none_is_a_value_for_a_report_only() {
    let project = Project::workspace();
    let (map, problems) = project.check(&ticket_with("yes", "report", "**Worktree:** none"));
    assert_eq!(problems, Vec::new());
    assert_eq!(
        map.items[0].worktree_override,
        Some(WorktreeOverride::NoWorktree)
    );
    project.assert_refused(
        "**Own:** `src/a.rs`\n**Worktree:** none",
        OWN_LINE + 1,
        &["Worktree is none", "Kind: report", "isolated"],
    );
}

fn assert_group_refused(problems: &[Problem], line: usize, why: &str) {
    let is_refused = problems.iter().any(|p| {
        p.line == line
            && p.problem.starts_with("Worktree names the group 'split'")
            && p.problem.contains(why)
    });
    assert!(is_refused, "{problems:?}");
}

#[test]
fn a_break_down_ticket_cannot_join_a_group() {
    let project = Project::workspace();
    let fields = |worktree: &str| {
        format!("**Own:** `src/a.rs`\n**Breaks down:** `src/a.rs`\n**Worktree:** {worktree}")
    };
    let (_, problems) = project.check(&ticket(&fields("split")));
    assert_group_refused(&problems, OWN_LINE + 2, "has a Breaks down field");
    project.accepted(&fields("isolated"));
}

#[test]
fn a_ticket_that_is_not_parallel_cannot_join_a_group() {
    let project = Project::workspace();
    let not_parallel = |worktree: &str| {
        ticket_with(
            "no",
            "feature",
            &format!("**Own:** `src/a.rs`\n**Worktree:** {worktree}"),
        )
    };
    let (_, problems) = project.check(&not_parallel("split"));
    assert_group_refused(&problems, OWN_LINE + 1, "says Parallel: no");
    assert_eq!(project.check(&not_parallel("shared")).1, Vec::new());
}

#[test]
fn a_report_omits_own_and_do_not_touch_needs_no_reason() {
    let project = Project::workspace();
    let report = ticket_with("yes", "report", "**Do not touch:** `crates/`, `ai_docs/`");
    let (map, problems) = project.check(&report);
    assert_eq!(problems, Vec::new());
    assert_eq!(map.items[0].task.own, Vec::<String>::new());
    assert_eq!(map.items[0].task.no_touch, ["crates/", "ai_docs/"]);
}

#[test]
fn queueing_a_map_refuses_a_bad_own_in_a_ticket_with_or_without_a_version() {
    let project = Project::workspace();
    let versioned = ticket("**Own:** `docs/adr/`");
    let unversioned = versioned.replace("<!-- horch-ticket: 1 -->\n", "");
    let malformed = unversioned.replace("`docs/adr/`", "docs/adr/");
    for (text, expected) in [
        (versioned, "01-a.md:6: Own names the folder 'docs/adr/'"),
        (unversioned, "01-a.md:5: Own names the folder 'docs/adr/'"),
        (malformed, "01-a.md:5: Own"),
    ] {
        let path = project.write_map(&text, "");
        let error = map::read(&path, project.root(), &project.selector).unwrap_err();
        assert!(format!("{error:#}").contains(expected), "{error:#}");
    }
}

fn leave(reason: &str) -> GodFileJudgement {
    GodFileJudgement::Leave {
        reason: reason.into(),
    }
}

fn break_down(keys: &[&str], reason: &str) -> GodFileJudgement {
    GodFileJudgement::BreakDown {
        by_keys: keys.iter().map(|k| k.to_string()).collect(),
        reason: reason.into(),
    }
}

#[test]
fn god_file_judgements_come_from_the_bullets_of_their_section() {
    let map = Project::workspace().judgements(
        "- `src/before.rs`: leave — outside the section\n\n\
         ## God files\n\n\
         Prose that names `src/prose.rs`: leave it for later.\n\
         - `src/a.rs`, `./src/b.rs`: break down (in 01, `02`) — 9 tasks: all wait - always\n\
         - src/c.rs: Break down -- 4 owners\n\
         - `src/d.rs` (2,813 lines): leave - 1 edge (in 12)\n\
         - `src/no-reason.rs`: leave —\n\
         - `src/undecided.rs`: leave it alone\n\
         - God file accepted: `src/old.rs` - known\n\
         God file accepted: src/older.rs - known\n\
         ```\n- `src/fenced.rs`: leave — an example\n## Other\n```\n\
         ### Later\n\
         - `justfile`: leave — small\n\n\
         ## Notes\n\n- `src/after.rs`: leave — outside the section\n",
    );
    let expected = BTreeMap::from([
        (
            "src/a.rs",
            break_down(&["01", "02"], "9 tasks: all wait - always"),
        ),
        (
            "src/b.rs",
            break_down(&["01", "02"], "9 tasks: all wait - always"),
        ),
        ("src/c.rs", break_down(&[], "4 owners")),
        ("src/d.rs", leave("1 edge (in 12)")),
        ("justfile", leave("small")),
    ]);
    let found: BTreeMap<&str, GodFileJudgement> = map
        .god_file_judgements
        .iter()
        .map(|(path, judgement)| (path.as_str(), judgement.clone()))
        .collect();
    assert_eq!(found, expected);
}

#[test]
fn worktree_group_judgements_come_from_the_bullets_of_their_section() {
    let map = Project::workspace().judgements(
        "## Worktree groups\n\n\
         *(Information only - 18 worktrees.)*\n\n\
         - group `split`: 07, 08 — same blocker: 01\n\
         - group docs: `05`, 06 -- docs - only\n\
         - group `no-reason`: 01, 02\n\
         - group `Bad Name`: 01 — x\n\
         - isolated (01, 02): run alone — first\n\
         - isolated (03): heavy build\n\
         - isolated for now\n\
         - the group stays small: 01 — prose\n\
         ~~~\n- group `fenced`: 01 — an example\n~~~\n",
    );
    let keys = |keys: &[&str]| keys.iter().map(|k| k.to_string()).collect::<Vec<_>>();
    let group = |k: &[&str], reason: &str| WorktreeGroupJudgement::Group {
        keys: keys(k),
        reason: reason.into(),
    };
    let isolated = |k: &[&str], reason: &str| WorktreeGroupJudgement::Isolated {
        keys: keys(k),
        reason: reason.into(),
    };
    let expected = BTreeMap::from([
        ("split".into(), group(&["07", "08"], "same blocker: 01")),
        ("docs".into(), group(&["05", "06"], "docs - only")),
        (
            "isolated (01, 02)".into(),
            isolated(&["01", "02"], "run alone — first"),
        ),
        ("isolated (03)".into(), isolated(&["03"], "heavy build")),
    ]);
    assert_eq!(map.worktree_group_judgements, expected);
}

fn queued_task(store: &mut Store, root: &Path, text: &str) -> Task {
    std::fs::write(root.join("01-a.md"), text).unwrap();
    let new_run = NewRun {
        slug: "r1".into(),
        ..Default::default()
    };
    store
        .immediate(|tx| {
            let run = runs::create(tx, root, &new_run)?;
            let mut new = NewTask::work("A", "01-a.md", "opus");
            new.ticket_snapshot = Some(text.into());
            new.own = vec!["src/a.rs".into()];
            tasks::add(tx, &run, &new, Actor::Orchestrator)
        })
        .unwrap()
}

fn stored_row(store: &Store, task: &Task) -> (String, Vec<String>) {
    let row = format!("{:?}", tasks::get(store.conn(), &task.task_id).unwrap());
    let mut files = store
        .conn()
        .prepare("SELECT mode || ' ' || path FROM task_files WHERE task_id = ?1 ORDER BY 1")
        .unwrap();
    let files = files
        .query_map([&task.task_id], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    (row, files)
}

#[test]
fn refresh_refuses_a_ticket_that_breaks_the_own_rules_and_keeps_the_task() {
    let project = Project::workspace();
    let good = ticket("**Own:** `src/a.rs`");
    let mut store = Store::open(&project.root().join("ledger.sqlite3")).unwrap();
    let task = queued_task(&mut store, project.root(), &good);
    let before = stored_row(&store, &task);
    let catalog = SkillCatalog::bundled().unwrap();
    for (fields, expected) in [
        ("**Own:** `docs/adr/`", "01-a.md:6: Own names the folder"),
        (
            "**Own:** `crates/horch-core/` (all)",
            "01-a.md:6: Own names",
        ),
        ("**Own:** `ai_docs/x.md`", "01-a.md:6: Own names"),
        ("**Own:** src/a.rs", "01-a.md:6: Own"),
        (
            "**Own:** `src/a.rs`\n**Breaks down:** `src/b.rs`",
            "01-a.md:7: Breaks down names",
        ),
        (
            "**Own:** `src/a.rs`\n**Worktree:** Bad Name",
            "01-a.md:7: Worktree",
        ),
    ] {
        std::fs::write(project.root().join("01-a.md"), ticket(fields)).unwrap();
        let error = store
            .immediate(|tx| tasks::refresh(tx, &task, &catalog))
            .unwrap_err();
        let error = format!("{error:#}");
        assert_eq!(error.matches("01-a.md:").count(), 1, "{error}");
        assert!(error.contains(expected), "{error}");
        assert_eq!(stored_row(&store, &task), before, "{fields}");
    }
    let reasoned = ticket("**Own:** `docs/adr/` (new ADRs)");
    std::fs::write(project.root().join("01-a.md"), reasoned).unwrap();
    store
        .immediate(|tx| tasks::refresh(tx, &task, &catalog))
        .unwrap();
    assert_eq!(stored_row(&store, &task).1, ["own docs/adr/"]);
}
