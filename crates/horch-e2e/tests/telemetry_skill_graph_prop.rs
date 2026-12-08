#![cfg(unix)]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::Duration;

use horch_core::telemetry::skill_loads::SkillLoadRecord;
use horch_e2e::harness::{self, copy_tree, fixtures, Harness};
use serde_json::Value;

const NOW: &str = "2026-09-28T18:00:00Z";
const RANGE: &str = "from=2026-09-01T00:00:00Z&to=2026-09-29T00:00:00Z";
const ACTIONS: &str = "150";
const BROWSER_MISSING: &str = "no Chromium found";
const ENGINE_CRASH: &str = "Object already borrowed";
const ENGINE_ATTEMPTS: usize = 3;

const STEPS_SQL: &str = "PRAGMA foreign_keys = OFF;
INSERT INTO skill_steps (task_id, attempt, skill_id, step_id, status, recorded_at) VALUES
 ('T-1', 1, 'tdd', 'write-test', 'done', '2026-09-28T17:25:00Z'),
 ('T-1', 1, 'tdd', 'see-red', 'skipped', '2026-09-28T17:26:00Z'),
 ('T-2', 1, 'tdd', 'write-test', 'blocked', '2026-09-28T17:40:00Z');";

const LOADS: [(&str, &str, &str, &str); 3] = [
    ("2026-09-28T17:20:00Z", "tdd", "sonnet-1", "T-1"),
    ("2026-09-28T17:21:00Z", "check", "sonnet-1", "T-1"),
    ("2026-09-28T17:35:00Z", "tdd", "sonnet-2", "T-2"),
];

const CONTROL_PAGE: &str = r#"<!doctype html>
<html data-theme="dark"><head><meta charset="utf-8"><title>control</title>__HEAD__</head><body>
<nav id="nav"><button data-view="skill-graph" aria-pressed="true">Skill Graph</button></nav>
<button id="theme">Light</button>
<main><div id="view"><h1>Skill Graph</h1>
<div class="graph-modes"><button data-mode="teammate" aria-pressed="true">Teammate</button></div>
<form class="graph-picker"><input name="target" value="a"><datalist><option value="a"></option></datalist></form>
<div class="stack">__BODY__</div></div></main></body></html>"#;

const CLEAN_SVG: &str = r#"<svg class="graph" viewBox="0 0 100 50" width="100" height="50"><g class="graph-node"><rect x="0" y="0" width="20" height="10"/></g></svg>"#;
const EMPTY_SVG: &str = r#"<svg class="graph" viewBox="0 0 0 0" width="0" height="0"></svg>"#;

const SPEC: &str = r###"import { actions, always, eventually, extract, from, implies, integer } from "ui-prop-tester";
import { click, custom, defineAction, page, reload, wait } from "ui-prop-tester/browser";
import { scrolling as defaultScrolling } from "ui-prop-tester/browser/defaults";
export {
  noConsoleErrors,
  noHttpErrors,
  noUncaughtExceptions,
  noUnhandledRejections,
  navigation,
  waiting,
} from "ui-prop-tester/browser/defaults";

export const scrolling = defaultScrolling.weight(8);

export const ui = extract((state) => {
  const doc = state.document;
  const win = state.window;
  const params = new URL(state.url).searchParams;
  const view = doc.querySelector("#view");
  const settled = !!view && view.childElementCount > 0 && !view.hasAttribute("aria-busy");
  const urlView = params.get("view") || "overview";
  const urlMode = params.get("mode") || "teammate";
  const modeButton = doc.querySelector('#view .graph-modes [aria-pressed="true"]');
  const picker = doc.querySelector('#view .graph-picker input[name="target"]');
  const svg = doc.querySelector("#view svg.graph");
  const box = svg ? svg.getBoundingClientRect() : null;
  const viewBox = svg ? (svg.getAttribute("viewBox") || "").split(/\s+/).map(Number) : [];
  const nodeBoxes = svg ? [...svg.querySelectorAll(".graph-node rect")].map((rect) => rect.getBoundingClientRect()) : [];
  const chips = (label) => [...doc.querySelectorAll(`#view .chip-group[aria-label="${label}"] .chip`)].map((chip) => ({
    value: chip.dataset.value,
    pressed: chip.getAttribute("aria-pressed") === "true",
    count: Number(chip.textContent.trim().split(/\s+/).pop().replaceAll(",", "")),
  }));
  const pressed = (items) => items.filter((item) => item.pressed).map((item) => item.value);
  const countsAdd = (items) => {
    const all = items.find((item) => item.value === "");
    return !all || items.filter((item) => item.value !== "").reduce((sum, item) => sum + item.count, 0) === all.count;
  };
  const severity = chips("Severity");
  const category = chips("Category");
  const prose = view ? view.cloneNode(true) : null;
  if (prose) {
    for (const el of prose.querySelectorAll('.step-table, .trigger-list, .topic-list, .skill-intent, .finding-list, .scene-goal, [aria-label="skill-graph-gaps table"] td:last-child')) el.remove();
  }
  const visible = prose ? prose.textContent : "";
  const badText = (visible.match(/\bNaN\b|\bundefined\b|\[object Object\]|\bInfinity\b/) || [null])[0];
  const theme = doc.documentElement.dataset.theme;
  const stored = win.localStorage.getItem("horch.telemetry.theme");
  const themeButton = doc.querySelector("#theme");
  const names = [...doc.querySelectorAll("#view datalist option")].map((option) => option.value);
  const signature = JSON.stringify([
    urlView,
    modeButton ? modeButton.dataset.mode : null,
    picker ? picker.value : null,
    pressed(severity),
    pressed(category),
  ]);
  const stash = win.sessionStorage.getItem("prop.reload");
  const reload = stash ? JSON.parse(stash) : null;
  const navType = win.performance.getEntriesByType("navigation")[0];
  const checkable = !!reload && settled && reload.href === state.url && !!navType && navType.type === "reload";
  return {
    settled,
    onGraph: urlView === "skill-graph",
    urlView,
    urlMode,
    urlTarget: params.get(urlMode) || "",
    urlSeverity: params.get("severity") || "",
    urlGap: params.get("gap") || "",
    navPressed: (doc.querySelector('#nav [aria-pressed="true"]') || { dataset: {} }).dataset.view || null,
    heading: (doc.querySelector("#view h1") || { textContent: null }).textContent,
    failed: !!doc.querySelector("#view .load-state .form-error"),
    shownMode: modeButton ? modeButton.dataset.mode : null,
    hasPicker: !!picker,
    pickerValue: picker ? picker.value : null,
    booted: !!doc.querySelector("#nav") && doc.querySelector("#nav").childElementCount > 0,
    nameCount: names.length,
    firstName: names.length > 0 ? names[0] : null,
    nameListed: !!picker && names.includes(picker.value),
    hasSvg: !!svg,
    svgWide: !!box && box.width > 0 && box.height > 0,
    viewBoxOk: viewBox.length === 4 && viewBox.every(Number.isFinite) && viewBox[2] > 0 && viewBox[3] > 0,
    nodeCount: nodeBoxes.length,
    nodesSized: nodeBoxes.every((rect) => rect.width > 0 && rect.height > 0),
    noLinksNote: !!doc.querySelector("#view .stack .note") && /links no skills/.test(doc.querySelector("#view .stack").textContent),
    severityPressed: pressed(severity),
    categoryPressed: pressed(category),
    severityValues: severity.map((item) => item.value),
    categoryValues: category.map((item) => item.value),
    severityAdds: countsAdd(severity),
    categoryAdds: countsAdd(category),
    tableSeverities: [...new Set([...doc.querySelectorAll("#view tr[data-row=\"pivot\"] .severity")].map((el) => el.textContent.trim()))],
    badText,
    injected: !!doc.getElementById("xss-probe"),
    theme,
    themeStored: stored,
    themeLabel: themeButton ? themeButton.textContent : null,
    signature,
    restoreCheckable: checkable,
    restoreSame: checkable && reload.sig === signature,
  };
});

export const categories = extract((state) => {
  const doc = state.document;
  const classify = (candidate) => {
    const el = doc.elementFromPoint(candidate.point.x, candidate.point.y);
    if (!el) return "other";
    if (el.closest("#nav")) return "nav";
    if (el.closest("#theme")) return "theme";
    if (el.closest(".graph-modes")) return "mode";
    if (el.closest('.graph-node[data-action="pivot"]')) return "node";
    if (el.closest('tr[data-row="pivot"]')) return "row";
    if (el.closest(".chip")) return "chip";
    return "other";
  };
  return state.clickables.map(classify);
});

const settledGraph = () => ui.current.onGraph && ui.current.settled;
const named = () => ui.current.shownMode === "teammate" || ui.current.shownMode === "skill";

export const appBoots = always(
  implies(() => !ui.current.booted, eventually(() => ui.current.booted).within(30, "seconds")),
);
export const graphViewSettles = always(
  implies(() => ui.current.booted && !ui.current.settled, eventually(() => ui.current.settled).within(20, "seconds")),
);
export const graphNeverShowsALoadError = always(implies(settledGraph, () => !ui.current.failed));
export const graphChromeMatchesTheUrl = always(
  implies(settledGraph, () => ui.current.heading === "Skill Graph" && ui.current.navPressed === "skill-graph" && ui.current.shownMode === ui.current.urlMode),
);
export const pickerShowsTheUrlSelection = always(
  implies(
    () => settledGraph() && named() && ui.current.hasPicker && ui.current.nameCount > 0,
    () => ui.current.pickerValue === (ui.current.urlTarget || ui.current.firstName),
  ),
);
export const namedModesDrawAGraph = always(
  implies(
    () => settledGraph() && named() && ui.current.nameListed,
    () => (ui.current.hasSvg && ui.current.svgWide && ui.current.nodeCount > 0) || ui.current.noLinksNote,
  ),
);
export const everySvgIsWellFormed = always(
  implies(() => ui.current.hasSvg, () => ui.current.svgWide && ui.current.viewBoxOk && ui.current.nodesSized),
);
export const noNaNOrUndefinedText = always(implies(settledGraph, () => ui.current.badText === null));
export const noMarkupInjectedByFilterText = always(() => !ui.current.injected);
export const gapFiltersMatchTheUrl = always(
  implies(
    () => settledGraph() && ui.current.shownMode === "gaps" && ui.current.severityValues.length > 0,
    () =>
      ui.current.severityAdds &&
      ui.current.categoryAdds &&
      ui.current.severityPressed.join() === ui.current.urlSeverity &&
      (ui.current.categoryPressed.join() === ui.current.urlGap || !ui.current.categoryValues.includes(ui.current.urlGap)) &&
      ui.current.tableSeverities.every((label) => !ui.current.urlSeverity || label === ui.current.urlSeverity),
  ),
);
export const themeIsConsistent = always(
  implies(
    () => ui.current.settled,
    () =>
      (ui.current.theme === "dark" || ui.current.theme === "light") &&
      ui.current.theme === (ui.current.themeStored === "light" ? "light" : "dark") &&
      ui.current.themeLabel === (ui.current.theme === "dark" ? "Light" : "Dark"),
  ),
);
export const reloadRestoresTheSelection = always(implies(() => ui.current.restoreCheckable, () => ui.current.restoreSame));

const ofKind = (kind) =>
  actions(() => page.current.clickables.filter((_, index) => categories.current[index] === kind).map((candidate) => click(candidate)));

export const switchViews = ofKind("nav").weight(20);
export const switchModes = ofKind("mode").weight(40);
export const pivotOnNodes = ofKind("node").weight(40);
export const pivotOnRows = ofKind("row").weight(20);
export const toggleGapFilters = ofKind("chip").weight(40);
export const toggleTheme = ofKind("theme").weight(10);

defineAction("pickName", async ({ document, args }) => {
  const input = document.querySelector('#view .graph-picker input[name="target"]');
  const options = [...document.querySelectorAll("#view datalist option")];
  if (!input || options.length === 0) return;
  input.value = options[args.index % options.length].value;
  input.form.requestSubmit();
});

defineAction("bringIntoView", async ({ document, args }) => {
  const found = document.querySelectorAll(args.selector);
  if (found.length > 0) found[args.index % found.length].scrollIntoView({ block: "center" });
});

defineAction("searchGaps", async ({ document, args }) => {
  const input = document.querySelector('#view form[data-action="gap-search"] input[name="q"]');
  if (!input) return;
  input.value = args.text;
  input.form.requestSubmit();
});

defineAction("reloadKeepingSignature", async ({ window, cells }) => {
  window.sessionStorage.setItem("prop.reload", JSON.stringify({ href: window.location.href, sig: cells.ui.signature }));
  window.location.reload();
});

const SEARCHES = ["", "skill", "high", "zzz-no-match", "<i id=\"xss-probe\">x</i>", "\"quoted\" & 'single'", "ünï cödé 😀", "  padded  ", "x".repeat(300)];

export const pickFromTheList = custom("pickName", { index: integer(0, 5000) })
  .when(() => settledGraph() && named() && ui.current.hasPicker && ui.current.nameCount > 0)
  .weight(40);
export const searchTheGaps = custom("searchGaps", { text: from(SEARCHES) })
  .when(() => settledGraph() && ui.current.shownMode === "gaps")
  .weight(20);
const TARGETS = ['.graph-node[data-action="pivot"]', ".chip", 'tr[data-row="pivot"]', ".graph-modes", ".graph-picker", ".gap-filters"];
export const bringTargetsIntoView = custom("bringIntoView", { selector: from(TARGETS), index: integer(0, 60) })
  .when(settledGraph)
  .weight(40);
export const reloadTheUrl = custom("reloadKeepingSignature", {}).when(() => ui.current.settled).weight(8);
export const waitForTheView = wait(300).when(() => !ui.current.settled).weight(500);
export const retryAnAppThatNeverBooted = reload().when(() => !ui.current.booted).weight(100);
"###;

struct Collector {
    child: Child,
}

impl Collector {
    fn start(h: &Harness) -> Collector {
        let child = h
            .horch(&["telemetry"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("starting horch telemetry");
        Collector { child }
    }
}

impl Drop for Collector {
    fn drop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(None)) {
            return;
        }
        let pid = self.child.id();
        if let Some(started) = horch_core::procid::start_time(pid) {
            horch_core::procid::signal_same(pid, started, libc::SIGTERM);
        }
        let _ = self.child.wait();
    }
}

struct Served {
    _collector: Collector,
    port: u16,
}

#[derive(Clone, Copy, PartialEq)]
enum Fixture {
    Empty,
    Seeded,
}

fn get_json(port: u16, path: &str) -> Option<Value> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .ok()?;
    write!(
        stream,
        "GET {path} HTTP/1.0\r\nHost: 127.0.0.1:{port}\r\n\r\n"
    )
    .ok()?;
    let mut text = String::new();
    stream.read_to_string(&mut text).ok()?;
    let (head, body) = text.split_once("\r\n\r\n")?;
    if head.split(' ').nth(1) != Some("200") {
        return None;
    }
    serde_json::from_str(body).ok()
}

fn count(summary: &Value, key: &str) -> u64 {
    summary[key].as_u64().unwrap_or(0)
}

fn is_ready(summary: &Value, fixture: Fixture) -> bool {
    match fixture {
        Fixture::Empty => count(summary, "skills") > 0,
        Fixture::Seeded => ["sessions", "loads", "step_reports"]
            .iter()
            .all(|key| count(summary, key) > 0),
    }
}

fn seed_sessions(h: &Harness) {
    let f = fixtures();
    copy_tree(&f.join("claude"), &h.home.join(".claude/projects"));
    copy_tree(&f.join("codex/sessions"), &h.home.join(".codex/sessions"));
    copy_tree(&f.join("pi/sessions"), &h.home.join(".pi/agent/sessions"));
    for ledger in ["-work-alpha.json", "-work-beta.json"] {
        let text = std::fs::read_to_string(f.join("ledgers").join(ledger)).unwrap();
        let text = text.replace("{STATE}", &h.state.to_string_lossy());
        std::fs::write(h.state.join(ledger), text).unwrap();
    }
}

fn seed_loads(h: &Harness) {
    for (ts, skill, role, task) in LOADS {
        let row = SkillLoadRecord {
            ts: ts.into(),
            skill: skill.into(),
            file: "SKILL.md".into(),
            source: "skills_read".into(),
            role: Some(role.into()),
            persona: Some("sonnet".into()),
            task_id: Some(task.into()),
            ..SkillLoadRecord::default()
        };
        horch_core::telemetry::skill_loads::append(&h.state, &row).unwrap();
    }
}

fn seed_steps(db: &Path) {
    let store = horch_core::taskledger::store::Store::open(db).expect("opening the scratch ledger");
    store
        .conn()
        .execute_batch(STEPS_SQL)
        .expect("seeding skill_steps");
}

fn world(name: &str, fixture: Fixture) -> Harness {
    let mut h = Harness::new(name);
    let db = h.root.join("ledger.sqlite3");
    h.set("HORCH_NOW", NOW);
    h.set("HORCH_LEDGER_DB", db.to_string_lossy());
    h.set(
        "HORCH_QUOTA_FILE",
        fixtures().join("quota/all-ok.json").to_string_lossy(),
    );
    if fixture == Fixture::Seeded {
        seed_sessions(&h);
        seed_loads(&h);
        seed_steps(&db);
    }
    h
}

fn serve(h: &Harness, fixture: Fixture) -> Served {
    let collector = Collector::start(h);
    let file = h.state.join("telemetry/server.json");
    let info: Value = harness::wait_for("telemetry/server.json", || {
        serde_json::from_str(&std::fs::read_to_string(&file).ok()?).ok()
    });
    let port = u16::try_from(info["port"].as_u64().unwrap()).unwrap();
    harness::wait_for("a snapshot after 1 tick", || {
        let body = get_json(port, "/api/snapshot")?;
        (body["server"]["tick_count"].as_u64()? >= 1).then_some(())
    });
    let path = format!("/api/skill-graph/summary?{RANGE}");
    let summary = harness::wait_for("a skill graph summary with the fixture counted", || {
        get_json(port, &path).filter(|summary| is_ready(summary, fixture))
    });
    if fixture == Fixture::Empty {
        assert_eq!(count(&summary, "sessions"), 0, "{summary:#}");
        assert_eq!(count(&summary, "loads"), 0, "{summary:#}");
    }
    Served {
        _collector: collector,
        port,
    }
}

fn browser_tests_enabled() -> bool {
    let skipped = std::env::var_os("CI").is_some()
        && std::env::var("UI_PROP_TESTER_BROWSER_TESTS").as_deref() != Ok("1");
    if skipped {
        eprintln!("skipping the browser test: CI is set and UI_PROP_TESTER_BROWSER_TESTS is not 1");
    }
    !skipped
}

fn tester_bin() -> PathBuf {
    let path = Harness::horch_bin().with_file_name("ui-prop-tester");
    assert!(
        path.is_file(),
        "{} is not built; run `cargo build --workspace --bins` first",
        path.display()
    );
    path
}

fn write_spec(h: &Harness) -> PathBuf {
    let path = h.root.join("skill-graph.spec.js");
    std::fs::write(&path, SPEC).unwrap();
    path
}

struct Walk<'a> {
    h: &'a Harness,
    spec: &'a Path,
    origin: String,
    seed: u32,
    actions: &'a str,
}

fn trace_of(walk: &Walk) -> PathBuf {
    walk.h.root.join(format!("walk-{}.trace", walk.seed))
}

fn tester(walk: &Walk) -> Command {
    let mut cmd = Command::new(tester_bin());
    cmd.args([
        "browser",
        "test",
        "--headless",
        "--seed",
        &walk.seed.to_string(),
    ])
    .args(["--actions-max", walk.actions, "--specification"])
    .arg(walk.spec)
    .arg("--output-path")
    .arg(trace_of(walk))
    .arg("--output-path-overwrite")
    .arg(&walk.origin)
    .env("HORCH_LEDGER_DB", walk.h.root.join("tester-ledger.sqlite3"))
    .stdin(Stdio::null());
    cmd
}

fn crashed_in_engine(out: &Output) -> bool {
    out.status.code().is_none() && String::from_utf8_lossy(&out.stderr).contains(ENGINE_CRASH)
}

fn run_walk(walk: &Walk) -> Option<Output> {
    for attempt in 1..=ENGINE_ATTEMPTS {
        let out = tester(walk).output().expect("running ui-prop-tester");
        if String::from_utf8_lossy(&out.stderr).contains(BROWSER_MISSING) {
            eprintln!("skipping the browser test: {BROWSER_MISSING}");
            return None;
        }
        if !crashed_in_engine(&out) {
            return Some(out);
        }
        eprintln!(
            "attempt {attempt}: the tool's JavaScript engine crashed before the first action"
        );
    }
    panic!(
        "the tool's JavaScript engine crashed in {ENGINE_ATTEMPTS} attempts of seed {}",
        walk.seed
    );
}

fn report(out: &Output) -> String {
    format!(
        "exit {:?}\n{}\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn assert_clean(walk: &Walk, out: &Output) {
    assert_eq!(
        out.status.code(),
        Some(0),
        "seed {} from {}: {}\ntrace {} (HORCH_E2E_KEEP=1 keeps it)",
        walk.seed,
        walk.origin,
        report(out),
        trace_of(walk).display()
    );
    let text = report(out);
    assert!(text.contains("no violations"), "{text}");
    assert!(
        text.contains(&format!("{} actions", walk.actions)),
        "{text}"
    );
}

fn walk_both_starts(name: &str, fixture: Fixture, seeds: [u32; 2]) {
    if !browser_tests_enabled() {
        return;
    }
    let h = world(name, fixture);
    let served = serve(&h, fixture);
    let spec = write_spec(&h);
    let base = format!("http://127.0.0.1:{}", served.port);
    let deep = "view=skill-graph&mode=gaps&severity=high&gap=unlinked_skill";
    let origins = [
        format!("{base}/?{RANGE}"),
        format!("{base}/?{deep}&{RANGE}"),
    ];
    for (seed, origin) in seeds.into_iter().zip(origins) {
        let walk = Walk {
            h: &h,
            spec: &spec,
            origin,
            seed,
            actions: ACTIONS,
        };
        let Some(out) = run_walk(&walk) else { return };
        assert_clean(&walk, &out);
    }
}

#[test]
fn random_walks_of_the_skill_graph_hold_with_no_sessions_loads_or_steps() {
    walk_both_starts("sgp-empty", Fixture::Empty, [1, 2]);
}

#[test]
fn random_walks_of_the_skill_graph_hold_with_sessions_loads_and_step_reports() {
    walk_both_starts("sgp-seeded", Fixture::Seeded, [3, 4]);
}

fn control_origin(h: &Harness, head: &str, body: &str) -> String {
    let page = CONTROL_PAGE
        .replace("__HEAD__", head)
        .replace("__BODY__", body);
    let path = h.root.join("control.html");
    std::fs::write(&path, page).unwrap();
    format!("file://{}?view=skill-graph", path.display())
}

fn broken_pages() -> [(&'static str, &'static str, &'static str, &'static str); 4] {
    [
        ("", CLEAN_SVG, "no violations", "a clean page"),
        (
            "",
            "<p>Load rate NaN%</p>",
            "noNaNOrUndefinedText",
            "NaN text",
        ),
        ("", EMPTY_SVG, "everySvgIsWellFormed", "a zero-size svg"),
        (
            "<script>console.error('boom')</script>",
            CLEAN_SVG,
            "noConsoleErrors",
            "a console error",
        ),
    ]
}

#[test]
fn the_specification_flags_a_page_that_breaks_one_of_its_rules() {
    if !browser_tests_enabled() {
        return;
    }
    let h = Harness::new("sgp-control");
    let spec = write_spec(&h);
    for (seed, (head, body, expected, what)) in (11..).zip(broken_pages()) {
        let walk = Walk {
            h: &h,
            spec: &spec,
            origin: control_origin(&h, head, body),
            seed,
            actions: "5",
        };
        let Some(out) = run_walk(&walk) else { return };
        let text = report(&out);
        let code = if expected == "no violations" { 0 } else { 2 };
        assert_eq!(out.status.code(), Some(code), "{what}: {text}");
        assert!(text.contains(expected), "{what}: {text}");
    }
}
