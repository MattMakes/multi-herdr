use crate::workflows::flow::Flow;
use crate::workflows::schema::{Phase, Review, Workflow};

pub(super) fn lost_waits(original: &Workflow, copy: &Workflow) -> Vec<String> {
    let (Ok(before), Ok(after)) = (Flow::of(&original.phases), Flow::of(&copy.phases)) else {
        return Vec::new();
    };
    let is_kept = |phase: &&&Phase| copy.phases.iter().any(|p| p.id == phase.id);
    let kept: Vec<&Phase> = before.order.iter().filter(is_kept).copied().collect();
    let is_lost = |first: &Phase, then: &Phase| {
        before.is_before(&first.id, &then.id) && !after.is_before(&first.id, &then.id)
    };
    let mut found = Vec::new();
    for phase in &kept {
        let free = named(kept.iter().filter(|p| is_lost(phase, p)));
        if let (Some(guard), false) = (guard_of(phase, original), free.is_empty()) {
            found.push(no_longer_waits(phase, guard, &free));
        }
        let unread = named(kept.iter().filter(|p| is_lost(p, phase)));
        if judges(phase, original) && !unread.is_empty() {
            found.push(format!(
                "the review of phase {} no longer waits for these phases, so it can miss their work: {unread}",
                name_of(phase)
            ));
        }
    }
    found
}

fn no_longer_waits(phase: &Phase, guard: &str, free: &str) -> String {
    let text = format!(
        "these phases no longer wait for the {guard} of phase {}: {free}",
        name_of(phase)
    );
    match &phase.gate {
        Some(gate) => format!("{text}. They can start before you answer: {}", gate.ask),
        None => text,
    }
}

fn guard_of(phase: &Phase, workflow: &Workflow) -> Option<&'static str> {
    let has_review = !matches!(phase.review, None | Some(Review::None)) || judges(phase, workflow);
    match (phase.gate.is_some(), has_review) {
        (true, true) => Some("approval and the review"),
        (true, false) => Some("approval"),
        (false, true) => Some("review"),
        (false, false) => None,
    }
}

fn judges(phase: &Phase, workflow: &Workflow) -> bool {
    phase.review_loop.is_some() || workflow.final_review.as_ref() == Some(&phase.id)
}

fn named<'a>(phases: impl Iterator<Item = &'a &'a Phase>) -> String {
    phases.map(|p| name_of(p)).collect::<Vec<_>>().join(", ")
}

fn name_of(phase: &Phase) -> String {
    format!("{} ({})", phase.id, phase.title)
}
