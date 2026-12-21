use horch_core::compaction::policy::RowState;
use horch_core::execution::SessionMode;
use horch_core::prompts::{self, PromptContext};
use horch_core::roster::Roster;

fn roster() -> Roster {
    Roster::builtin().expect("built-in roster parses")
}

fn orchestrators(r: &Roster) -> Vec<(String, String)> {
    orchestrators_with(r, false)
}

fn orchestrators_with(r: &Roster, auto_merge: bool) -> Vec<(String, String)> {
    let context = PromptContext {
        auto_merge,
        ..PromptContext::default()
    };
    ["orchestrator", "orchestrator-codex"]
        .into_iter()
        .map(|name| {
            let t = r.require(name).unwrap();
            let p = prompts::agent_prompt_with_context(r, t, "orchestrator", &context).unwrap();
            (name.to_string(), p)
        })
        .collect()
}

fn workers(r: &Roster) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for name in ["sonnet", "opus", "codex-sol", "codex-terra", "smoke"] {
        let t = r.require(name).unwrap();
        for (label, task, session) in [
            ("task", "Run horch ledger claim.", SessionMode::Fresh(None)),
            ("idle", "", SessionMode::Fresh(None)),
            (
                "resume",
                "Run horch ledger claim.",
                SessionMode::Resume("s-1".parse().unwrap()),
            ),
        ] {
            let p = prompts::worker_prompt(r, t, "w-1", task, &session).unwrap();
            out.push((format!("{name}-{label}"), p));
        }
    }
    out
}

fn repo_file(rel: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn push_phrases(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for line in text.lines() {
        for phrase in ["horch assign", "Read and follow", "with the task text"] {
            if line.contains(phrase) {
                found.push(format!("{phrase:?} in: {line}"));
            }
        }
        let mut rest = line;
        while let Some(at) = rest.find("horch spawn") {
            let after = &rest[at + "horch spawn".len()..];
            let cmd = after.split('`').next().unwrap_or("");
            if cmd.contains('"') || cmd.contains('\'') {
                found.push(format!("a task-text spawn in: {line}"));
            }
            rest = after;
        }
    }
    found
}

#[test]
fn trf_46_briefings_contain_no_push_dispatch() {
    let r = roster();
    let mut texts = orchestrators(&r);
    texts.extend(workers(&r));
    texts.push((
        "skills/orchestrate/SKILL.md".into(),
        repo_file("skills/orchestrate/SKILL.md"),
    ));
    for (name, text) in &texts {
        let found = push_phrases(text);
        assert!(found.is_empty(), "{name}:\n{}", found.join("\n"));
    }
}

#[test]
fn trf_46_the_push_check_finds_each_push_phrase() {
    for line in [
        "  horch assign sonnet-1 \"do it\"",
        "Spawn it with \"Read and follow <path> exactly.\"",
        "Spawn it with the task text \"x\"",
        "run `horch spawn opus \"fix it\"` now",
        "run horch spawn opus-creative 'seat A'",
    ] {
        assert!(!push_phrases(line).is_empty(), "{line}");
    }
    for line in [
        "Run next: horch spawn opus --run solo-fix-a-typo",
        "`horch spawn <persona>`. Then \"end your turn\".",
    ] {
        assert!(push_phrases(line).is_empty(), "{line}");
    }
}

#[test]
fn trf_46_every_context_state_has_an_instruction() {
    let r = roster();
    let ids: Vec<&str> = RowState::ALL
        .iter()
        .filter_map(|s| s.instruction_id())
        .collect();
    assert_eq!(
        ids.len(),
        RowState::ALL.len() - 1,
        "every state but ok has an id"
    );
    assert!(ids.contains(&"ctx-handoff"));
    for (name, text) in orchestrators(&r).into_iter().chain(workers(&r)) {
        let named = instructed_ids(&text);
        for id in &ids {
            assert!(named.contains(id), "{name} has no instruction for {id}");
        }
    }
}

fn instructed_ids(text: &str) -> Vec<&str> {
    text.lines()
        .filter_map(|l| {
            l.trim_start()
                .strip_prefix("- ctx-")
                .map(|_| l.trim_start())
        })
        .filter_map(|l| l[2..].split_once(':'))
        .flat_map(|(ids, _)| ids.split(", ").map(str::trim))
        .collect()
}

#[test]
fn the_orchestrator_texts_describe_the_heartbeat_and_the_absent_operator() {
    let mut texts = orchestrators(&roster());
    texts.push((
        "skills/orchestrate/SKILL.md".into(),
        repo_file("skills/orchestrate/SKILL.md"),
    ));
    for (name, text) in &texts {
        for want in [
            "heartbeat each 10 minutes",
            "horch peek",
            "horch ledger steps",
            "When the operator is absent",
            "a product direction with no recommendation",
            "End each turn with the counts: done, running, queued, not started.",
        ] {
            assert!(text.contains(want), "{name} does not say {want:?}");
        }
    }
}

fn section<'a>(text: &'a str, heading: &str) -> &'a str {
    let start = text
        .find(&format!("== {heading} ==\n"))
        .unwrap_or_else(|| panic!("no section {heading:?}"));
    let body = &text[start..];
    body[2..].find("\n== ").map_or(body, |end| &body[..end + 2])
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

const OPERATOR_MERGES: [(&str, &str); 2] = [
    (
        "When the operator is absent",
        "1. Open the run PR. You still do not merge it.\n",
    ),
    (
        "Close the run",
        "2. The operator merges the run PR. You do not merge it.\n",
    ),
];

#[test]
fn by_default_the_operator_merges_the_run_pr() {
    for (name, text) in orchestrators_with(&roster(), false) {
        for (heading, line) in OPERATOR_MERGES {
            assert!(section(&text, heading).contains(line), "{name}: {heading}");
        }
        assert!(!text.contains("horch ledger run merge"), "{name}");
    }
}

#[test]
fn with_auto_merge_the_orchestrator_may_merge_after_a_green_gate() {
    for (name, text) in orchestrators_with(&roster(), true) {
        for (heading, line) in OPERATOR_MERGES {
            let steps = section(&text, heading);
            assert!(!steps.contains(line), "{name}: {heading}");
            assert!(
                one_line(steps).contains(
                    "WARNING: a merge to main with a CHANGELOG.md line publishes a release."
                ),
                "{name}: {heading}"
            );
        }
        let close = one_line(section(&text, "Close the run"));
        let order = [
            "the run is settled",
            "horch ledger run gate passes on the PR tip",
            "you may run horch ledger run merge",
            "It checks 6 conditions",
            "After the merge, run horch ledger run close.",
        ]
        .map(|step| {
            close
                .find(step)
                .unwrap_or_else(|| panic!("{name}: {step:?}"))
        });
        assert!(order.is_sorted(), "{name}: {close}");
    }
}

#[test]
fn every_base_briefing_puts_long_content_in_a_file() {
    let r = roster();
    let workers = workers(&r);
    for (name, text) in orchestrators(&r).iter().chain(&workers) {
        let style = one_line(section(text, "Message style: Simplified Technical English"));
        for want in [
            "Put content longer than 1 line in a file",
            "under ai_docs/plans/<slug>/ in the main checkout, or commit it when git tracks it",
            "The message names the path.",
        ] {
            assert!(style.contains(want), "{name} does not say {want:?}");
        }
    }
    for (name, text) in &workers {
        assert!(
            one_line(text).contains("horch ledger done \"<summary>\" --output <path>"),
            "{name}"
        );
    }
}

#[test]
fn the_orchestrator_records_every_operator_decision() {
    for (name, text) in orchestrators(&roster()) {
        let decisions = one_line(section(&text, "Decisions and verification"));
        for want in [
            "ai_docs/plans/<run-slug>/decisions.md",
            "Record every operator decision",
            "its reason, the date",
            "also when the operator is present",
        ] {
            assert!(decisions.contains(want), "{name} does not say {want:?}");
        }
    }
}

#[test]
fn the_orchestrator_leaves_startable_tasks_to_horch() {
    for (name, text) in orchestrators(&roster()) {
        let text = one_line(&text);
        for want in [
            "Do not spawn for a task that can start.",
            "questions, failures, fallbacks, run controls and operator decisions",
            "horch ledger auto-spawn pause --reason",
            "horch ledger auto-spawn resume",
            "horch ledger auto-spawn status",
            "While automatic spawning is paused, run horch ledger plan-workers",
        ] {
            assert!(text.contains(want), "{name} does not say {want:?}");
        }
        for routine in [
            "Spawn every worker that plan-workers names at once",
            "run the spawn line it prints",
            "Run the horch spawn line that horch ledger task prints. ",
        ] {
            assert!(!text.contains(routine), "{name} still says {routine:?}");
        }
    }
}
