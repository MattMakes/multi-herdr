use crate::roster::hooks::{is_relative_path, HookAction, HookEntry, HookEvent, HookMap, OnFail};
use crate::roster::repository::FileOrigin;
use crate::roster::teammate::HorchAccess;
use crate::roster::{Roster, Teammate};

pub(crate) fn run_origin_problem(hooks: &HookMap, origin: FileOrigin) -> Option<String> {
    let mut runs = run_hooks(hooks);
    match origin {
        FileOrigin::User => None,
        FileOrigin::Project => runs.next().map(|(event, entry, _)| {
            format!(
                "{} '{}' has run, which only a file in ~/.config/horch/teammates can have; \
                 this folder can only name use",
                event.as_str(),
                entry.id
            )
        }),
        FileOrigin::Builtin => runs
            .find(|(_, _, words)| words.iter().any(|word| is_relative_path(word)))
            .map(|(event, entry, _)| {
                format!(
                    "{} '{}' has a relative path in run, and a compiled-in file has no folder",
                    event.as_str(),
                    entry.id
                )
            }),
    }
}

pub(crate) fn access_problems(t: &Teammate, hooks: &HookMap) -> Vec<String> {
    let limit = if t.sandbox.is_some() {
        "a sandbox"
    } else if t.horch_access == HorchAccess::Report {
        "horch_access: report"
    } else {
        return Vec::new();
    };
    run_hooks(hooks)
        .map(|(event, entry, _)| {
            format!(
                "{}: hooks {} '{}' has run, which starts outside the limits of {limit}; \
                 only use is valid here",
                t.name,
                event.as_str(),
                entry.id
            )
        })
        .collect()
}

pub(crate) fn unenforced_block_problems(t: &Teammate, hooks: &HookMap) -> Vec<String> {
    if t.agent.capabilities().native_hooks {
        return Vec::new();
    }
    run_hooks(hooks)
        .filter(|(event, entry, _)| event.is_native() && entry.on_fail == OnFail::Block)
        .map(|(event, entry, _)| {
            format!(
                "{}: hooks {} '{}' has run with on_fail: block, but {} has no native hooks \
                 and cannot run it",
                t.name,
                event.as_str(),
                entry.id,
                t.agent
            )
        })
        .collect()
}

impl Roster {
    pub(super) fn hook_access_rules(&self, t: &Teammate) -> Vec<String> {
        access_problems(t, &self.merged_hooks(t))
    }

    pub(super) fn hook_level_problems(&self) -> Vec<String> {
        let nothing = HookMap::default();
        let mut problems = Vec::new();
        for (name, base) in &self.bases {
            problems.extend(level_problems(
                &format!("_base/{name}.md"),
                &base.hooks,
                &nothing,
            ));
        }
        for t in self.teammates.values() {
            let base = t.base.as_deref().and_then(|name| self.base(name));
            let earlier = base.map_or(&nothing, |base| &base.hooks);
            problems.extend(level_problems(&t.name, &t.hooks, earlier));
            problems.extend(unenforced_block_problems(t, &self.merged_hooks(t)));
        }
        problems
    }
}

fn level_problems(who: &str, level: &HookMap, earlier: &HookMap) -> Vec<String> {
    let mut problems = Vec::new();
    for (event, entry) in entries(level) {
        let before = earlier
            .get(&event)
            .and_then(|entries| entries.iter().find(|e| e.id == entry.id));
        let at = format!("{who}: hooks {} '{}'", event.as_str(), entry.id);
        match (&entry.action, before) {
            (HookAction::Skip(_), None) => problems.push(format!(
                "{at} has skip, but no earlier level has this hook in this event"
            )),
            (_, Some(before)) if before == entry => {
                problems.push(format!("{at} repeats its base; delete the line"))
            }
            _ => {}
        }
    }
    problems
}

fn run_hooks(hooks: &HookMap) -> impl Iterator<Item = (HookEvent, &HookEntry, &[String])> {
    entries(hooks).filter_map(|(event, entry)| match &entry.action {
        HookAction::Run(words) => Some((event, entry, words.as_slice())),
        HookAction::Builtin(_) | HookAction::Skip(_) => None,
    })
}

pub(crate) fn entries(hooks: &HookMap) -> impl Iterator<Item = (HookEvent, &HookEntry)> {
    hooks
        .iter()
        .flat_map(|(event, entries)| entries.iter().map(|entry| (*event, entry)))
}

#[cfg(test)]
mod tests;
