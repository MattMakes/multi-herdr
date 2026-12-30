use super::*;

const EXPECTED_BASES: &str = "_base/context-messages.md is missing\n\
_base/w3-stray.md: windows belongs in _base/context-windows.md; delete it here\n\
_base/w3-stray.md: in_place belongs in _base/context-windows.md; delete it here\n\
_base/context-windows.md: in_place entry nonsense is not a harness name";
const EXPECTED_WINDOWS: &str = "_base/context-windows.md: windows key bogus is not <harness>/<teammate or model> with a harness name\n\
_base/context-windows.md: windows key claude/ has no teammate or model name\n\
_base/context-windows.md: windows codex/w3-tiny 10 leaves headroom 2 tokens, below the 20000 floor (native trigger 10, threshold 8)";
const EXPECTED_POLICY: &str = "_base/context-windows.md: windows key claude/w3-nobody names no teammate and no model of a teammate on claude\n\
_base/context-windows.md: windows key codex/w3-tiny names no teammate and no model of a teammate on codex\n\
_base/context-windows.md: windows key pi/w3-nobody names no teammate and no model of a teammate on pi";
const EXPECTED_MESSAGES: &str = "_base/context-messages.md: message request is missing\n\
_base/context-messages.md: message resume has a newline; a newline submits the line early\n\
_base/context-messages.md: message resume: unknown placeholder '{nope}' (known: handoff, log, post, pre, reason, role, step, task, threshold, tokens)\n\
_base/context-messages.md: message warning is empty";

#[test]
fn w3_rule_families_keep_their_text_and_order() {
    let pin = |name: &str, got: Vec<String>, expected: &str| {
        let expected: Vec<&str> = expected.lines().collect();
        assert_eq!(got, expected, "{name}: {got:#?}");
    };
    let r = Roster::builtin().unwrap();

    let mut r3 = r.clone();
    r3.bases.remove(CONTEXT_MESSAGES_BASE);
    let windows = r3.bases.get_mut(CONTEXT_WINDOWS_BASE).unwrap();
    windows.in_place = Some(vec!["nonsense".into(), "pi".into()]);
    windows.windows.as_mut().unwrap().extend([
        ("bogus".to_string(), 1),
        ("claude/".to_string(), 1),
        ("claude/w3-nobody".to_string(), 500_000),
        ("pi/w3-nobody".to_string(), 500_000),
        ("codex/w3-tiny".to_string(), 10),
    ]);
    let mut stray = r3.bases.get(CONTEXT_WINDOWS_BASE).unwrap().clone();
    stray.name = "w3-stray".into();
    r3.bases.insert("w3-stray".into(), stray);
    pin("BASES", r3.context_base_problems(), EXPECTED_BASES);
    pin("WINDOWS", r3.windows_key_problems(), EXPECTED_WINDOWS);
    pin("POLICY", context_policy_warnings(&r3), EXPECTED_POLICY);

    let mut r4 = r.clone();
    let messages = r4.bases.get_mut(CONTEXT_MESSAGES_BASE).unwrap();
    messages.messages.remove("request");
    messages.messages.insert("warning".into(), " ".into());
    messages
        .messages
        .insert("resume".into(), "two\nlines {nope}".into());
    pin("MESSAGES", r4.context_base_problems(), EXPECTED_MESSAGES);
}

fn file(name: &str, agent: &str, extra: &str) -> String {
    format!(
        "---\nname: {name}\nbrief_description: test teammate\nbase: fleet-worker\nagent: {agent}\nmodel: m\n{extra}---\nbody\n"
    )
}

#[test]
fn builtin_without_compact_at_fails() {
    let bare = file("bare", "claude", "");
    let set = file("set", "codex", "compact_at: 160000\n");
    let agy = file("agy", "antigravity", "");
    let none = file("fake", "none", "");
    let builtins = [
        ("bare", bare.as_str()),
        ("set", set.as_str()),
        ("agy", agy.as_str()),
        ("fake", none.as_str()),
    ];
    assert_eq!(
        builtin_compact_at_problems(&builtins),
        vec![
            "bare: compact_at is missing (the token count where horch asks it to hand off; \
             see teammates/README.md)"
                .to_string()
        ]
    );
}
