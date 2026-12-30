use std::collections::{BTreeMap, BTreeSet};
use std::ops::Deref;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub fn merge(levels: &[&HookMap]) -> HookMap {
    let mut merged = HookMap::default();
    for level in levels {
        for (event, entries) in level.iter() {
            let kept = merged.0.entry(*event).or_default();
            for entry in entries {
                apply(kept, entry);
            }
        }
    }
    merged.0.retain(|_, entries| !entries.is_empty());
    merged
}

fn apply(kept: &mut Vec<HookEntry>, entry: &HookEntry) {
    let earlier = kept.iter().position(|k| k.id == entry.id);
    match (earlier, &entry.action) {
        (Some(at), HookAction::Skip(_)) => {
            kept.remove(at);
        }
        (Some(at), _) => kept[at] = entry.clone(),
        (None, HookAction::Skip(_)) => {}
        (None, _) => kept.push(entry.clone()),
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "BTreeMap<HookEvent, Vec<HookRepr>>")]
pub struct HookMap(BTreeMap<HookEvent, Vec<HookEntry>>);

impl Deref for HookMap {
    type Target = BTreeMap<HookEvent, Vec<HookEntry>>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl TryFrom<BTreeMap<HookEvent, Vec<HookRepr>>> for HookMap {
    type Error = String;

    fn try_from(events: BTreeMap<HookEvent, Vec<HookRepr>>) -> Result<Self, Self::Error> {
        let mut map = BTreeMap::new();
        for (event, reprs) in events {
            let entries = reprs
                .into_iter()
                .map(|repr| read_entry(event, repr))
                .collect::<Result<Vec<_>, _>>()
                .and_then(refuse_repeated_ids)
                .map_err(|problem| format!("hooks {}: {problem}", event.as_str()))?;
            map.insert(event, entries);
        }
        Ok(HookMap(map))
    }
}

impl HookMap {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn resolve_run_paths(&mut self, folder: &Path) {
        for entry in self.0.values_mut().flatten() {
            if let HookAction::Run(words) = &mut entry.action {
                for word in words.iter_mut().filter(|word| is_relative_path(word)) {
                    let path: PathBuf = folder.join(&*word).components().collect();
                    *word = path.to_string_lossy().into_owned();
                }
            }
        }
    }
}

pub(crate) fn is_relative_path(word: &str) -> bool {
    word.contains('/') && !Path::new(word).is_absolute()
}

fn refuse_repeated_ids(entries: Vec<HookEntry>) -> Result<Vec<HookEntry>, String> {
    let mut seen = BTreeSet::new();
    match entries.iter().find(|entry| !seen.insert(&entry.id)) {
        Some(entry) => Err(format!("'{}' is there 2 times", entry.id)),
        None => Ok(entries),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HookEvent {
    PreTool,
    PostTool,
    TurnEnd,
    PostClaim,
    PreFinish,
    PostCheck,
    PostFinish,
    PreDone,
}

impl HookEvent {
    pub fn as_str(self) -> &'static str {
        match self {
            HookEvent::PreTool => "pre_tool",
            HookEvent::PostTool => "post_tool",
            HookEvent::TurnEnd => "turn_end",
            HookEvent::PostClaim => "post_claim",
            HookEvent::PreFinish => "pre_finish",
            HookEvent::PostCheck => "post_check",
            HookEvent::PostFinish => "post_finish",
            HookEvent::PreDone => "pre_done",
        }
    }

    pub(crate) fn is_native(self) -> bool {
        self.is_tool() || self == HookEvent::TurnEnd
    }

    fn is_tool(self) -> bool {
        matches!(self, HookEvent::PreTool | HookEvent::PostTool)
    }

    fn can_block(self) -> bool {
        matches!(
            self,
            HookEvent::PreTool | HookEvent::TurnEnd | HookEvent::PreFinish | HookEvent::PreDone
        )
    }

    fn default_timeout_s(self) -> u16 {
        if self.is_native() {
            5
        } else {
            60
        }
    }

    fn longest_timeout_s(self) -> u16 {
        if self.is_native() {
            10
        } else {
            300
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(into = "HookRepr")]
pub struct HookEntry {
    pub id: String,
    pub action: HookAction,
    pub matcher: Option<HookMatch>,
    pub on_fail: OnFail,
    pub timeout_s: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HookAction {
    Builtin(BuiltinHook),
    Run(Vec<String>),
    Skip(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BuiltinHook {
    TurnGate,
    KeepLandedWork,
    CheckRanTests,
    RustFormat,
}

impl BuiltinHook {
    pub const ALL: [BuiltinHook; 4] = [
        BuiltinHook::TurnGate,
        BuiltinHook::KeepLandedWork,
        BuiltinHook::CheckRanTests,
        BuiltinHook::RustFormat,
    ];

    pub fn id(self) -> &'static str {
        match self {
            BuiltinHook::TurnGate => "turn-gate",
            BuiltinHook::KeepLandedWork => "keep-landed-work",
            BuiltinHook::CheckRanTests => "check-ran-tests",
            BuiltinHook::RustFormat => "rust-format",
        }
    }

    pub fn default_on_fail(self) -> OnFail {
        match self {
            BuiltinHook::CheckRanTests => OnFail::Warn,
            BuiltinHook::TurnGate | BuiltinHook::KeepLandedWork | BuiltinHook::RustFormat => {
                OnFail::Block
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OnFail {
    Block,
    Warn,
}

impl OnFail {
    pub fn as_str(self) -> &'static str {
        match self {
            OnFail::Block => "block",
            OnFail::Warn => "warn",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HookMatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<HookTool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HookTool {
    Shell,
    Edit,
    Read,
    Mcp,
    Other,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct HookRepr {
    #[serde(default, rename = "use", skip_serializing_if = "Option::is_none")]
    builtin: Option<BuiltinHook>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    run: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    skip: Option<String>,
    #[serde(default, rename = "match", skip_serializing_if = "Option::is_none")]
    matcher: Option<HookMatch>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    on_fail: Option<OnFail>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    timeout_s: Option<u16>,
}

fn read_entry(event: HookEvent, repr: HookRepr) -> Result<HookEntry, String> {
    let has_settings = repr.matcher.is_some() || repr.on_fail.is_some() || repr.timeout_s.is_some();
    let id = repr.id.filter(|id| !id.trim().is_empty());
    let (id, action) = read_action(repr.builtin, id, repr.run, repr.skip)?;
    let default_on_fail = match &action {
        HookAction::Builtin(builtin) => builtin.default_on_fail(),
        HookAction::Run(_) => OnFail::Warn,
        HookAction::Skip(_) if has_settings => {
            return Err(format!(
                "skip of '{id}' takes no match, on_fail or timeout_s"
            ))
        }
        HookAction::Skip(_) => OnFail::Warn,
    };
    let entry = HookEntry {
        id,
        action,
        matcher: repr.matcher,
        on_fail: repr.on_fail.unwrap_or(default_on_fail),
        timeout_s: repr.timeout_s.unwrap_or(event.default_timeout_s()),
    };
    match event_problem(event, &entry) {
        Some(problem) => Err(format!("'{}' {problem}", entry.id)),
        None => Ok(entry),
    }
}

fn read_action(
    builtin: Option<BuiltinHook>,
    id: Option<String>,
    run: Option<Vec<String>>,
    skip: Option<String>,
) -> Result<(String, HookAction), String> {
    if let (Some(builtin), Some(_)) = (builtin, &id) {
        return Err(format!(
            "use already names the hook '{}'; delete id",
            builtin.id()
        ));
    }
    match (builtin, run, skip) {
        (Some(_), Some(_), _) => Err("an entry has only 1 of use and run".to_string()),
        (None, Some(_), Some(_)) => Err("skip and run cannot be in 1 entry".to_string()),
        (Some(builtin), None, None) => Ok((builtin.id().to_string(), HookAction::Builtin(builtin))),
        (None, Some(words), None) => read_run(id.ok_or("run needs an id")?, words),
        (None, None, None) => Err("an entry needs use, run or skip".to_string()),
        (builtin, None, Some(reason)) => {
            let id = builtin
                .map(|builtin| builtin.id().to_string())
                .or(id)
                .ok_or("skip needs use or id")?;
            if reason.trim().is_empty() {
                return Err(format!("skip of '{id}' needs a reason"));
            }
            Ok((id, HookAction::Skip(reason)))
        }
    }
}

fn read_run(id: String, words: Vec<String>) -> Result<(String, HookAction), String> {
    if BuiltinHook::ALL.iter().any(|builtin| builtin.id() == id) {
        return Err(format!(
            "'{id}' is the id of a built-in hook; give the run hook another id"
        ));
    }
    if words.first().is_none_or(|program| program.is_empty()) {
        return Err(format!("'{id}' has an empty run"));
    }
    Ok((id, HookAction::Run(words)))
}

fn event_problem(event: HookEvent, entry: &HookEntry) -> Option<String> {
    let name = event.as_str();
    let longest = event.longest_timeout_s();
    if entry.matcher.is_some() && !event.is_tool() {
        return Some("has match, which only pre_tool and post_tool take".to_string());
    }
    if entry.on_fail == OnFail::Block && !event.can_block() {
        return Some(format!(
            "has on_fail: block, and {name} cannot block; set on_fail: warn"
        ));
    }
    if !(1..=longest).contains(&entry.timeout_s) {
        return Some(format!("has timeout_s outside 1 to {longest}"));
    }
    None
}

impl From<HookEntry> for HookRepr {
    fn from(entry: HookEntry) -> Self {
        let acts = !matches!(entry.action, HookAction::Skip(_));
        let mut repr = HookRepr {
            builtin: None,
            id: None,
            run: None,
            skip: None,
            matcher: entry.matcher,
            on_fail: acts.then_some(entry.on_fail),
            timeout_s: acts.then_some(entry.timeout_s),
        };
        match entry.action {
            HookAction::Builtin(builtin) => repr.builtin = Some(builtin),
            HookAction::Run(words) => {
                repr.id = Some(entry.id);
                repr.run = Some(words);
            }
            HookAction::Skip(reason) => {
                repr.id = Some(entry.id);
                repr.skip = Some(reason);
            }
        }
        repr
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(yaml: &str) -> Result<HookMap, String> {
        horch_marketplace::yaml::from_str(yaml).map_err(|e| e.to_string())
    }

    fn hooks(yaml: &str) -> HookMap {
        parse(yaml).unwrap()
    }

    fn ids(map: &HookMap, event: HookEvent) -> Vec<&str> {
        map.get(&event)
            .map(|entries| entries.iter().map(|e| e.id.as_str()).collect())
            .unwrap_or_default()
    }

    #[track_caller]
    fn refuses(yaml: &str, expected: &str) {
        let message = parse(yaml).expect_err("the hooks must not parse");
        assert!(message.contains(expected), "{message}");
    }

    #[test]
    fn each_field_and_event_parses() {
        let map = hooks(
            "pre_tool:\n- {id: guard, run: [./guard.sh, --fast], match: {tool: shell, \
             command: 'git *', path: '*.rs'}, on_fail: block, timeout_s: 10}\n\
             post_tool: []\nturn_end: []\npost_claim: []\npre_finish: []\npost_check: []\n\
             post_finish: []\npre_done: []\n",
        );
        assert_eq!(map.len(), 8);
        assert_eq!(
            map[&HookEvent::PreTool],
            [HookEntry {
                id: "guard".into(),
                action: HookAction::Run(vec!["./guard.sh".into(), "--fast".into()]),
                matcher: Some(HookMatch {
                    tool: Some(HookTool::Shell),
                    command: Some("git *".into()),
                    path: Some("*.rs".into()),
                }),
                on_fail: OnFail::Block,
                timeout_s: 10,
            }]
        );
    }

    #[test]
    fn each_builtin_takes_its_own_default_for_on_fail() {
        let map = hooks(
            "pre_finish: [{use: turn-gate}, {use: keep-landed-work}, {use: rust-format}, \
             {use: check-ran-tests}]",
        );
        let found: Vec<(&str, OnFail)> = map[&HookEvent::PreFinish]
            .iter()
            .map(|e| (e.id.as_str(), e.on_fail))
            .collect();
        assert_eq!(
            found,
            [
                ("turn-gate", OnFail::Block),
                ("keep-landed-work", OnFail::Block),
                ("rust-format", OnFail::Block),
                ("check-ran-tests", OnFail::Warn),
            ]
        );
    }

    #[test]
    fn a_run_hook_warns_and_takes_the_time_limit_of_its_event() {
        let map = hooks("turn_end: [{id: a, run: [a]}]\npre_done: [{id: b, run: [b]}]");
        let native = &map[&HookEvent::TurnEnd][0];
        let ledger = &map[&HookEvent::PreDone][0];
        assert_eq!((native.on_fail, native.timeout_s), (OnFail::Warn, 5));
        assert_eq!((ledger.on_fail, ledger.timeout_s), (OnFail::Warn, 60));
    }

    #[test]
    fn hooks_survive_a_json_round_trip() {
        let map = hooks(
            "pre_tool: [{id: a, run: [a, b], match: {tool: mcp}, on_fail: block, timeout_s: 3}]\n\
             turn_end: [{use: turn-gate, skip: waits}, {id: gone, skip: slow}]\n\
             pre_finish: [{use: rust-format, on_fail: warn}]",
        );
        let json = serde_json::to_string(&map).unwrap();
        assert_eq!(serde_json::from_str::<HookMap>(&json).unwrap(), map);
    }

    #[test]
    fn refuses_an_entry_without_an_action() {
        refuses(
            "turn_end: [{id: a}]",
            "turn_end: an entry needs use, run or skip",
        );
    }

    #[test]
    fn refuses_use_and_run_in_1_entry() {
        refuses(
            "turn_end: [{use: turn-gate, run: [a]}]",
            "turn_end: an entry has only 1 of use and run",
        );
    }

    #[test]
    fn refuses_skip_and_run_in_1_entry() {
        refuses(
            "turn_end: [{id: a, run: [a], skip: slow}]",
            "turn_end: skip and run cannot be in 1 entry",
        );
    }

    #[test]
    fn refuses_an_unknown_builtin() {
        refuses("turn_end: [{use: nope}]", "unknown variant `nope`");
    }

    #[test]
    fn refuses_an_unknown_field_and_an_unknown_event() {
        refuses(
            "turn_end: [{use: turn-gate, when: x}]",
            "unknown field `when`",
        );
        refuses(
            "pre_tool: [{id: a, run: [a], match: {file: x}}]",
            "unknown field `file`",
        );
        refuses("user_prompt: []", "unknown variant `user_prompt`");
    }

    #[test]
    fn refuses_run_without_an_id() {
        refuses("turn_end: [{run: [a]}]", "turn_end: run needs an id");
        refuses(
            "turn_end: [{id: ' ', run: [a]}]",
            "turn_end: run needs an id",
        );
    }

    #[test]
    fn refuses_an_empty_run() {
        refuses(
            "turn_end: [{id: a, run: []}]",
            "turn_end: 'a' has an empty run",
        );
        refuses(
            "turn_end: [{id: a, run: ['']}]",
            "turn_end: 'a' has an empty run",
        );
    }

    #[test]
    fn refuses_run_with_the_id_of_a_builtin() {
        refuses(
            "pre_finish: [{id: keep-landed-work, run: ['true']}]",
            "pre_finish: 'keep-landed-work' is the id of a built-in hook",
        );
    }

    #[test]
    fn refuses_an_id_next_to_use() {
        refuses(
            "turn_end: [{use: turn-gate, id: other}]",
            "turn_end: use already names the hook 'turn-gate'; delete id",
        );
    }

    #[test]
    fn refuses_a_skip_that_names_no_hook_or_no_reason() {
        refuses("turn_end: [{skip: slow}]", "turn_end: skip needs use or id");
        refuses(
            "turn_end: [{use: turn-gate, skip: ''}]",
            "turn_end: skip of 'turn-gate' needs a reason",
        );
    }

    #[test]
    fn refuses_other_fields_on_a_skip() {
        refuses(
            "turn_end: [{use: turn-gate, skip: slow, on_fail: warn}]",
            "turn_end: skip of 'turn-gate' takes no match, on_fail or timeout_s",
        );
    }

    #[test]
    fn refuses_match_on_an_event_without_a_tool() {
        for event in [
            "turn_end",
            "post_claim",
            "pre_finish",
            "post_check",
            "post_finish",
            "pre_done",
        ] {
            refuses(
                &format!("{event}: [{{id: a, run: [a], match: {{tool: shell}}}}]"),
                &format!("{event}: 'a' has match, which only pre_tool and post_tool take"),
            );
        }
    }

    #[test]
    fn refuses_block_on_an_event_that_cannot_block() {
        for event in ["post_tool", "post_claim", "post_check", "post_finish"] {
            refuses(
                &format!("{event}: [{{id: a, run: [a], on_fail: block}}]"),
                &format!("{event}: 'a' has on_fail: block, and {event} cannot block"),
            );
        }
        refuses(
            "post_check: [{use: rust-format}]",
            "post_check: 'rust-format' has on_fail: block",
        );
    }

    #[test]
    fn refuses_a_time_limit_outside_the_range_of_the_event() {
        for (event, longest) in [
            ("pre_tool", 10),
            ("post_tool", 10),
            ("turn_end", 10),
            ("pre_done", 300),
        ] {
            let with = |s: u16| format!("{event}: [{{id: a, run: [a], timeout_s: {s}}}]");
            let range = format!("{event}: 'a' has timeout_s outside 1 to {longest}");
            refuses(&with(0), &range);
            refuses(&with(longest + 1), &range);
            assert!(
                parse(&with(1)).is_ok() && parse(&with(longest)).is_ok(),
                "{event}"
            );
        }
    }

    #[test]
    fn refuses_the_same_id_twice_in_1_event_only() {
        refuses(
            "turn_end: [{id: a, run: [a]}, {id: a, run: [b]}]",
            "turn_end: 'a' is there 2 times",
        );
        assert!(parse("turn_end: [{id: a, run: [a]}]\npre_done: [{id: a, run: [a]}]").is_ok());
    }

    #[test]
    fn merge_replaces_a_whole_entry_in_place_and_adds_new_ids_at_the_end() {
        let base = hooks("pre_finish: [{id: a, run: [a], timeout_s: 9}, {id: b, run: [b]}]");
        let teammate = hooks("pre_finish: [{id: c, run: [c]}, {id: a, run: [new]}]");
        let merged = merge(&[&base, &teammate]);
        assert_eq!(ids(&merged, HookEvent::PreFinish), ["a", "b", "c"]);
        assert_eq!(
            merged[&HookEvent::PreFinish][0],
            teammate[&HookEvent::PreFinish][1]
        );
    }

    #[test]
    fn merge_applies_4_levels_in_order() {
        let levels = ["one", "two", "three", "four"].map(|word| {
            hooks(&format!(
                "pre_done: [{{id: same, run: [{word}]}}, {{id: {word}, run: [x]}}]"
            ))
        });
        let merged = merge(&levels.each_ref());
        assert_eq!(
            ids(&merged, HookEvent::PreDone),
            ["same", "one", "two", "three", "four"]
        );
        assert_eq!(
            merged[&HookEvent::PreDone][0].action,
            HookAction::Run(vec!["four".into()])
        );
    }

    #[test]
    fn a_phase_skips_a_hook_of_the_base() {
        let base = hooks("turn_end: [{use: turn-gate}]\npre_finish: [{use: rust-format}]");
        let none = HookMap::default();
        let phase = hooks("turn_end: [{use: turn-gate, skip: waits for the operator}]");
        let merged = merge(&[&base, &none, &none, &phase]);
        assert_eq!(merged, hooks("pre_finish: [{use: rust-format}]"));
    }

    #[test]
    fn a_later_level_can_add_a_skipped_hook_again() {
        let base = hooks("turn_end: [{use: turn-gate}, {id: a, run: [a]}]");
        let teammate = hooks("turn_end: [{use: turn-gate, skip: slow}]");
        let phase = hooks("turn_end: [{use: turn-gate, on_fail: warn}]");
        let merged = merge(&[&base, &teammate, &phase]);
        assert_eq!(ids(&merged, HookEvent::TurnEnd), ["a", "turn-gate"]);
    }

    #[test]
    fn merge_keeps_the_same_id_apart_in_2_events() {
        let base = hooks("turn_end: [{id: a, run: [a]}]\npre_done: [{id: a, run: [a]}]");
        let teammate = hooks("pre_done: [{id: a, skip: slow}]");
        let merged = merge(&[&base, &teammate]);
        assert_eq!(merged, hooks("turn_end: [{id: a, run: [a]}]"));
    }

    #[test]
    fn relative_run_paths_resolve_against_the_folder_of_the_file() {
        let mut map = hooks("pre_done: [{id: a, run: [./bin/a.sh, /abs/b, plain, ../c]}]");
        map.resolve_run_paths(Path::new("/home/me/teammates"));
        let words = [
            "/home/me/teammates/bin/a.sh",
            "/abs/b",
            "plain",
            "/home/me/teammates/../c",
        ];
        assert_eq!(
            map[&HookEvent::PreDone][0].action,
            HookAction::Run(words.map(String::from).to_vec())
        );
    }
}
