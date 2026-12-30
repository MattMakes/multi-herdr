use std::io::Read;
use std::path::Path;

use anyhow::{anyhow, bail, Context, Result};
use horch_core::fsx;
use horch_core::runtime::RuntimeContext;
use horch_core::workflows::graph::{Graph, Problem, MAX_FILE_BYTES};
use horch_core::workflows::library::{ImportCheck, SavedGraph};
use horch_core::workflows::named::StoreError;
use horch_core::workspace::paneshell::shell_word;
use serde_json::Value;

use super::workflow::{absolute, library, Library};
use crate::output;

const STDIN: &str = "-";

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
    let saved = library(ctx)?.save(graph, Some(revision));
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
    let id = text_at(node, "id");
    let skills = match node["skills"].as_array() {
        Some(skills) => skills.iter().filter_map(Value::as_str).collect(),
        None => vec![text_at(node, "skill")],
    };
    let links = graph["edges"].as_array().into_iter().flatten();
    let after: Vec<&str> = links
        .filter(|link| link["to"] == node["id"])
        .map(|link| text_at(link, "from"))
        .collect();
    let mut out = format!(
        "## {id}\n\n- Teammate: {}\n- Skills: {}\n",
        text_at(node, "teammate"),
        skills.join(", ")
    );
    if !after.is_empty() {
        out.push_str(&format!("- After: {}\n", after.join(", ")));
    }
    if let Some(title) = node["title"].as_str() {
        out.push_str(&format!("- Phase of the original: {title}\n"));
    }
    match node["instructions"].as_str() {
        Some(instructions) => {
            out.push_str("- Instructions:\n");
            out.push_str(&marked(instructions));
        }
        None => out.push_str("- Instructions: none\n"),
    }
    out + "\n"
}

fn marked(text: &str) -> String {
    let line = |line: &str| format!("{}\n", format!("  > {line}").trim_end());
    text.lines().map(line).collect()
}

fn text_at<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}
