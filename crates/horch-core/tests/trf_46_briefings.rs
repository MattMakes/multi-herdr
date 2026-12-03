use horch_core::compaction::policy::RowState;
use horch_core::execution::SessionMode;
use horch_core::prompts;
use horch_core::roster::Roster;

fn roster() -> Roster {
    Roster::builtin().expect("built-in roster parses")
}

fn orchestrators(r: &Roster) -> Vec<(String, String)> {
    ["orchestrator", "orchestrator-codex"]
        .into_iter()
        .map(|name| {
            let t = r.require(name).unwrap();
            let p = prompts::agent_prompt(r, t, "orchestrator").unwrap();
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
