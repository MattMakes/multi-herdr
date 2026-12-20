use super::summaries::{SummaryRecord, SummaryStatus};
use super::{
    last_prompt, last_tool, one_line, project_matches, time, IdleClose, OperatorEntry,
    OperatorLive, SummarySource, Window,
};
use crate::clock;
use crate::telemetry::hooks::{HookEvent, HookKind};

const NO_PROMPT: &str = "(no prompt)";

fn summary(
    session: &str,
    events: &[&HookEvent],
    store: &[SummaryRecord],
) -> (String, SummarySource) {
    let fallback = events
        .iter()
        .find_map(|e| e.prompt_preview.as_deref())
        .map(one_line)
        .unwrap_or_else(|| NO_PROMPT.to_string());
    let cached = store
        .iter()
        .filter(|s| s.session_id == session)
        .max_by_key(|s| time(&s.generated_at));
    match cached {
        Some(SummaryRecord {
            status: SummaryStatus::Ok,
            summary: Some(text),
            ..
        }) => (one_line(text), SummarySource::Model),
        Some(_) => (fallback, SummarySource::PromptFallback),
        None => (fallback, SummarySource::Pending),
    }
}

pub(super) fn entry(
    session: &str,
    events: &[&HookEvent],
    store: &[SummaryRecord],
    window: &Window,
    idle: IdleClose,
    filter: Option<&str>,
) -> Option<OperatorEntry> {
    let first = events.first()?;
    let last = events.last()?;
    let start = time(&first.ts)?;
    let last_at = time(&last.ts)?;
    let project = events.iter().rev().find_map(|e| e.project.clone());
    if !project_matches(filter, project.as_deref()) {
        return None;
    }
    let closed = events
        .iter()
        .find(|e| e.kind == HookKind::SessionEnd)
        .and_then(|e| time(&e.ts));
    let limit = match last.kind {
        HookKind::TurnEnd => idle.after_turn,
        _ => idle.without_turn,
    };
    let end = closed.or_else(|| (window.now - last_at > limit).then_some(last_at));
    let in_flight = end.is_none();
    let touched = events
        .iter()
        .any(|e| time(&e.ts).is_some_and(|t| window.holds(t)));
    if !(window.covers(start, end.unwrap_or(window.now)) || touched) {
        return None;
    }
    let (summary, summary_source) = summary(session, events, store);
    Some(OperatorEntry {
        session_id: session.to_string(),
        harness: first.harness,
        project,
        model: events.iter().rev().find_map(|e| e.model.clone()),
        in_flight,
        started_at: clock::stamp(start),
        ended_at: end.map(clock::stamp),
        summary,
        summary_source,
        live: in_flight.then(|| OperatorLive {
            last_hook_at: Some(clock::stamp(last_at)),
            last_tool_name: last_tool(events),
            prompt_line: last_prompt(events),
        }),
    })
}
