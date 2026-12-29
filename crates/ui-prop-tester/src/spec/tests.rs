use serde_json::json;

use super::*;

fn spec_in(dir: &Path, name: &str, source: &str) -> Specification {
    let path = dir.join(name);
    std::fs::write(&path, source).unwrap();
    Specification::from_file(&path).unwrap()
}

fn load(source: &str) -> SpecRuntime {
    let dir = tempfile::tempdir().unwrap();
    let spec = spec_in(dir.path(), "spec.js", source);
    SpecRuntime::load(DriverKind::Terminal, Some(&spec), 7).unwrap()
}

#[test]
fn exports_are_classified_by_runtime_tag() {
    let runtime = load(
        "import { always, extract, constant, action } from \"ui-prop-tester\";\n\
         export const count = extract((s) => s.count);\n\
         export const stays = always(() => count.current >= 0);\n\
         export const poke = action({ kind: \"step\", name: \"poke\" });\n\
         export const helper = 5;\n\
         export function ignored() {}\n",
    );
    assert_eq!(runtime.properties, vec!["stays"]);
    assert_eq!(runtime.categories, vec!["poke"]);
    assert_eq!(runtime.extractors.len(), 1);
}

#[test]
fn local_extraction_fills_exported_cells() {
    let mut runtime = load(
        "import { extract } from \"ui-prop-tester\";\n\
         export const count = extract((s) => s.count * 2);\n\
         const hidden = extract((s) => s.count);\n\
         export const firstCell = extract((s) => s.cell(0, 0).text);\n",
    );
    runtime
        .extract_local(
            &json!({"count": 4, "cells": [{"row": 0, "column": 0, "text": "x", "bold": true}]}),
        )
        .unwrap();
    assert_eq!(
        runtime.exported_cells().unwrap(),
        json!({"count": 8, "firstCell": "x"})
    );
}

#[test]
fn an_extractor_exception_keeps_its_javascript_stack() {
    let mut runtime = load(
        "import { extract } from \"ui-prop-tester\";\n\
         function explode(state) {\n  throw new Error(\"kaboom \" + state.n);\n}\n\
         export const bad = extract((s) => explode(s));\n",
    );
    let error = runtime.extract_local(&json!({"n": 3})).unwrap_err();
    assert!(error.contains("the extractor bad"), "{error}");
    assert!(error.contains("kaboom 3"), "{error}");
    assert!(error.contains("explode"), "{error}");
    assert!(error.contains("spec.js:3"), "{error}");
}

#[test]
fn reading_a_cell_inside_an_extractor_is_rejected() {
    let mut runtime = load(
        "import { extract } from \"ui-prop-tester\";\n\
         export const first = extract((s) => s.n);\n\
         export const second = extract((s) => first.current + 1);\n",
    );
    let error = runtime.extract_local(&json!({"n": 1})).unwrap_err();
    assert!(
        error.contains("an extractor cannot read another extractor's cell"),
        "{error}"
    );
    assert!(error.contains("the extractor second"), "{error}");
}

#[test]
fn typescript_specifications_load_after_stripping() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("helpers.ts"),
        "export interface Limits { max: number }\nexport function under(value: number, limits: Limits): boolean { return value < limits.max; }\n",
    )
    .unwrap();
    let spec = spec_in(
        dir.path(),
        "spec.ts",
        "import { always, extract } from \"ui-prop-tester\";\n\
         import type { Limits } from \"./helpers.ts\";\n\
         import { under } from \"./helpers.ts\";\n\
         const limits: Limits = { max: 10 };\n\
         export const n = extract((s: { n: number }): number => s.n as number);\n\
         export const small = always((): boolean => under(n.current!, limits));\n",
    );
    let mut runtime = SpecRuntime::load(DriverKind::Terminal, Some(&spec), 1).unwrap();
    runtime.extract_local(&json!({"n": 3})).unwrap();
    assert!(runtime.step(0, 0).unwrap().is_empty());
    runtime.extract_local(&json!({"n": 30})).unwrap();
    let violations = runtime.step(1, 10).unwrap();
    assert_eq!(violations.len(), 1);
    assert_eq!(violations[0].property, "small");
    assert_eq!(violations[0].cells, json!({"n": 30}));
}

#[test]
fn bare_imports_and_unknown_core_modules_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let spec = spec_in(dir.path(), "spec.js", "import \"left-pad\";\n");
    let error = SpecRuntime::load(DriverKind::Terminal, Some(&spec), 1)
        .err()
        .unwrap();
    assert!(error.contains("left-pad"), "{error}");
    let spec = spec_in(dir.path(), "other.js", "import \"ui-prop-tester/nope\";\n");
    let error = SpecRuntime::load(DriverKind::Terminal, Some(&spec), 1)
        .err()
        .unwrap();
    assert!(error.contains("ui-prop-tester/nope"), "{error}");
}

#[test]
fn custom_actions_are_collected_with_their_source() {
    let dir = tempfile::tempdir().unwrap();
    let spec = spec_in(
        dir.path(),
        "spec.js",
        "import { defineAction, custom } from \"ui-prop-tester/browser\";\n\
         defineAction(\"fill\", async ({ document, args }) => { document.title = args.title; });\n\
         export const filling = custom(\"fill\", { title: \"x\" });\n",
    );
    let runtime = SpecRuntime::load(DriverKind::Browser, Some(&spec), 1).unwrap();
    assert_eq!(runtime.custom_actions.len(), 1);
    assert_eq!(runtime.custom_actions[0].name, "fill");
    assert!(
        runtime.custom_actions[0]
            .source
            .contains("document.title = args.title"),
        "{}",
        runtime.custom_actions[0].source
    );
}

#[test]
fn every_driver_defaults_module_loads() {
    for kind in [DriverKind::Terminal, DriverKind::Browser] {
        let runtime = SpecRuntime::load(kind, None, 1).unwrap();
        assert!(!runtime.properties.is_empty(), "{kind:?}");
        assert!(!runtime.categories.is_empty(), "{kind:?}");
    }
}

const EVERY_GENERATOR: &str = "\
    import { action, actions, chars, email, extract, float, from, integer, oneOf, regex, text, weighted } from \"ui-prop-tester\";\n\
    export const mode = extract((s) => s.mode);\n\
    export const names = weighted([[5, from([\"x\", \"y\"]).map((name) => ({ kind: \"step\", name }))], [1, action({ kind: \"step\", name: \"z\" })]]);\n\
    export const fields = action({ kind: \"type\", whole: integer(-50, 5000), part: float(-1.5, 9.25), code: regex(\"[a-f]{2,6}(cat|dog)?\\\\d+\"), mail: email(), note: text({ min: 1, max: 9 }), key: chars(\"abc\", { min: 1, max: 4 }) });\n\
    export const guarded = actions(() => mode.current === \"on\" ? action({ kind: \"off\" }) : oneOf(action({ kind: \"on\" }), action({ kind: \"wait\", ms: integer(0, 9) })));\n";

fn fingerprint_of_samples(seed: u64) -> u64 {
    let dir = tempfile::tempdir().unwrap();
    let spec = spec_in(dir.path(), "spec.js", EVERY_GENERATOR);
    let mut runtime = SpecRuntime::load(DriverKind::Terminal, Some(&spec), seed).unwrap();
    let categories = runtime.categories.clone();
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for step in 0..40 {
        let mode = if step % 3 == 0 { "on" } else { "off" };
        runtime.extract_local(&json!({ "mode": mode })).unwrap();
        let action = runtime.sample(&categories).unwrap().unwrap();
        for byte in action.to_string().bytes() {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    hash
}

#[test]
fn recorded_seeds_give_the_recorded_actions() {
    let sampled: Vec<u64> = (1..=20).map(fingerprint_of_samples).collect();
    assert_eq!(sampled, RECORDED_FINGERPRINTS);
}

const RECORDED_FINGERPRINTS: [u64; 20] = [
    1924655133459280648,
    17530147777517132661,
    16349178507962480174,
    5621917104745029867,
    8251165770710651557,
    319134067187479067,
    17256130425503787599,
    2701703464078252379,
    4802459682235201305,
    3741443040813192873,
    2310382331704113785,
    12175447591676680616,
    5821383887872911334,
    15685043335012437013,
    15106367296936771269,
    16747040426573283256,
    13224521581583279596,
    476744812307853525,
    16673819950015093127,
    875531586999319909,
];

fn load_with_short_limit(source: &str) -> Result<SpecRuntime, String> {
    let dir = tempfile::tempdir().unwrap();
    let spec = spec_in(dir.path(), "spec.js", source);
    SpecRuntime::load_within(Duration::from_secs(3), DriverKind::Terminal, Some(&spec), 7)
}

#[test]
fn a_property_that_loops_forever_is_stopped_and_named() {
    let mut runtime = load_with_short_limit(
        "import { always } from \"ui-prop-tester\";\n\
         export const fine = always(() => true);\n\
         export const spins = always(() => { while (true) {} });\n",
    )
    .unwrap();
    let error = runtime.step(0, 0).unwrap_err();
    assert_eq!(error, "the property spins did not finish within 3s");
    let error = runtime.step(1, 10).unwrap_err();
    assert_eq!(
        error,
        "the JavaScript engine stopped after an earlier error"
    );
}

#[test]
fn a_specification_that_never_finishes_loading_is_stopped() {
    let error = load_with_short_limit(
        "function again() { return Promise.resolve().then(again); }\nawait again();\n",
    )
    .err()
    .unwrap();
    assert_eq!(error, "the specification did not finish within 3s");
}

#[test]
fn a_specification_cannot_reach_node() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("broken.js"), "const = 1;\n").unwrap();
    let spec = spec_in(
        dir.path(),
        "spec.js",
        "import { action } from \"ui-prop-tester\";\n\
         const failure = await import(\"./broken.js\").catch((error) => error);\n\
         const reach = (value) => { try { return value.constructor.constructor(\"return typeof process\")(); } catch { return \"undefined\"; } };\n\
         const module = import(\"ui-prop-tester/fake\");\n\
         const seen = [globalThis, console, console.log, __uiPropTesterNative.below, module, failure].map(reach);\n\
         export const found = action({ kind: [...new Set(seen)].join() });\n",
    );
    let mut runtime = SpecRuntime::load(DriverKind::Terminal, Some(&spec), 1).unwrap();
    let offered = runtime.offered().unwrap();
    assert_eq!(offered[0]["kind"], "undefined");
}

#[test]
fn a_syntax_error_names_its_file_and_line() {
    let dir = tempfile::tempdir().unwrap();
    let spec = spec_in(
        dir.path(),
        "spec.js",
        "const fine = 1;\nexport const a = ;\n",
    );
    let error = SpecRuntime::load(DriverKind::Terminal, Some(&spec), 1)
        .err()
        .unwrap();
    assert!(
        error.starts_with("cannot load the specification: SyntaxError"),
        "{error}"
    );
    assert!(error.ends_with("spec.js:2:18"), "{error}");
}
