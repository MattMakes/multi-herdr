use super::gates;
use super::tasks::Task;

pub(super) fn next_action(task: &Task) -> Option<String> {
    gates::fan_out_map(task).map(|map| {
        format!(
            "Queue the tickets of its map with {}",
            gates::expansion_command(task, &map)
        )
    })
}
