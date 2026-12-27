use serde::{Deserialize, Serialize};

use super::spec::RunLimit;
use crate::harness::HarnessKind;
use crate::roster::hooks::{merge, HookAction, HookEntry, HookEvent, HookMap};
use crate::roster::{Roster, Teammate};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Base,
    Teammate,
    Workflow,
    Phase,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Base => "base",
            Level::Teammate => "teammate",
            Level::Workflow => "workflow",
            Level::Phase => "phase",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeveledHook {
    pub event: HookEvent,
    pub level: Level,
    pub entry: HookEntry,
}

pub fn of_teammate(roster: &Roster, teammate: &Teammate) -> Vec<LeveledHook> {
    let nothing = HookMap::default();
    merged(&[
        (Level::Base, roster.base_hooks(teammate).unwrap_or(&nothing)),
        (Level::Teammate, &teammate.hooks),
    ])
}

pub(super) fn merged(levels: &[(Level, &HookMap)]) -> Vec<LeveledHook> {
    let maps: Vec<&HookMap> = levels.iter().map(|(_, map)| *map).collect();
    let mut hooks = Vec::new();
    for (event, entries) in merge(&maps).iter() {
        for entry in entries {
            let declared = levels
                .iter()
                .rev()
                .find(|(_, map)| declares(map, *event, entry));
            if let Some((level, _)) = declared {
                hooks.push(LeveledHook {
                    event: *event,
                    level: *level,
                    entry: entry.clone(),
                });
            }
        }
    }
    hooks
}

fn declares(map: &HookMap, event: HookEvent, entry: &HookEntry) -> bool {
    map.get(&event)
        .is_some_and(|entries| entries.contains(entry))
}

pub fn unsupported(
    harness: HarnessKind,
    limit: RunLimit,
    event: HookEvent,
    entry: &HookEntry,
) -> Option<String> {
    if event.is_native() && !harness.capabilities().native_hooks {
        return Some(format!("{harness} has no native hooks"));
    }
    let is_run = matches!(entry.action, HookAction::Run(_));
    let reason = match limit {
        RunLimit::BuiltinsOnly if is_run => {
            "a pane with a sandbox or with horch_access: report runs only built-in hooks"
        }
        RunLimit::LedgerEventsOnly if is_run && event.is_native() => {
            "a run hook of an Antigravity pane with permission_mode: auto runs only on the \
             ledger events"
        }
        _ => return None,
    };
    Some(reason.to_string())
}
