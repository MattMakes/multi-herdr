use std::collections::BTreeMap;

use super::{Problem, Spot, Surroundings};
use crate::roster::{PermissionMode, Teammate};
use crate::routing::eligible::trains_on_input;
use crate::workflows::checks::{self, REPO};
use crate::workflows::graph::MAX_SKILLS;
use crate::workflows::schema::{Edits, Gate, Phase, Review};
use crate::workflows::text::fits_in_a_table_row;
use crate::workflows::work::{problems_of_the_ledger, Work};

const GATE_SECONDS: std::ops::RangeInclusive<u32> = 5..=3600;

pub(super) fn problems(
    spot: &Spot,
    phase: &Phase,
    own_checks: &BTreeMap<String, String>,
    around: &Surroundings,
) -> Vec<Problem> {
    let mut found = teammates(spot, phase, around);
    if found.is_empty() {
        let of_the_ledger = problems_of_the_ledger(phase, around);
        found.extend(
            of_the_ledger
                .into_iter()
                .map(|text| spot.problem("V2", "teammate", text)),
        );
    }
    found.extend(map_row(spot, phase));
    found.extend(skills(spot, phase, around));
    found.extend(check_ids(spot, phase, own_checks));
    found.extend(phase.gate.iter().flat_map(|gate| gate_form(spot, gate)));
    found.extend(edits(spot, phase));
    found
}

fn map_row(spot: &Spot, phase: &Phase) -> Vec<Problem> {
    let ask = phase.gate.iter().map(|gate| ("V8", "gate.ask", &gate.ask));
    [("V1", "title", &phase.title)]
        .into_iter()
        .chain(ask)
        .filter(|(_, _, text)| !fits_in_a_table_row(text))
        .map(|(rule, key, _)| {
            let text = "it has a line break or a |, which breaks its row in MAP.md";
            spot.problem(rule, key, text)
        })
        .collect()
}

fn teammates(spot: &Spot, phase: &Phase, around: &Surroundings) -> Vec<Problem> {
    let builders: &[&str] = match phase.edits {
        Edits::Artifact => &["Write"],
        Edits::Scope => &["Write", "Edit"],
        Edits::Map => &["Edit"],
    };
    let members = phase.work.members().iter();
    let team = phase.fan_out.iter().flat_map(|f| &f.team);
    let named = [
        ("teammate.primary", &phase.teammate.primary, builders),
        ("teammate.fallback", &phase.teammate.fallback, builders),
    ]
    .into_iter()
    .filter(|_| phase.work.has_a_teammate())
    .chain(members.map(|m| ("team.members", &m.persona, builders)))
    .chain(team.map(|name| ("fan_out.team", name, &["Edit"][..])))
    .chain(
        phase
            .reviewers
            .iter()
            .map(|name| ("reviewers", name, &[][..])),
    );
    named
        .flat_map(|(key, name, tools)| match around.roster.get(name) {
            None => vec![spot.problem("V2", key, format!("'{name}' is not in the roster"))],
            Some(teammate) => teammate_problems(spot, key, teammate, tools),
        })
        .collect()
}

fn teammate_problems(spot: &Spot, key: &str, teammate: &Teammate, tools: &[&str]) -> Vec<Problem> {
    let name = &teammate.name;
    let mut found = Vec::new();
    if !teammate.offered {
        found.push(spot.problem("V2", key, format!("'{name}' is not offered")));
    }
    if trains_on_input(teammate) {
        let text = format!("the model of '{name}' trains on its input");
        found.push(spot.problem("V2", key, text));
    }
    found.extend(tools.iter().filter_map(|tool| {
        let why = tool_refusal(teammate, tool)?;
        Some(spot.problem("V7", key, format!("'{name}' cannot use {tool}: {why}")))
    }));
    found
}

pub fn can_write_a_report(teammate: &Teammate) -> bool {
    teammate.offered && !trains_on_input(teammate) && tool_refusal(teammate, "Write").is_none()
}

pub(crate) fn tool_refusal(t: &Teammate, tool: &str) -> Option<&'static str> {
    if t.permission_mode == Some(PermissionMode::Plan) {
        return Some("its permission_mode is plan");
    }
    if t.disallowed_tools.iter().any(|d| d == tool) {
        return Some("disallowed_tools names it");
    }
    match &t.tools {
        Some(list) if !list.iter().any(|x| x == tool) => Some("its tools list leaves it out"),
        _ => None,
    }
}

fn skills(spot: &Spot, phase: &Phase, around: &Surroundings) -> Vec<Problem> {
    let count = phase.skills.len();
    let is_too_few = count == 0 && phase.work == Work::Step;
    let wrong_count = (is_too_few || count > MAX_SKILLS).then(|| {
        let text = format!("it names {count} skills; name 1 to {MAX_SKILLS}");
        spot.problem("V3", "skills", text)
    });
    let of_members = phase.work.members().iter();
    let unknown = phase
        .skills
        .iter()
        .chain(of_members.flat_map(|member| &member.skills))
        .filter(|id| around.skills.lookup(id).is_none())
        .map(|id| {
            spot.problem(
                "V3",
                "skills",
                format!("'{id}' is not in the skill catalog"),
            )
        });
    wrong_count.into_iter().chain(unknown).collect()
}

fn check_ids(spot: &Spot, phase: &Phase, own: &BTreeMap<String, String>) -> Vec<Problem> {
    let failed = checks::commands(phase, own)
        .into_iter()
        .filter_map(Result::err)
        .map(|error| spot.problem("V11", "checks", error.to_string()));
    let needs_repo = phase.changes_the_product() && !phase.checks.iter().any(|check| check == REPO);
    let no_repo = needs_repo.then(|| {
        let text = "it changes the repository, so it needs the check 'repo'";
        spot.problem("V11", "checks", text)
    });
    failed.chain(no_repo).collect()
}

fn gate_form(spot: &Spot, gate: &Gate) -> Vec<Problem> {
    let mut found = Vec::new();
    if gate.ask.trim().is_empty() {
        found.push(spot.problem("V8", "gate.ask", "the gate asks no question"));
    }
    match (&gate.default, gate.timeout_s) {
        (Some(_), None) => found.push(spot.problem(
            "V15",
            "gate.timeout_s",
            "a gate with a default needs a time limit",
        )),
        (None, Some(_)) => found.push(spot.problem(
            "V15",
            "gate.default",
            "a gate with a time limit needs a default",
        )),
        _ => {}
    }
    if let Some(default) = gate
        .default
        .as_deref()
        .filter(|d| !["yes", "no"].contains(d))
    {
        let text = format!("'{default}' is not yes or no");
        found.push(spot.problem("V15", "gate.default", text));
    }
    if let Some(limit) = gate.timeout_s.filter(|s| !GATE_SECONDS.contains(s)) {
        let (first, last) = (GATE_SECONDS.start(), GATE_SECONDS.end());
        let text = format!("{limit} is not a number from {first} to {last}");
        found.push(spot.problem("V15", "gate.timeout_s", text));
    }
    found
}

fn edits(spot: &Spot, phase: &Phase) -> Vec<Problem> {
    let mut found = Vec::new();
    if !phase.work.has_a_teammate() {
        return found;
    }
    let has_review = !matches!(phase.review, None | Some(Review::None));
    if phase.edits.changes_the_product() && phase.review.is_none() {
        let text = "a phase that changes the product needs a review: none, light or full";
        found.push(spot.problem("V18", "review", text));
    }
    if phase.edits == Edits::Artifact && has_review {
        let text = "a phase that writes only a report has no code to review";
        found.push(spot.problem("V18", "review", text));
    }
    if phase.edits == Edits::Map {
        found.extend(fan_out(spot, phase));
    } else {
        if phase.fan_out.is_some() {
            found.push(spot.problem("V18", "fan_out", "only edits: map has a fan_out"));
        }
        if phase.artifact.is_empty() {
            found.push(spot.problem("V1", "artifact", "the phase names no output"));
        }
    }
    found
}

fn fan_out(spot: &Spot, phase: &Phase) -> Vec<Problem> {
    let mut found = Vec::new();
    if phase.fan_out.as_ref().is_none_or(|f| f.team.is_empty()) {
        found.push(spot.problem("V18", "fan_out.team", "a fan-out needs a map and a team"));
    }
    if phase.gate.is_none() {
        let text = "a fan-out needs a gate, because the operator approves the tickets";
        found.push(spot.problem("V18", "gate", text));
    }
    if !phase.artifact.is_empty() {
        let text = format!("the output of a fan-out is landed/{}, not a path", phase.id);
        found.push(spot.problem("V18", "artifact", text));
    }
    found
}
