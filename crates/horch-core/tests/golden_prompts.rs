use std::path::{Path, PathBuf};

use horch_core::execution::SessionMode;
use horch_core::prompts;
use horch_core::roster::{Roster, Teammate};

fn golden_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(format!("{name}.txt"))
}

fn golden(name: &str) -> String {
    let path = golden_path(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()))
}

fn roster() -> Roster {
    Roster::builtin().expect("built-in roster parses")
}

fn blessing() -> bool {
    std::env::var("HORCH_BLESS").ok().as_deref() == Some("1")
}

fn values_that_a_golden_names(r: &Roster) -> [(&'static str, String); 3] {
    [
        ("{host}", horch_core::project_notes::host_line(None)),
        ("{roster}", r.roster_lines()),
        (
            "{idea_writers}",
            format!(
                "{}\n{}",
                r.runs_on("spec-writer"),
                r.runs_on("ticket-writer")
            ),
        ),
    ]
}

fn assert_matches_golden(r: &Roster, name: &str, got: &str) {
    let values = values_that_a_golden_names(r);
    if blessing() {
        let text = values.iter().fold(got.to_string(), |text, (token, value)| {
            text.replace(value, token)
        });
        std::fs::write(golden_path(name), text).unwrap();
        return;
    }
    let want = values.iter().fold(golden(name), |text, (token, value)| {
        text.replace(token, value)
    });
    for (n, (want, got)) in want.lines().zip(got.lines()).enumerate() {
        assert_eq!(
            want,
            got,
            "{name} differs from its golden at line {}",
            n + 1
        );
    }
    assert_eq!(want, got, "{name} and its golden differ in length");
}

#[test]
fn every_worker_briefing_matches_its_golden() {
    let r = roster();
    for name in ["sonnet", "opus", "codex-sol", "codex-terra", "smoke"] {
        let t = r.require(name).unwrap();
        for (label, task, session) in [
            (
                "task",
                "Investigate the failing test in auth.go",
                SessionMode::Fresh(None),
            ),
            ("idle", "", SessionMode::Fresh(None)),
            (
                "resume",
                "Continue where you left off",
                SessionMode::Resume("s-1".parse().unwrap()),
            ),
        ] {
            let got = crate::common::worker_prompt(&r, t, "r-1", task, &session).unwrap();
            assert_matches_golden(&r, &format!("worker-{name}-{label}"), &got);
        }
    }
}

fn writes_with_no_edit_tool(teammate: &Teammate) -> bool {
    let denies = |tool: &str| teammate.disallowed_tools.iter().any(|name| name == tool);
    denies("Edit") && !denies("Write")
}

fn unwrapped_worker_brief(r: &Roster, teammate: &Teammate) -> String {
    let session = SessionMode::Fresh(None);
    let brief = crate::common::worker_prompt(r, teammate, "r-1", "a task", &session).unwrap();
    brief.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn a_teammate_with_no_edit_tool_is_told_to_change_its_file_with_write() {
    let r = roster();
    let told = "When your role has no Edit tool, write your own file again with the Write tool.";
    let writers: Vec<&Teammate> = r
        .names()
        .into_iter()
        .map(|name| r.require(name).unwrap())
        .filter(|teammate| writes_with_no_edit_tool(teammate))
        .collect();
    assert!(!writers.is_empty());
    for teammate in writers {
        let brief = unwrapped_worker_brief(&r, teammate);
        assert!(brief.contains(told), "{}", teammate.name);
        assert!(
            brief.contains("Run git commit as its own command."),
            "{}",
            teammate.name
        );
    }
}

#[test]
fn the_orchestration_recipe_briefings_match_their_goldens() {
    let r = roster();
    for (name, role) in [
        ("orchestration-orchestrator", "orchestrator"),
        ("orchestration-worker", "sonnet-1"),
    ] {
        let got = prompts::agent_prompt(&r, r.require(name).unwrap(), role).unwrap();
        assert_matches_golden(&r, name, &got);
    }
}

#[test]
fn mut_79_the_orchestrator_briefing_matches_its_golden() {
    let r = roster();
    let got =
        prompts::agent_prompt(&r, r.require("orchestrator").unwrap(), "orchestrator").unwrap();
    assert_matches_golden(&r, "fleet-orchestrator", &got);
}

#[test]
fn bal_07_the_codex_orchestrator_may_run_quota_and_route() {
    let rules: Vec<String> = roster()
        .orchestrator_exec_rules()
        .iter()
        .map(|x| x.pattern.clone())
        .collect();
    assert!(rules.iter().any(|p| p.contains("\"quota\"")), "{rules:?}");
    assert!(rules.iter().any(|p| p.contains("\"route\"")), "{rules:?}");
}

#[test]
fn execpolicy_blocks_are_unchanged() {
    const SKILLS_READ: &str = "read a catalog skill that the bundle does not hold";
    const SKILLS_SEARCH: &str = "find the skills and teammates that match a task text";
    const SKILLS_PATH: &str = "print a stable path to a bundled skill or its script";
    const CONTEXT: &str = "report the context size of the fleet's sessions";
    let r = roster();
    let ledger: Vec<(String, &str)> = r
        .exec_rules()
        .iter()
        .filter(|rule| rule.pattern.starts_with("\"horch\", \"ledger\""))
        .map(|rule| (rule.pattern.clone(), rule.decision.as_str()))
        .collect();
    let want: Vec<(String, &str)> = [
        ("claim", "allow"),
        ("worktree", "allow"),
        ("progress", "allow"),
        ("step", "allow"),
        ("status", "allow"),
        ("show", "allow"),
        ("steps", "allow"),
        ("debug", "allow"),
        ("pr-note", "allow"),
        ("finish", "allow"),
        ("done", "allow"),
        ("handoff", "allow"),
        ("add", "forbidden"),
        ("add-map", "forbidden"),
        ("reopen", "forbidden"),
    ]
    .into_iter()
    .map(|(sub, decision)| (format!("\"horch\", \"ledger\", \"{sub}\""), decision))
    .collect();
    assert_eq!(ledger, want);
    for rule in r.exec_rules() {
        if rule.pattern.starts_with("\"horch\", \"ledger\"") {
            continue;
        }
        if rule.justification == SKILLS_READ {
            assert_eq!(
                prompts::codex_rule_block(rule),
                "prefix_rule(\n    pattern = [\"horch\", \"skills\", \"read\"],\n    \
                 decision = \"allow\",\n    justification = \"herdr-fleet: {SKILLS_READ}\",\n)\n"
                    .replace("{SKILLS_READ}", SKILLS_READ)
            );
            continue;
        }
        if rule.justification == SKILLS_SEARCH {
            assert_eq!(
                prompts::codex_rule_block(rule),
                "prefix_rule(\n    pattern = [\"horch\", \"skills\", \"search\"],\n    \
                 decision = \"allow\",\n    justification = \"herdr-fleet: {SKILLS_SEARCH}\",\n)\n"
                    .replace("{SKILLS_SEARCH}", SKILLS_SEARCH)
            );
            continue;
        }
        if rule.justification == SKILLS_PATH {
            assert_eq!(
                prompts::codex_rule_block(rule),
                "prefix_rule(\n    pattern = [\"horch\", \"skills\", \"path\"],\n    \
                 decision = \"allow\",\n    justification = \"herdr-fleet: {SKILLS_PATH}\",\n)\n"
                    .replace("{SKILLS_PATH}", SKILLS_PATH)
            );
            continue;
        }
        if rule.justification == CONTEXT {
            assert_eq!(
                prompts::codex_rule_block(rule),
                "prefix_rule(\n    pattern = [\"horch\", \"context\"],\n    \
                 decision = \"allow\",\n    justification = \"herdr-fleet: {CONTEXT}\",\n)\n"
                    .replace("{CONTEXT}", CONTEXT)
            );
            continue;
        }
        let name = format!("execpolicy-{}", rule.justification.replace(' ', "-"));
        assert_eq!(
            prompts::codex_rule_block(rule),
            golden(&name),
            "{name} drifted"
        );
    }
    assert_eq!(r.exec_rules().len(), 7 + want.len());
}

#[test]
fn the_codex_orchestrator_differs_from_the_claude_one_only_in_its_tier_block() {
    let r = roster();
    let claude =
        prompts::agent_prompt(&r, r.require("orchestrator").unwrap(), "orchestrator").unwrap();
    let codex = prompts::agent_prompt(&r, r.require("orchestrator-codex").unwrap(), "orchestrator")
        .unwrap();

    assert!(codex.contains("on Codex Sol or Opus at best"), "{codex}");
    assert!(claude.contains("on Opus or Codex Sol at best"), "{claude}");
    assert!(
        codex.contains("hand the execution to\ncodex-sol."),
        "{codex}"
    );
    assert!(
        !codex.contains('{'),
        "unsubstituted placeholder in:\n{codex}"
    );
    assert!(
        codex.contains("codex-terra"),
        "the roster must reach it: {codex}"
    );

    let strip = |text: &str| {
        let start = text
            .find("== You are the fleet's only orchestrator ==")
            .expect("a tier block");
        let end = text
            .find("== Worker lifecycle ==")
            .expect("the lifecycle section");
        format!("{}{}", &text[..start], &text[end..])
    };
    assert_eq!(strip(&claude), strip(&codex));
}

fn orchestrator_briefings() -> Vec<(&'static str, String)> {
    let r = roster();
    ["orchestrator", "orchestrator-codex"]
        .into_iter()
        .map(|name| {
            let t = r.require(name).unwrap();
            (name, prompts::agent_prompt(&r, t, "orchestrator").unwrap())
        })
        .collect()
}

fn worker_briefing(name: &str, role: &str) -> String {
    let r = roster();
    let t = r.require(name).unwrap();
    crate::common::worker_prompt(&r, t, role, "Do the task", &SessionMode::Fresh(None)).unwrap()
}

#[test]
fn ctx_09_the_codex_orchestrator_may_run_context_and_compact() {
    let rules: Vec<String> = roster()
        .orchestrator_exec_rules()
        .iter()
        .map(|x| x.pattern.clone())
        .collect();
    assert!(
        rules.iter().any(|p| p == "\"horch\", \"context\""),
        "{rules:?}"
    );
    assert!(
        rules.iter().any(|p| p == "\"horch\", \"compact\""),
        "{rules:?}"
    );
}

#[test]
fn ctx_11_briefing_prefixes_start_the_rendered_messages() {
    let r = roster();
    let path = "ai_docs/handoffs/sonnet-1-whats-next.md";
    let vars = std::collections::BTreeMap::from([
        ("role", "sonnet-1"),
        ("tokens", "311225"),
        ("threshold", "300000"),
        ("handoff", path),
        ("pre", "311225"),
        ("post", "20000"),
        ("step", "send"),
        ("reason", "pane closed"),
        ("log", "ai_docs/x.log"),
    ]);
    let msg = |key: &str| prompts::context_message(&r, key, &vars).unwrap();
    let ready = format!("[sonnet-1] NOTE: COMPACT-READY {path}");

    assert!(msg("request").starts_with("NOTE: Your context is"));
    assert!(msg("warning").starts_with("NOTE: Context warning"));
    assert!(msg("warning-orchestrator").starts_with("NOTE: Context warning"));
    assert!(msg("request").contains(&ready));
    assert!(msg("warning").contains(&ready));
    assert!(msg("reported").starts_with("[horch] NOTE:"));
    assert!(msg("failed").starts_with("[horch] BLOCKED:"));

    let worker = worker_briefing("sonnet", "sonnet-1");
    for prefix in [
        "NOTE: Your context is",
        "NOTE: Context warning",
        "NOTE: COMPACT-READY",
    ] {
        assert!(worker.contains(prefix), "worker briefing lacks {prefix}");
    }
    for (name, p) in orchestrator_briefings() {
        for prefix in ["[horch] NOTE:", "[horch] BLOCKED:"] {
            assert!(p.contains(prefix), "{name} briefing lacks {prefix}");
        }
    }
}

#[test]
fn ctx_12_handoff_skill_names_the_role_path() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills/handoff/SKILL.md");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert!(text.contains("`$HORCH_HANDOFF`"));
    assert!(text.contains("<state root>/handoffs/<workspace>/<role>-whats-next.md"));
    assert!(!text.contains("ai_docs/handoffs"));
}

#[test]
fn ctx_19_a_worker_with_no_golden_has_one_keep_list_block() {
    let block = "== Compact instructions ==";
    for name in ["opencode-pickle", "pi", "prime", "antigravity"] {
        let p = worker_briefing(name, "w-1");
        assert_eq!(p.matches(block).count(), 1, "{name}");
    }
}

#[test]
fn codex_capability_descriptions_are_sanctioned() {
    let r = roster();
    for (name, purpose) in [
        ("codex-sol", "Complex code."),
        ("codex-terra", "Precise code."),
        ("codex-luna", "Mechanical code."),
        ("codex-reviewer", "Codex reviewer: cross-vendor review."),
        ("codex-swift-reviewer", "Swift review."),
        ("codex-network", "Network work."),
        ("orchestrator-codex", "Fleet orchestrator."),
        ("astra-creative", "Creative council."),
        ("visual-prototyper", "Visual prototypes."),
    ] {
        assert_eq!(r.require(name).unwrap().brief_description,
            format!("{purpose} fleet_write: project/.git writes + network; other paths sandboxed. plan: read-only."));
    }
}

#[test]
fn the_report_worker_briefing_matches_its_golden() {
    let r = roster();
    let t = r.require("intake-writer").unwrap();
    let got = prompts::worker_prompt_with_context(
        &r,
        t,
        "intake-writer-1",
        "Read brief ~/.local/state/skill-intake/clean/x/brief.md",
        &SessionMode::Fresh(None),
        &prompts::PromptContext {
            host: "test-host",
            ..prompts::PromptContext::default()
        },
    )
    .unwrap();
    assert_matches_golden(&r, "worker-intake-writer-task", &got);
}

const BROKER_BLOCK: &str = "\
== Git in this pane ==
This pane has a sandbox, and .git is read-only in it. Each git command that
writes fails: add, commit, rebase, merge, switch, branch, stash, worktree.
git status, git diff and git log work. The rules here replace the text above
about git writes and worktrees.
- Commit: horch ledger commit -m \"<message>\" -- <paths>. Each path is
  relative to the root of your worktree. No git hook runs.
- Worktrees: only horch ledger worktree new and horch ledger worktree drop.
  horch ledger worktree scratch and horch worktree new do not work.
- horch ledger worktree new prints the path. It is outside the project, in a
  worktree folder that this pane can write. If the claim gives you a
  worktree of an earlier attempt, also run horch ledger worktree new <name>:
  it moves that worktree into the folder. Work in the path that it prints.
- Land: only horch ledger finish. It rebases your branch, runs your check,
  lands the branch and removes the worktree.
- If finish stops with a conflict, edit the files that it lists and remove the
  conflict markers. Then run: horch ledger rebase-continue -- <paths>
  To go back, run: horch ledger rebase-abort
  Make no commit while the rebase is stopped. After it is complete, run
  horch ledger finish again.

";

#[test]
fn a_worker_with_a_broker_gets_1_block_and_no_other_change() {
    let plain = worker_briefing("sonnet", "sonnet-1");
    let marker = "== Context compaction ==\n";

    let got = prompts::with_broker_block(&plain);

    assert!(!plain.contains("horch ledger commit"));
    assert_eq!(plain.matches(marker).count(), 1);
    let expected = plain.replace(marker, &format!("{BROKER_BLOCK}{marker}"));
    assert_eq!(got, expected);
}

#[test]
fn a_briefing_without_the_compaction_part_gets_the_broker_block_at_its_end() {
    let got = prompts::with_broker_block("Do the task.\n");

    assert_eq!(
        got,
        format!("Do the task.\n\n{}\n", BROKER_BLOCK.trim_end())
    );
}

#[test]
fn a_pane_without_a_ledger_task_is_told_that_git_is_read_only_and_to_commit_nothing() {
    let got = prompts::with_read_only_git_block("Do the task.\n");

    let block = "\
== Git in this pane ==
This pane has a sandbox, and .git is read-only in it. Each git command that
writes fails: add, commit, rebase, merge, switch, branch, stash, worktree.
git status, git diff and git log work. This pane has no ledger task, so horch
makes no worktree and no commit for it. The rules here replace the text above
about git writes and worktrees.
- Leave the changed files in place. Name them in the summary of horch done.
";
    assert_eq!(got, format!("Do the task.\n\n{block}"));
}

#[test]
fn the_operator_and_the_retro_read_the_same_run_board() {
    let skill = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills/retro/SKILL.md"),
    )
    .unwrap();
    for cited in [
        "horch ledger facts --run <slug> --json",
        "Board: <base_url>?view=runs&run=<slug>&mode=triage&board=verdict",
        "Evidence, ledger: <task ids, events, review findings>, <Run Board URL>",
        "`dive=task:T-<n>`",
        "`fallback: board unavailable`",
    ] {
        assert!(
            skill.contains(cited),
            "the retro skill must cite the run board the operator reads: {cited}"
        );
    }
    assert!(
        !skill.contains("horch ledger show T-<n> --run <slug>"),
        "the retro skill reads the board, not ad-hoc ledger calls"
    );
}

#[test]
fn the_codex_orchestrator_may_run_teammates_search_and_a_worker_may_not() {
    const JUSTIFICATION: &str = "rank the teammates that can take a ticket";
    let r = roster();
    let rendered: Vec<String> = r
        .orchestrator_exec_rules()
        .iter()
        .filter(|rule| rule.pattern.contains("\"teammates\""))
        .map(prompts::codex_rule_block)
        .collect();
    assert_eq!(
        rendered,
        [format!(
            "prefix_rule(\n    pattern = [\"horch\", \"teammates\", \"search\"],\n    \
             decision = \"allow\",\n    justification = \"herdr-fleet: {JUSTIFICATION}\",\n)\n"
        )]
    );
    assert!(
        !r.exec_rules()
            .iter()
            .any(|rule| rule.pattern.contains("\"teammates\"")),
        "a worker gets no teammates rule"
    );
}

const AUTO_MERGE_ORCHESTRATOR: &[(&str, &str, &str)] = &[
    (
        "an operator who started the fleet with --auto-merge does not have to be present to merge",
        "1. Open the run PR. You still do not merge it.\n",
        r###"1. Open the run PR. The operator turned auto-merge on, so you may merge it as
   step 2 of "Close the run" says. WARNING: a merge to main with a
   CHANGELOG.md line publishes a release.
"###,
    ),
    (
        "horch checks the 6 merge conditions, so the orchestrator never judges them",
        "2. The operator merges the run PR. You do not merge it.\n",
        r###"2. The operator turned auto-merge on for this fleet. WARNING: a merge to main
   with a CHANGELOG.md line publishes a release. When the run is settled and
   horch ledger run gate passes on the PR tip, you may run
   horch ledger run merge. It checks 6 conditions and merges the run PR only
   when all 6 hold. When it names a condition that fails, fix the cause and
   run it again. Never merge the PR in another way. After the merge, run
   horch ledger run close. When horch ledger run merge says that auto-merge is
   off for the run, the operator merges the run PR.
"###,
    ),
];

fn with_auto_merge_steps(mut briefing: String) -> String {
    for (reason, old, new) in AUTO_MERGE_ORCHESTRATOR {
        assert_eq!(briefing.matches(old).count(), 1, "{reason}: {old}");
        briefing = briefing.replace(old, new);
    }
    briefing
}

#[test]
fn an_auto_merge_orchestrator_briefing_changes_only_the_2_merge_steps() {
    let r = roster();
    let auto_merge = prompts::PromptContext {
        auto_merge: true,
        ..prompts::PromptContext::default()
    };
    for (name, default) in orchestrator_briefings() {
        let t = r.require(name).unwrap();
        assert_eq!(
            with_auto_merge_steps(default),
            prompts::agent_prompt_with_context(&r, t, "orchestrator", &auto_merge).unwrap(),
            "{name}"
        );
    }
}
