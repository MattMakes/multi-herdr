use std::io::Read;
use std::path::Path;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use horch_core::fsx;
use horch_core::messaging::mailbox::Mailbox;
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger::orchestrator;
use horch_core::workflows::graph::{Graph, Problem, MAX_FILE_BYTES};
use horch_core::workflows::library::{Choices, ImportCheck, SavedBy, SavedGraph};
use horch_core::workflows::named::StoreError;
use horch_core::workspace::paneshell::shell_word;
use horch_core::workspace::PaneHost;
use serde_json::Value;

use super::workflow::{absolute, library, Library};
use crate::output;

const STDIN: &str = "-";
const HOST_TIMEOUT: Duration = Duration::from_secs(5);

pub fn fork(ctx: &RuntimeContext, given: &str, name: &str) -> Result<()> {
    let library = Library::of_the_operator(ctx)?;
    let from = library.id_of(given)?;
    let saved = library.shared.copy(&from, name);
    report(&saved.map_err(|error| with_free_name(ctx, error, name))?);
    Ok(())
}

pub fn export(ctx: &RuntimeContext, given: &str, out: Option<&Path>) -> Result<()> {
    let library = Library::of_the_operator(ctx)?;
    let file = library.shared.export(&library.id_of(given)?)?;
    let Some(out) = out else {
        output::print(&file.text);
        return Ok(());
    };
    let path = absolute(ctx, out)?;
    if path.exists() {
        bail!(
            "{} is there already, and an export replaces no file: give another --out",
            out.display()
        );
    }
    fsx::write_atomic(&path, file.text.as_bytes(), 0o644)?;
    output::println(&format!("Wrote {}", out.display()));
    Ok(())
}

pub fn import(
    ctx: &RuntimeContext,
    file: &Path,
    name: Option<String>,
    is_dry_run: bool,
) -> Result<()> {
    let text = read(ctx, file)?;
    let library = library(ctx)?;
    let mut checked = library.check_import(&text)?;
    let name = name.unwrap_or_else(|| text_at(&checked.graph, "name").to_string());
    checked.graph["name"] = name.clone().into();
    output::print(&preview(&checked));
    if is_dry_run {
        let free = library.named.free_name(&name)?;
        output::print(&findings(&checked.problems, &checked.hints));
        output::println(&format!(
            "Nothing was saved. To add it: horch workflow import {} --name {}",
            shell_word(&file.to_string_lossy()),
            shell_word(&free)
        ));
        return Ok(());
    }
    let saved = library.import(&text, &name);
    report(&saved.map_err(|error| with_free_name(ctx, error, &name))?);
    Ok(())
}

pub fn save(ctx: &RuntimeContext, file: &Path, revision: &str) -> Result<()> {
    let graph = Graph::parse(&read(ctx, file)?)
        .context("the file cannot be saved. Start from the output of horch workflow export <id>")?;
    let id = graph.id.clone();
    let saved = library(ctx)?.save(graph, Some(revision), saved_by(ctx));
    report(&saved.map_err(|error| {
        let is_conflict = matches!(error, StoreError::Conflict { .. });
        let error = anyhow!(error);
        match is_conflict {
            true => error.context(format!(
                "nothing was saved. Read the present revision with horch workflow show {id} --json, \
                 and put your changes into its file from horch workflow export {id}"
            )),
            false => error,
        }
    })?);
    Ok(())
}

fn saved_by(ctx: &RuntimeContext) -> SavedBy {
    let is_a_worker = ctx.worker.as_ref().is_some_and(|worker| {
        worker.role.is_some() || worker.worker_id.is_some() || worker.record_id.is_some()
    });
    match is_a_worker || is_the_pane_of_the_orchestrator(ctx).unwrap_or(true) {
        true => SavedBy::FleetPane,
        false => SavedBy::Operator,
    }
}

fn is_the_pane_of_the_orchestrator(ctx: &RuntimeContext) -> Result<bool> {
    let Some(pane) = ctx.herdr.pane.as_ref().map(|pane| pane.as_str()) else {
        return Ok(false);
    };
    let herdr = PaneHost::of(ctx).with_timeout(HOST_TIMEOUT);
    let mailbox = Mailbox::resolve_in(&herdr, ctx)?;
    let Some(registered) = mailbox.pane_for(orchestrator::ROLE) else {
        return Ok(false);
    };
    Ok(pane == registered || herdr.pane_get(pane)?.pane_id == registered)
}

pub(super) fn choices_text(choices: &Choices) -> String {
    let word = |value: &Option<String>| value.clone().unwrap_or("-".into());
    let default = &choices.default;
    let mut out = format!(
        "{}: harness {}, model {}, effort {}. Fallback: {}\n",
        choices.teammate,
        default.harness,
        word(&default.model),
        word(&default.effort),
        choices.fallback
    );
    for option in &choices.harnesses {
        out.push_str(&format!("\n{}\n", option.harness));
        if let Some(problem) = &option.problem {
            out.push_str(&format!("  Problem: {problem}\n"));
            continue;
        }
        let lost = option.falls_away.iter().map(|lost| ("Without", lost));
        let unlisted = option.unlisted.iter().map(|why| ("Models not listed", why));
        for (label, text) in lost.chain(unlisted) {
            out.push_str(&format!("  {label}: {text}\n"));
        }
        for model in &option.models {
            let efforts = match model.efforts.is_empty() {
                true => String::new(),
                false => format!(" (effort {})", model.efforts.join(", ")),
            };
            let approval = model.needs_approval.as_ref();
            let approval = approval.map_or(String::new(), |why| {
                format!(". Needs the approval of the operator: {why}")
            });
            out.push_str(&format!("  {}{efforts}{approval}\n", model.model));
        }
    }
    out
}

fn read(ctx: &RuntimeContext, file: &Path) -> Result<String> {
    let mut text = String::new();
    let limit = MAX_FILE_BYTES as u64 + 1;
    let read = if file == Path::new(STDIN) {
        std::io::stdin()
            .lock()
            .take(limit)
            .read_to_string(&mut text)
    } else {
        std::fs::File::open(absolute(ctx, file)?)
            .and_then(|opened| opened.take(limit).read_to_string(&mut text))
    };
    read.with_context(|| format!("reading the workflow file {}", file.display()))?;
    if text.len() > MAX_FILE_BYTES {
        bail!("the workflow file is too large: the limit is {MAX_FILE_BYTES} bytes");
    }
    Ok(text)
}

fn with_free_name(ctx: &RuntimeContext, error: StoreError, name: &str) -> anyhow::Error {
    let is_about_the_name = matches!(
        error,
        StoreError::NameIsTaken { .. }
            | StoreError::IdIsTaken { .. }
            | StoreError::NameGivesNoId { .. }
    );
    let free = library(ctx).and_then(|library| Ok(library.named.free_name(name)?));
    match free {
        Ok(free) if is_about_the_name => {
            let free = shell_word(&free);
            anyhow!(error).context(format!("nothing was saved. A free name: --name {free}"))
        }
        _ => anyhow!(error),
    }
}

fn report(saved: &SavedGraph) {
    let SavedGraph { id, revision, .. } = saved;
    output::println(&format!("Saved {id}, revision {revision}"));
    output::print(&findings(&saved.problems, &saved.hints));
    let next = match saved.problems.is_empty() {
        true => format!("To run it: horch workflow plan {id}"),
        false => format!(
            "It is a draft: no run can use it before its problems are repaired. To change it: horch workflow export {id}"
        ),
    };
    output::println(&next);
}

pub(super) fn findings(problems: &[Problem], hints: &[Problem]) -> String {
    let lines = |label: &str, found: &[Problem]| -> String {
        let line = |problem: &Problem| format!("{label}: {problem}\n");
        found.iter().map(line).collect()
    };
    lines("Problem", problems) + &lines("Hint", hints)
}

fn preview(checked: &ImportCheck) -> String {
    let graph = &checked.graph;
    let mut out = format!(
        "# {}\n\n{}\n",
        text_at(graph, "name"),
        marked(text_at(graph, "description"))
    );
    if let Some(original) = graph["fork_of"].as_str() {
        out.push_str(&format!(
            "A copy of {original}. horch takes the rules, checks and gates from its own {original}.\n\n"
        ));
    }
    out.push_str(
        "Agents follow the instructions below. Read them, because another person wrote them.\n\n",
    );
    for node in graph["nodes"].as_array().into_iter().flatten() {
        out.push_str(&node_text(graph, node));
    }
    out
}

fn node_text(graph: &Value, node: &Value) -> String {
    let links = graph["edges"].as_array().into_iter().flatten();
    let after: Vec<&str> = links
        .filter(|link| link["to"] == node["id"])
        .map(|link| text_at(link, "from"))
        .collect();
    let mut out = format!("## {}\n\n", text_at(node, "id"));
    let (step, team) = (&node["orchestrator"], &node["team"]);
    match (step.is_object(), team.is_object()) {
        (true, _) => out.push_str("- The orchestrator decides\n"),
        (_, true) => out.push_str(&team_text(team)),
        _ => out.push_str(&who_text("Teammate", node)),
    }
    if !after.is_empty() {
        out.push_str(&format!("- After: {}\n", after.join(", ")));
    }
    if let Some(title) = node["title"].as_str() {
        out.push_str(&format!("- Phase of the original: {title}\n"));
    }
    match (step.is_object(), team.is_object()) {
        (true, _) => out.push_str(&prose("Prompt", &step["prompt"])),
        (_, true) => {
            out.push_str(&prose("Goal", &team["goal"]));
            let prompt = &team["planner"]["prompt"];
            if prompt.is_string() {
                out.push_str(&prose("Prompt of the plan", prompt));
            }
            for helper in [&team["planner"], &team["combine"]] {
                if helper["instructions"].is_string() {
                    let who = format!("Instructions of {}", text_at(helper, "teammate"));
                    out.push_str(&prose(&who, &helper["instructions"]));
                }
            }
        }
        _ => out.push_str(&prose("Instructions", &node["instructions"])),
    }
    out + "\n"
}

fn prose(label: &str, text: &Value) -> String {
    match text.as_str() {
        Some(text) => format!("- {label}:\n{}", marked(text)),
        None => format!("- {label}: none\n"),
    }
}

fn who_text(label: &str, who: &Value) -> String {
    let skills = match who["skills"].as_array() {
        Some(skills) => skills.iter().filter_map(Value::as_str).collect(),
        None => who["skill"].as_str().into_iter().collect::<Vec<_>>(),
    };
    let skills = match skills.is_empty() {
        true => "none".to_string(),
        false => skills.join(", "),
    };
    let mut out = format!(
        "- {label}: {}\n- Skills: {skills}\n",
        text_at(who, "teammate")
    );
    out.push_str(&choice_text("Runs on", &who["runs_on"]));
    let fallback = &who["fallback"];
    if let Some(name) = fallback["teammate"].as_str() {
        out.push_str(&format!("- Fallback: {name}\n"));
    }
    out + &choice_text("Fallback runs on", &fallback["runs_on"])
}

fn choice_text(label: &str, seat: &Value) -> String {
    let parts: Vec<String> = ["harness", "model", "effort"]
        .into_iter()
        .filter_map(|key| Some(format!("{key} {}", seat[key].as_str()?)))
        .collect();
    match parts.is_empty() {
        true => String::new(),
        false => format!("- {label}: {}\n", parts.join(", ")),
    }
}

fn team_text(team: &Value) -> String {
    let planner = &team["planner"];
    let plan = match text_at(planner, "by") {
        "nobody" => "nobody, so it writes reports only",
        "lead" => "a lead",
        _ => "the orchestrator",
    };
    let way = text_at(team, "way");
    let mut out = format!("- Team, way of work {way}, planned by {plan}\n");
    if let Some(least) = team["at_least"].as_u64() {
        out.push_str(&format!(
            "- The next steps start when {least} members are done\n"
        ));
    }
    for member in team["members"].as_array().into_iter().flatten() {
        let most = member["up_to"].as_u64();
        let most = most.map_or(String::new(), |most| format!(" to {most}"));
        out.push_str(&who_text(
            &format!("Member, {}{most} x", member["count"]),
            member,
        ));
    }
    if text_at(planner, "by") == "lead" {
        out.push_str(&who_text("Lead", planner));
    }
    if team["combine"].is_object() {
        out.push_str(&who_text("Combines the reports", &team["combine"]));
    }
    out
}

fn marked(text: &str) -> String {
    let line = |line: &str| format!("{}\n", format!("  > {line}").trim_end());
    text.lines().map(line).collect()
}

fn text_at<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}
