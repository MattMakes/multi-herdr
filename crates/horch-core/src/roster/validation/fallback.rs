use super::names_tool;
use crate::harness::HarnessKind;
use crate::roster::{Roster, Teammate, SEATS_WITH_FALLBACKS};
use crate::routing::decision::merge;
use crate::routing::eligible::trains_on_input;
use crate::routing::quota;

const CLAUDE_ONLY_TOOLS: [&str; 7] = [
    "Agent",
    "Task",
    "TodoWrite",
    "WebFetch",
    "WebSearch",
    "NotebookEdit",
    "Skill",
];

pub fn fallback_problems(roster: &Roster) -> Vec<String> {
    let mut out = Vec::new();
    for t in roster.teammates.values() {
        let pool = quota::pool_for(t.agent.as_str(), t.model.as_deref().unwrap_or_default());
        for fb in &t.fallbacks {
            let who = &t.name;
            match roster.get(fb) {
                Some(f) => out.extend(fallback_pair_problems(roster, (t, f), fb, pool)),
                None => out.push(format!("{who}: fallback '{fb}' does not exist")),
            }
        }
    }
    out
}

fn fallback_pair_problems(
    roster: &Roster,
    (t, f): (&Teammate, &Teammate),
    fb: &str,
    pool: &str,
) -> Vec<String> {
    let who = &t.name;
    let mut out = Vec::new();
    if !f.offered {
        out.push(format!("{who}: fallback '{fb}' is not offered"));
    }
    if let Err(e) = Roster::is_routable(f) {
        out.push(format!("{who}: fallback '{fb}' is not spawnable: {e:#}"));
    }
    let fpool = quota::pool_for(f.agent.as_str(), f.model.as_deref().unwrap_or_default());
    let other_family = SEATS_WITH_FALLBACKS.contains(&who.as_str())
        && quota::model_family(t.model.as_deref().unwrap_or_default())
            != quota::model_family(f.model.as_deref().unwrap_or_default());
    if fpool == pool && !other_family {
        out.push(format!(
            "{who}: fallback '{fb}' draws from the same pool ({pool}), so it cannot help"
        ));
    }
    if trains_on_input(f) {
        out.push(format!(
            "{who}: fallback '{fb}' trains on its input; free tiers are chosen by \
             the orchestrator, never automatically"
        ));
    }
    let merged = merge(t, f);
    out.extend(
        roster
            .check_teammate(&merged)
            .into_iter()
            .map(|p| format!("{who} via {fb}: {p}")),
    );
    out
}

pub fn fallback_warnings(roster: &Roster) -> Vec<String> {
    let mut out = Vec::new();
    for t in roster.teammates.values() {
        let fallbacks = t
            .fallbacks
            .iter()
            .filter_map(|fb| Some((fb, roster.get(fb)?)))
            .filter(|(_, f)| f.agent != HarnessKind::Claude);
        for (fb, f) in fallbacks {
            for tool in CLAUDE_ONLY_TOOLS
                .iter()
                .filter(|tool| names_tool(&t.persona, tool))
            {
                out.push(format!(
                    "{}: the persona names the {tool} tool, which {} (fallback {fb}) lacks",
                    t.name, f.agent
                ));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
