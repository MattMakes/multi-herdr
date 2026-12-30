use std::collections::BTreeMap;

use anyhow::{bail, ensure, Context, Result};

use crate::execution::SessionMode;
use crate::roster::{Base, ExecRule, Roster, Teammate};

pub fn render(template: &str, vars: &BTreeMap<&str, &str>) -> Result<String> {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let close = match after.find('}') {
            Some(c) => c,
            None => bail!("unterminated '{{' in template"),
        };
        let name = &after[..close];
        match vars.get(name) {
            Some(value) => out.push_str(value),
            None => bail!(
                "unknown placeholder '{{{name}}}' (known: {})",
                vars.keys().cloned().collect::<Vec<_>>().join(", ")
            ),
        }
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

pub const HANDOFF_ENV_TEXT: &str = "$HORCH_HANDOFF";

pub struct PromptContext<'a> {
    pub project_facts: &'a str,
    pub host: &'a str,
    pub handoff: &'a str,
    pub auto_merge: bool,
}

impl Default for PromptContext<'_> {
    fn default() -> Self {
        Self {
            project_facts: "(No project facts recorded.)",
            host: "",
            handoff: HANDOFF_ENV_TEXT,
            auto_merge: false,
        }
    }
}

pub fn worker_prompt_with_context(
    roster: &Roster,
    teammate: &Teammate,
    role: &str,
    task: &str,
    session: &SessionMode,
    context: &PromptContext,
) -> Result<String> {
    let base_name = match &teammate.base {
        Some(b) => b.as_str(),
        None => return agent_prompt_with_context(roster, teammate, role, context),
    };
    let base = roster.require_base(base_name)?;

    let closing = closing_template(base, session, task);
    let closing = render(closing, &BTreeMap::from([("role", role), ("task", task)]))?;

    let mut vars = BTreeMap::from([
        ("role", role),
        ("project_facts", context.project_facts),
        ("host", context.host),
        ("handoff", context.handoff),
        ("persona", teammate.persona.as_str()),
        ("task_briefing", closing.as_str()),
    ]);
    let roster_lines = roster.roster_lines();
    vars.insert("roster", roster_lines.as_str());
    let writers = idea_writers(roster);
    vars.insert("idea_writers", writers.as_str());
    vars.extend(merge_steps(context.auto_merge));

    let mut out = render(&base.body, &vars)?;

    append_teammate_blocks(&mut out, teammate, (base_name, base), &vars)?;
    Ok(out)
}

pub fn with_language_rules(brief: String, rules: Option<&str>) -> String {
    match rules {
        Some(text) if !text.is_empty() => format!("{brief}\n\n{text}"),
        _ => brief,
    }
}

fn append_teammate_blocks(
    out: &mut String,
    teammate: &Teammate,
    (base_name, base): (&str, &Base),
    vars: &BTreeMap<&str, &str>,
) -> Result<()> {
    let name = &teammate.name;
    if !teammate.skills.is_empty() {
        let joined = teammate.skills.join(", ");
        let mut skill_vars = vars.clone();
        skill_vars.insert("skills", joined.as_str());
        let missing = format!(
            "teammate '{name}' declares skills but base '{base_name}' has no \
             skills_instruction to render them into"
        );
        append_required_block(out, &base.skills_instruction, &skill_vars, missing)?;
    }

    if teammate.trains_on_input {
        let missing = format!(
            "teammate '{name}' sets trains_on_input but base '{base_name}' has no \
             trains_on_input block to render it into"
        );
        append_required_block(out, &base.trains_on_input, vars, missing)?;
    }

    if let Some(first) = &teammate.first_instruction {
        out.push_str("\n\n");
        out.push_str(&render(first, vars)?);
    }
    Ok(())
}

const BROKER_BLOCK: &str = r#"== Git in this pane ==
This pane has a sandbox, and .git is read-only in it. Each git command that
writes fails: add, commit, rebase, merge, switch, branch, stash, worktree.
git status, git diff and git log work. The rules here replace the text above
about git writes and worktrees.
- Commit: horch ledger commit -m "<message>" -- <paths>. Each path is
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
  horch ledger finish again."#;

const READ_ONLY_GIT_BLOCK: &str = r#"== Git in this pane ==
This pane has a sandbox, and .git is read-only in it. Each git command that
writes fails: add, commit, rebase, merge, switch, branch, stash, worktree.
git status, git diff and git log work. This pane has no ledger task, so horch
makes no worktree and no commit for it. The rules here replace the text above
about git writes and worktrees.
- Leave the changed files in place. Name them in the summary of horch done."#;

const BEFORE_GIT_BLOCK: &str = "\n== Context compaction ==\n";

pub fn with_broker_block(prompt: &str) -> String {
    with_git_block(prompt, BROKER_BLOCK)
}

pub fn with_read_only_git_block(prompt: &str) -> String {
    with_git_block(prompt, READ_ONLY_GIT_BLOCK)
}

fn with_git_block(prompt: &str, block: &str) -> String {
    match prompt.split_once(BEFORE_GIT_BLOCK) {
        Some((head, tail)) => format!("{head}\n{block}\n{BEFORE_GIT_BLOCK}{tail}"),
        None => format!("{}\n\n{block}\n", prompt.trim_end()),
    }
}

fn closing_template<'a>(base: &'a Base, session: &SessionMode, task: &str) -> &'a str {
    if session.is_resume() {
        &base.task_resume
    } else if !task.is_empty() {
        &base.task_fresh
    } else {
        &base.task_idle
    }
}

fn append_required_block(
    out: &mut String,
    block: &str,
    vars: &BTreeMap<&str, &str>,
    missing: String,
) -> Result<()> {
    ensure!(!block.trim().is_empty(), missing);
    out.push_str("\n\n");
    out.push_str(&render(block, vars)?);
    Ok(())
}

pub fn agent_prompt(roster: &Roster, teammate: &Teammate, role: &str) -> Result<String> {
    agent_prompt_with_context(roster, teammate, role, &PromptContext::default())
}

pub fn agent_prompt_with_context(
    roster: &Roster,
    teammate: &Teammate,
    role: &str,
    context: &PromptContext,
) -> Result<String> {
    let roster_lines = roster.roster_lines();
    let writers = idea_writers(roster);
    let mut vars = BTreeMap::from([
        ("role", role),
        ("roster", roster_lines.as_str()),
        ("idea_writers", writers.as_str()),
    ]);
    vars.extend(merge_steps(context.auto_merge));
    let Some(base_name) = teammate.base.as_deref() else {
        return render(&teammate.persona, &vars);
    };
    let base = roster.require_base(base_name)?;
    vars.insert("persona", teammate.persona.as_str());
    render(&base.body, &vars)
}

fn merge_steps(auto_merge: bool) -> [(&'static str, &'static str); 2] {
    if auto_merge {
        [
            ("absent_merge", AUTO_MERGE_WHEN_ABSENT),
            ("close_merge", AUTO_MERGE_AT_CLOSE),
        ]
    } else {
        [
            (
                "absent_merge",
                "Open the run PR. You still do not merge it.",
            ),
            (
                "close_merge",
                "The operator merges the run PR. You do not merge it.",
            ),
        ]
    }
}

const AUTO_MERGE_WHEN_ABSENT: &str = r#"Open the run PR. The operator turned auto-merge on, so you may merge it as
   step 2 of "Close the run" says. WARNING: a merge to main with a
   CHANGELOG.md line publishes a release."#;

const AUTO_MERGE_AT_CLOSE: &str = r#"The operator turned auto-merge on for this fleet. WARNING: a merge to main
   with a CHANGELOG.md line publishes a release. When the run is settled and
   horch ledger run gate passes on the PR tip, you may run
   horch ledger run merge. It checks 6 conditions and merges the run PR only
   when all 6 hold. When it names a condition that fails, fix the cause and
   run it again. Never merge the PR in another way. After the merge, run
   horch ledger run close. When horch ledger run merge says that auto-merge is
   off for the run, the operator merges the run PR."#;

fn idea_writers(roster: &Roster) -> String {
    ["spec-writer", "ticket-writer"]
        .map(|name| roster.runs_on(name))
        .join("\n")
}

pub fn context_message(roster: &Roster, key: &str, vars: &BTreeMap<&str, &str>) -> Result<String> {
    let base = roster
        .context_messages()
        .context("base 'context-messages' does not exist in _base/")?;
    let Some(message) = base.messages.get(key) else {
        bail!("base 'context-messages' has no message '{key}'");
    };
    let flat: BTreeMap<&str, String> = vars
        .iter()
        .map(|(k, v)| (*k, v.replace(['\r', '\n'], " ")))
        .collect();
    let flat: BTreeMap<&str, &str> = flat.iter().map(|(k, v)| (*k, v.as_str())).collect();
    render(message, &flat).with_context(|| format!("context message '{key}'"))
}

pub fn codex_rule_block(rule: &ExecRule) -> String {
    format!(
        "prefix_rule(\n    pattern = [{}],\n    decision = \"{}\",\n    \
         justification = \"herdr-fleet: {}\",\n)\n",
        rule.pattern,
        rule.decision.as_str(),
        rule.justification
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roster() -> Roster {
        Roster::builtin().expect("built-in roster parses")
    }

    #[test]
    fn orchestrator_briefing_offers_a_domain_teammate_only_where_it_matches() {
        use crate::roster::ProjectFacts;
        let mut base = roster();
        base.insert_for_test(Teammate {
            name: "unreal-gameplay-engineer".into(),
            brief_description: "Unreal Engine gameplay code".into(),
            base: Some("fleet-worker".into()),
            offer_when: vec!["*.uproject".into()],
            ..Teammate::default()
        });
        let briefing = |facts: ProjectFacts| {
            let r = base.clone().with_project_facts(facts);
            agent_prompt(&r, r.require("orchestrator").unwrap(), "orchestrator").unwrap()
        };

        let rust = briefing(ProjectFacts::from_names(["Cargo.toml", "src"]));
        assert!(!rust.contains("unreal-gameplay-engineer"), "{rust}");
        assert!(!rust.contains("Unreal Engine gameplay code"));
        let game = briefing(ProjectFacts::from_names(["Game.uproject", "Source"]));
        assert!(game.contains("unreal-gameplay-engineer"), "{game}");

        for t in base.offered() {
            if t.offer_when.is_empty() {
                assert!(rust.contains(&t.name), "{} missing", t.name);
                assert!(game.contains(&t.name), "{} missing", t.name);
            }
        }
    }

    fn worker_prompt(
        roster: &Roster,
        teammate: &Teammate,
        role: &str,
        task: &str,
        session: &SessionMode,
    ) -> Result<String> {
        let host = crate::project_notes::host_line(None);
        worker_prompt_with_context(
            roster,
            teammate,
            role,
            task,
            session,
            &PromptContext {
                host: &host,
                ..PromptContext::default()
            },
        )
    }

    fn sonnet_brief() -> String {
        let r = roster();
        worker_prompt(
            &r,
            r.require("sonnet").unwrap(),
            "s-1",
            "do a thing",
            &SessionMode::Fresh(None),
        )
        .unwrap()
    }

    #[test]
    fn no_rules_leaves_the_brief_unchanged() {
        assert_eq!(with_language_rules(sonnet_brief(), None), sonnet_brief());
        assert_eq!(
            with_language_rules(sonnet_brief(), Some("")),
            sonnet_brief()
        );
    }

    #[test]
    fn rules_text_is_the_end_of_the_brief() {
        let rules = "== Language rules ==\n### Rule. [rust-a]\n";
        let brief = with_language_rules(sonnet_brief(), Some(rules));
        assert_eq!(brief, format!("{}\n\n{rules}", sonnet_brief()));
    }

    #[test]
    fn substitution_is_single_pass() {
        let vars = BTreeMap::from([("task", "look at {role}"), ("role", "sonnet-1")]);
        let out = render("A: {task}\nB: {role}", &vars).unwrap();
        assert_eq!(out, "A: look at {role}\nB: sonnet-1");
    }

    #[test]
    fn unknown_placeholder_is_an_error() {
        let vars = BTreeMap::from([("role", "r")]);
        let err = render("hi {nope}", &vars).unwrap_err().to_string();
        assert!(err.contains("unknown placeholder '{nope}'"), "{err}");
    }

    #[test]
    fn briefings_use_horch_subcommands() {
        let r = roster();
        let mut all = Vec::new();
        for t in r.names() {
            let t = r.require(t).unwrap();
            if t.base.is_some() {
                let resume = SessionMode::Resume("s-1".parse().unwrap());
                let fresh = SessionMode::Fresh(None);
                for (task, session) in [("do a thing", &fresh), ("", &fresh), ("more", &resume)] {
                    all.push(worker_prompt(&r, t, "r-1", task, session).unwrap());
                }
            } else {
                all.push(agent_prompt(&r, t, "r-1").unwrap());
            }
        }
        assert!(!all.is_empty());
        for text in &all {
            for stale in [
                "herdr-tell",
                "herdr-inbox",
                "horch-note",
                "horch-done",
                "horch-spawn",
                "horch-assign",
                "horch-sessions",
            ] {
                assert!(
                    !text.contains(stale),
                    "stale command {stale} in briefing:\n{text}"
                );
            }
        }
    }

    #[test]
    fn codex_rules_match_the_commands_workers_are_told_to_run() {
        let r = roster();
        let joined: String = r.exec_rules().iter().map(codex_rule_block).collect();
        assert!(joined.contains(r#"pattern = ["horch", "tell"],"#));
        assert!(joined.contains(r#"pattern = ["horch", "note"]"#));
        assert!(joined.contains(r#"pattern = ["horch", "done"]"#));
        assert!(r.check().is_empty(), "{:?}", r.check());
    }

    #[test]
    fn idle_worker_is_told_to_announce_readiness() {
        let r = roster();
        let p = worker_prompt(
            &r,
            r.require("opus").unwrap(),
            "opus-1",
            "",
            &SessionMode::Fresh(None),
        )
        .unwrap();
        assert!(
            p.contains(r#"horch tell orchestrator "[opus-1] ready""#),
            "{p}"
        );
    }

    #[test]
    fn declared_skills_reach_the_briefing() {
        let r = roster();
        let plain = worker_prompt(
            &r,
            r.require("sonnet").unwrap(),
            "s-1",
            "t",
            &SessionMode::Fresh(None),
        )
        .unwrap();
        assert!(!plain.contains("load these skills"), "{plain}");

        let mut with_skills = r.require("sonnet").unwrap().clone();
        with_skills.skills = vec!["herdr-worker".into(), "code-review".into()];
        let out = worker_prompt(&r, &with_skills, "s-1", "t", &SessionMode::Fresh(None)).unwrap();
        assert!(out.contains("herdr-worker, code-review"), "{out}");
        assert!(out.len() > plain.len());
    }

    #[test]
    fn a_free_tier_worker_is_told_what_it_is_running_on() {
        let r = roster();
        for name in ["opencode-ultra", "opencode-pickle", "opencode-lightning"] {
            let t = r.require(name).unwrap();
            assert!(t.trains_on_input, "{name} must declare it");
            let out =
                worker_prompt(&r, t, "oc-1", "do a thing", &SessionMode::Fresh(None)).unwrap();
            assert!(out.contains("trains on what it is sent"), "{name}:\n{out}");
            assert!(
                out.contains(r#"horch tell orchestrator "[oc-1] BLOCKED"#),
                "{name}"
            );
        }
        for quiet in ["opus", "sonnet", "codex-sol", "pi", "prime"] {
            let t = r.require(quiet).unwrap();
            assert!(!t.trains_on_input, "{quiet} must not declare it");
            let out = worker_prompt(&r, t, "w-1", "t", &SessionMode::Fresh(None)).unwrap();
            assert!(
                !out.contains("trains on what it is sent"),
                "{quiet} was warned:\n{out}"
            );
        }
    }

    #[test]
    fn the_orchestrator_sees_which_teammates_train_on_input() {
        let r = roster();
        let lines = r.roster_lines();
        for t in r.offered() {
            if t.trains_on_input {
                let line = lines
                    .lines()
                    .find(|l| l.trim_start().starts_with(&t.name))
                    .unwrap_or_else(|| panic!("{} missing from the roster", t.name));
                assert!(
                    line.contains("TRAINS ON YOUR INPUT") || line.contains("TRAINS ON INPUT"),
                    "{} is offered without warning the orchestrator: {line}",
                    t.name
                );
            }
        }
    }

    #[test]
    fn first_instruction_is_the_last_thing_a_worker_reads() {
        let r = roster();
        let mut t = r.require("opus").unwrap().clone();
        t.skills = vec!["planning".into()];
        t.first_instruction = Some("Read {role}'s plan file first.".into());
        let out = worker_prompt(&r, &t, "opus-1", "task", &SessionMode::Fresh(None)).unwrap();
        assert!(
            out.trim_end().ends_with("Read opus-1's plan file first."),
            "{out}"
        );
    }

    #[test]
    fn a_block_the_base_lacks_names_the_teammate_and_the_base() {
        let mut r = roster();
        let mut t = r.require("opus").unwrap().clone();
        let base_name = t.base.clone().unwrap();
        r.bases.get_mut(&base_name).unwrap().skills_instruction = "  ".into();
        r.bases.get_mut(&base_name).unwrap().trains_on_input = String::new();

        t.skills = vec!["planning".into()];
        let err = worker_prompt(&r, &t, "opus-1", "task", &SessionMode::Fresh(None)).unwrap_err();
        assert_eq!(
            err.to_string(),
            format!(
                "teammate 'opus' declares skills but base '{base_name}' has no \
                 skills_instruction to render them into"
            )
        );

        t.skills.clear();
        t.trains_on_input = true;
        let err = worker_prompt(&r, &t, "opus-1", "task", &SessionMode::Fresh(None)).unwrap_err();
        assert_eq!(
            err.to_string(),
            format!(
                "teammate 'opus' sets trains_on_input but base '{base_name}' has no \
                 trains_on_input block to render it into"
            )
        );
    }

    #[test]
    fn the_orchestrator_briefing_names_the_writer_models_of_the_roster() {
        let mut r = roster();
        let mut spec = r.require("spec-writer").unwrap().clone();
        spec.model = Some("gemini-4-hydrogen-low".into());
        spec.effort = Some("low".into());
        spec.fallbacks = vec!["sonnet".into()];
        r.insert_for_test(spec);
        let orchestrator = r.require("orchestrator").unwrap();
        for p in [
            agent_prompt(&r, orchestrator, "orchestrator").unwrap(),
            worker_prompt(
                &r,
                orchestrator,
                "orchestrator",
                "t",
                &SessionMode::Fresh(None),
            )
            .unwrap(),
        ] {
            assert!(
                p.contains(
                    "spec-writer runs gemini-4-hydrogen-low at effort low on antigravity \
                     (the google pool) and falls back to sonnet."
                ),
                "{p}"
            );
            assert!(!p.contains("Argon"), "{p}");
            assert!(!p.contains("{idea_writers}"), "{p}");
        }
    }

    #[test]
    fn orchestrator_briefing_carries_the_roster() {
        let r = roster();
        let p = agent_prompt(&r, r.require("orchestrator").unwrap(), "orchestrator").unwrap();
        assert!(p.contains("sonnet"), "{p}");
        assert!(p.contains("codex-terra"), "{p}");
        assert!(!p.contains("Test-only fake agent"), "{p}");
        assert!(!p.contains("{roster}"), "placeholder survived substitution");
    }
}
