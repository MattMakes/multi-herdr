use anyhow::{bail, Result};

use super::Task;
use crate::taskledger::map;

pub(super) fn refuse_requeue(task: &Task) -> Result<()> {
    let ticket = task.ticket_snapshot.as_deref().unwrap_or_default();
    if let Some(fan_out) = map::ticket_facts(ticket).fan_out {
        bail!(
            "{t} is a fan-out ticket, so no worker claims it. Queue the tickets of its map: horch ledger add-map {fan_out} --into {t}",
            t = task.short()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::taskledger::model::Actor;
    use crate::taskledger::tasks::tests::store_with_run;
    use crate::taskledger::tasks::{
        add, get, repeat_by_operator, requeue_by_operator, GateSpec, NewTask,
    };

    fn ticket(fields: &str) -> String {
        format!("# 01: A\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `dev`\n{fields}\n")
    }

    #[test]
    fn a_requeue_of_a_fan_out_ticket_names_add_map_and_keeps_the_gate() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let mut gated = NewTask::work("a", "tickets/a.md", "dev");
        gated.gate = Some(GateSpec::from("Go?"));
        gated.ticket_snapshot = Some(ticket("**Fan-out:** `x/MAP.md`\n**Team:** `dev`"));
        let task = store
            .immediate(|tx| add(tx, &run, &gated, Actor::Orchestrator))
            .unwrap();
        for requeue in [requeue_by_operator, repeat_by_operator] {
            let refused = store
                .immediate(|tx| requeue(tx, &task, "approved"))
                .unwrap_err()
                .to_string();
            assert!(
                refused.contains("horch ledger add-map x/MAP.md --into T-1"),
                "{refused}"
            );
        }
        assert!(get(store.conn(), &task.task_id).unwrap().is_gate_hold());
    }

    #[test]
    fn a_requeue_of_a_gate_without_a_fan_out_opens_it() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let mut gated = NewTask::work("a", "tickets/a.md", "dev");
        gated.gate = Some(GateSpec::from("Go?"));
        gated.ticket_snapshot = Some(ticket("**Kind:** feature"));
        let opened = store
            .immediate(|tx| {
                let task = add(tx, &run, &gated, Actor::Orchestrator)?;
                requeue_by_operator(tx, &task, "approved")
            })
            .unwrap();
        assert_eq!(opened.held_reason, None);
    }
}
