use std::collections::BTreeMap;
use std::path::Path;

use super::{PhaseChoice, Plan, PlannedPhase};
use crate::digest::sha256_bytes;
use crate::taskledger::map::PRIVATE;
use crate::workflows::answers;
use crate::workflows::catalog::is_source;
use crate::workflows::checks;
use crate::workflows::schema::{Edits, Gate, PRIVATE_QUESTION};
use crate::workflows::text::{dedup, is_in_ai_docs, ticked};

const TICKET_MARK: &str = "<!-- horch-ticket: 1 -->";
const SEAL: &str = "<!-- horch-plan: ";
const INCLUDED: &str = "Included: ";
const SKIPPED: &str = "Skipped: ";
const WHOLE_PROJECT: &str = "./";

pub fn render_map(plan: &Plan, source: &str) -> String {
    let answers = answers::line(&plan.answers).map_or(String::new(), |line| format!("{line}\n"));
    let mut out = format!(
        "# Map: {}\n\nSpec: `{source}`\n{answers}{}{}\n| # | Title | Blocked by | Wave | Gate |\n|---|---|---|---|---|\n",
        plan.id,
        private_line(plan),
        choice_lines(&plan.choice)
    );
    for ticket in &plan.tickets {
        out.push_str(&format!(
            "| {} | [{}]({}) | {} | {} | {} |\n",
            ticket.id,
            ticket.title,
            ticket.ticket_name(),
            ticket.blocked_by.join(", "),
            ticket.wave,
            ticket.gate.as_ref().map(gate_cell).unwrap_or_default()
        ));
    }
    out.push_str(&format!(
        "\n## Waves\n\n{}\n## Critical path\n\n{}\n{}\n## Open questions\n\nNone.\n",
        waves(&plan.tickets),
        critical_path(&plan.tickets).join(" -> "),
        closing(plan)
    ));
    sealed(out)
}

impl Plan {
    pub fn is_private(&self) -> bool {
        self.answers
            .get(PRIVATE_QUESTION)
            .is_some_and(|answer| answer == "yes")
    }
}

fn private_line(plan: &Plan) -> String {
    if !plan.is_private() {
        return String::new();
    }
    let files = plan.tickets.iter().flat_map(written_files).collect();
    format!("{PRIVATE} {}\n", ticked(&dedup(files)))
}

fn written_files(ticket: &PlannedPhase) -> Vec<String> {
    let mut files = ticket.artifacts.clone();
    files.extend(ticket.own.iter().cloned());
    if ticket.edits.changes_the_product() {
        files.push(WHOLE_PROJECT.to_string());
    }
    files
}

fn gate_cell(gate: &Gate) -> String {
    match (&gate.default, gate.timeout_s) {
        (Some(default), Some(limit)) => {
            format!("operator (default {default} after {limit}s): {}", gate.ask)
        }
        _ => format!("operator: {}", gate.ask),
    }
}

fn waves(tickets: &[PlannedPhase]) -> String {
    let mut by_wave: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
    for ticket in tickets {
        by_wave.entry(ticket.wave).or_default().push(&ticket.id);
    }
    by_wave
        .iter()
        .map(|(wave, ids)| format!("- Wave {wave}: {}\n", ids.join(", ")))
        .collect()
}

fn critical_path(tickets: &[PlannedPhase]) -> Vec<String> {
    let mut path = Vec::new();
    let mut next = tickets.iter().max_by_key(|t| t.wave);
    while let Some(ticket) = next {
        path.push(ticket.id.clone());
        next = ticket
            .blocked_by
            .iter()
            .filter_map(|id| tickets.iter().find(|t| t.id == *id))
            .find(|blocker| blocker.wave + 1 == ticket.wave);
    }
    path.reverse();
    path
}

fn closing(plan: &Plan) -> String {
    let questions = plan
        .closing_gates
        .iter()
        .map(|ask| format!("Ask the operator, and stop without a yes: {ask}"));
    let steps = plan
        .closing
        .iter()
        .map(|step| format!("{}: {}", step.title, step.goal));
    let steps: String = questions
        .chain(steps)
        .enumerate()
        .map(|(at, step)| format!("{}. {step}\n", at + 1))
        .collect();
    if steps.is_empty() {
        return String::new();
    }
    format!("\n## Steps of the orchestrator after the last ticket\n\n{steps}")
}

pub fn render_ticket(
    workflow: &str,
    source: &str,
    ticket: &PlannedPhase,
    request: &Path,
) -> String {
    let place = match &ticket.step {
        Some(step) => format!("final step {step}"),
        None => format!("phase {}", ticket.id),
    };
    let answers = answers::line(&ticket.answers).map_or(String::new(), |l| format!("{l}\n"));
    sealed(format!(
        "# {}: {}\n\n{TICKET_MARK}\n{}\n\nSpec: `{source}` ({place}).\n{answers}\n\
         ## Goal\n\n{}\n\n## Steps\n\n{}\n## Done when\n\n{}\n",
        ticket.id,
        ticket.title,
        fields(workflow, ticket).join("\n"),
        ticket.goal,
        steps(ticket, request),
        ticket.done_when,
    ))
}

fn fields(workflow: &str, ticket: &PlannedPhase) -> Vec<String> {
    let check = check(ticket).map_or("none".to_string(), |c| format!("`{c}`"));
    let own = owned_paths(ticket);
    let kind = if own.is_empty() { "report" } else { "feature" };
    let mut fields = vec![
        format!(
            "**Persona:** primary `{}`, fallback `{}` · **Parallel:** {}",
            ticket.primary,
            ticket.fallback,
            if ticket.parallel { "yes" } else { "no" }
        ),
        format!("**Kind:** {kind}"),
        format!("**Category:** {}", ticket.category),
        format!("**Review:** {}", ticket.review.as_str()),
        format!("**Check:** {check}"),
        format!("**Skills:** {}", ticked(&ticket.skills)),
    ];
    if !own.is_empty() {
        fields.push(format!("**Own:** {own}"));
    }
    fields.push(format!("**Phase:** `{workflow}/{}`", ticket.id));
    if !ticket.reviewers.is_empty() {
        fields.push(format!("**Reviewers:** {}", ticked(&ticket.reviewers)));
    }
    if let Some(fan_out) = &ticket.fan_out {
        fields.push(format!("**Fan-out:** `{}`", fan_out.map));
        fields.push(format!("**Team:** {}", ticked(&fan_out.team)));
    }
    if let Some(review_loop) = &ticket.review_loop {
        fields.push(format!(
            "**Loop:** fix {} · max {}{}",
            ticked(&review_loop.fix),
            review_loop.max_rounds.unwrap_or(1),
            report_outside_own(ticket)
        ));
    }
    fields
}

fn report_outside_own(ticket: &PlannedPhase) -> String {
    ticket
        .artifacts
        .iter()
        .find(|path| path.ends_with(".md"))
        .filter(|path| is_in_ai_docs(path))
        .map_or(String::new(), |path| format!(" · report `{path}`"))
}

fn check(ticket: &PlannedPhase) -> Option<String> {
    let planned = ticket.check.clone();
    if !ticket.artifacts.iter().any(|path| is_in_ai_docs(path)) {
        return planned;
    }
    let is_planned = |test: &String| {
        let mut parts = planned.iter().flat_map(|check| check.split(" && "));
        parts.any(|part| part == test)
    };
    let mut commands: Vec<String> = ticket
        .artifacts
        .iter()
        .map(|path| checks::output_test(path))
        .filter(|test| !is_planned(test))
        .collect();
    commands.extend(planned.clone());
    checks::join(&commands)
}

fn owned_paths(ticket: &PlannedPhase) -> String {
    ticket
        .own
        .iter()
        .filter(|path| !is_in_ai_docs(path))
        .map(|path| {
            let reason = match (path.ends_with('/'), ticket.artifacts.contains(path)) {
                (false, _) => "",
                (true, true) => " (output of the phase)",
                (true, false) => " (workflow --scope)",
            };
            format!("`{path}`{reason}")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn steps(ticket: &PlannedPhase, request: &Path) -> String {
    let read = format!("Read {}.", reads(request, &ticket.inputs));
    let work = match (ticket.edits, &ticket.fan_out) {
        (Edits::Map, Some(fan_out)) => format!(
            "The orchestrator puts the tickets of `{}` into the run in place of this ticket.",
            fan_out.map
        ),
        _ => format!("Write {}.", ticked(&ticket.artifacts)),
    };
    [
        read,
        format!("Follow this rule: {}", ticket.rule),
        work,
        "Run the Check.".to_string(),
    ]
    .iter()
    .enumerate()
    .map(|(at, step)| format!("{}. {step}\n", at + 1))
    .collect()
}

fn reads(request: &Path, inputs: &[String]) -> String {
    let request = format!(
        "`{}` (the request of the operator, word for word)",
        request.display()
    );
    let inputs = inputs
        .iter()
        .map(|input| match input.strip_prefix("landed/") {
            Some(phase) => format!("the landed work of phase {phase}"),
            None => format!("`{input}`"),
        });
    [request]
        .into_iter()
        .chain(inputs)
        .collect::<Vec<_>>()
        .join(", ")
}

fn choice_lines(choice: &PhaseChoice) -> String {
    [(INCLUDED, &choice.include), (SKIPPED, &choice.skip)]
        .iter()
        .filter(|(_, ids)| !ids.is_empty())
        .map(|(label, ids)| format!("{label}{}\n", ids.join(", ")))
        .collect()
}

pub fn recorded_choice(map: &str) -> PhaseChoice {
    let ids = |label: &str| {
        let line = map.lines().find_map(|line| line.strip_prefix(label));
        line.map_or(Vec::new(), |ids| {
            ids.split(", ").map(str::to_string).collect()
        })
    };
    PhaseChoice {
        include: ids(INCLUDED),
        skip: ids(SKIPPED),
    }
}

fn sealed(text: String) -> String {
    let seal = seal_of(&text);
    text + &seal
}

fn seal_of(text: &str) -> String {
    format!("{SEAL}{} -->\n", sha256_bytes(text.as_bytes()).hex())
}

pub fn is_unchanged_since_the_plan(text: &str) -> bool {
    text.rfind(SEAL).is_some_and(|at| {
        let (body, seal) = text.split_at(at);
        seal == seal_of(body)
    })
}

pub fn is_of_a_plan(text: &str) -> bool {
    text.lines()
        .filter_map(|line| line.strip_prefix("Spec: `")?.split_once('`'))
        .filter(|(source, _)| is_source(source))
        .any(|(_, after)| {
            let is_map = after.is_empty() && text.starts_with("# Map: ");
            let is_ticket = [" (phase ", " (final step "]
                .iter()
                .any(|start| after.starts_with(start));
            is_map || (is_ticket && text.contains(TICKET_MARK))
        })
}
