use std::collections::BTreeMap;

use super::types::{PlanVerdict, ResourceUse};
use super::Index;

pub(super) fn verdict(index: &Index<'_>) -> PlanVerdict {
    let mut users: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for task in index.visible.iter().filter(|t| t.is_work()) {
        for path in index.own.get(task.task_id.as_str()).into_iter().flatten() {
            users.entry(path).or_default().push(task.task_id.clone());
        }
    }
    let mut resources: Vec<ResourceUse> = users
        .into_iter()
        .filter(|(_, tasks)| tasks.len() >= 2)
        .map(|(path, tasks)| ResourceUse {
            path: path.to_string(),
            tasks,
        })
        .collect();
    resources.sort_by(|a, b| b.tasks.len().cmp(&a.tasks.len()).then(a.path.cmp(&b.path)));
    PlanVerdict { resources }
}
