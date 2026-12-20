use super::facts;
use super::types::{BoardTask, Fact, FinishTail, Headline, ProjectHistory, TaskState, TimeToLand};
use super::Index;

pub(super) fn headline(tasks: &[BoardTask]) -> Headline {
    let counted: Vec<&BoardTask> = tasks
        .iter()
        .filter(|t| t.kind == "work" && t.state != TaskState::Cancelled)
        .collect();
    let done = counted
        .iter()
        .filter(|t| t.state == TaskState::Done)
        .count() as u64;
    text(done, counted.len() as u64)
}

pub(super) fn total(headlines: &[&Headline]) -> Headline {
    text(
        headlines.iter().map(|h| h.done).sum(),
        headlines.iter().map(|h| h.total).sum(),
    )
}

fn text(done: u64, total: u64) -> Headline {
    Headline {
        text: format!("{done} of {total} tasks done"),
        done,
        total,
    }
}

pub(super) fn time_to_land(history: &ProjectHistory, index: &Index<'_>) -> TimeToLand {
    let target = if index.snapshot.run.is_local_only() {
        "run closed"
    } else {
        "PR merged"
    };
    TimeToLand {
        target: target.to_string(),
        task_work: Fact::not_recorded("task work is not estimated yet"),
        finish_tail: FinishTail {
            run_gate: facts::fact_finish_tail_gate(history, index),
            ci: facts::fact_finish_tail_ci(index),
            merge_wait: facts::fact_finish_tail_merge_wait(history, index),
        },
        expected_waiting: facts::fact_expected_waiting(index),
    }
}
