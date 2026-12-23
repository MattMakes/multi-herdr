use super::*;

const EXPECTED_FALLBACK: &str = "w3-host: fallback 'nope' does not exist\n\
w3-host: fallback 'opus' draws from the same pool (claude), so it cannot help\n\
w3-host: fallback 'sonnet' draws from the same pool (claude), so it cannot help";
const EXPECTED_FALLBACK_WARN: &str = "godot-csharp-engineer: the persona names the Task tool, which codex (fallback codex-sol) lacks\n\
w3-host: the persona names the Task tool, which codex (fallback codex-sol) lacks\n\
w3-host: the persona names the WebFetch tool, which codex (fallback codex-sol) lacks";

#[test]
fn w3_rule_families_keep_their_text_and_order() {
    let pin = |name: &str, got: Vec<String>, expected: &str| {
        let expected: Vec<&str> = expected.lines().collect();
        assert_eq!(got, expected, "{name}: {got:#?}");
    };
    let r = Roster::builtin().unwrap();

    let mut r2 = r.clone();
    let mut host = r2.require("opus").unwrap().clone();
    host.name = "w3-host".into();
    host.persona = "Use the Task tool and the WebFetch tool.".into();
    host.fallbacks = ["nope", "opus", "sonnet", "codex-sol"]
        .map(String::from)
        .to_vec();
    r2.teammates.insert("w3-host".into(), host);
    pin("FALLBACK", fallback_problems(&r2), EXPECTED_FALLBACK);
    pin(
        "FALLBACK_WARN",
        fallback_warnings(&r2),
        EXPECTED_FALLBACK_WARN,
    );
}
