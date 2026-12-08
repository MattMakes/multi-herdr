import path from "node:path";
import { main } from "../../../../../skills/ddd-orchestrate/scripts/steps/ddd-code/check.mjs";
import { contextOf, dispose, editJson, listFiles, masked, remove, report, runMain, workspace, writeText } from "./harness.mjs";
const CODE = "09-code/code.json";
const ORGANISE = "06-organise/organise.json";
const PLAN = "09-code/implementation-plan.md";
const LONG = "x ".repeat(120);

function editCode(change) {
  return editJson(CODE, change);
}

function changeContext(id, change, code) {
  change(contextOf(code, id));
}

function editContext(id, change) {
  return editCode(changeContext.bind(undefined, id, change));
}

function pushFrontend(hosts, org) {
  org.deployables.push({ id: "web", name: "Web", kind: "frontend", contexts: [], hosts_runtime_of: hosts });
}

function addFrontend(hosts) {
  return editJson(ORGANISE, pushFrontend.bind(undefined, hosts));
}

const seedPrefill = writeText("09-code/.prefill/billing.md", "# billing brief (seed)\n");

function isDriven(port) {
  return port.kind !== "driving";
}

function renamePublisher(port) {
  return port.name === "EventPublisher" ? { ...port, name: "Outbox" } : port;
}

function lacksPrefix(prefix, t) {
  return !t.invariant.startsWith(prefix);
}

function dropTests(c, prefix) {
  c.tests = c.tests.filter(lacksPrefix.bind(undefined, prefix));
}

function breakSubscriptionPorts(c) {
  c.ports = c.ports.filter(isDriven).map(renamePublisher);
  c.adapters.push({ port: "Ghost", implementation: "GhostAdapter" });
  dropTests(c, "contract:");
}

function breakBillingPorts(c) {
  c.ports.push({ name: "Ledger", kind: "driven" });
  dropTests(c, "idempotent:");
}

function aggregate(id, extra) {
  return {
    id, name: id, root_entity: id, invariants: ["inv"], commands: ["start-subscription"], events: [],
    state_transitions: ["a→b"], canvas_path: `ddd/09-code/subscriptions/aggregate-canvas-${id}.md`, ...extra,
  };
}

export const CHECK_CASES = [
  { name: "clean", edits: [] },
  { name: "clean-json", edits: [], flags: ["--json"] },
  { name: "help", edits: [], argv: () => ["--help"] },
  { name: "unknown-option", edits: [], flags: ["--bogus"] },
  { name: "missing-dir", edits: [], argv: (ddd) => [path.join(ddd, "nope")] },
  { name: "dir-is-file", edits: [], argv: (ddd) => [path.join(ddd, "manifest.json")] },
  { name: "missing-code", edits: [remove(CODE)] },
  { name: "code-not-dict", edits: [writeText(CODE, "[1]")] },
  { name: "envelope-not-lists", edits: [editCode((c) => { c.assumptions = "x"; delete c.open_questions; })] },
  {
    name: "envelope-auto-empty",
    edits: [editCode((c) => { c.assumptions = []; c.inputs = []; c.produced_at = "2000-01-01T00:00:00Z"; })],
  },
  { name: "envelope-bad-timestamp", edits: [editCode((c) => { c.produced_at = "yesterday"; c.mode = "interactive"; c.assumptions = []; })] },
  { name: "context-missing", edits: [editCode((c) => { c.contexts = c.contexts.filter((x) => x.context !== "fulfilment"); })] },
  {
    name: "context-paths",
    edits: [
      editContext("subscriptions", (c) => { c.design_path = "ddd/09-code/subscriptions/other.md"; }),
      editContext("billing", (c) => { c.module_path = ""; }),
      editContext("fulfilment", (c) => { c.module_path = "src/subscriptions"; }),
    ],
  },
  { name: "frontend-deployable", edits: [addFrontend([]), editContext("subscriptions", (c) => { c.deployable = "web"; })] },
  {
    name: "also-compiled-into-inside",
    edits: [
      addFrontend(["subscriptions"]),
      editContext("subscriptions", (c) => { c.also_compiled_into = ["web", "nope", "warehouse"]; c.module_path = "apps/app/src/subscriptions"; }),
    ],
  },
  {
    name: "also-compiled-into-shared",
    edits: [addFrontend(["subscriptions"]), editContext("billing", (c) => { c.also_compiled_into = ["web"]; c.module_path = "packages/billing/src"; })],
  },
  {
    name: "pattern-aggregates",
    edits: [
      editContext("subscriptions", (c) => { c.aggregates = []; }),
      editContext("billing", (c) => { c.aggregates = [aggregate("x", {})]; }),
    ],
  },
  {
    name: "services",
    edits: [
      editContext("subscriptions", (c) => { c.application_services.push({ name: "N", command: "nope" }); }),
      editContext("billing", (c) => { c.application_services.push({ name: "P", command: "pack-box" }); }),
      editContext("fulfilment", (c) => { c.application_services = []; }),
    ],
  },
  {
    name: "ports-adapters",
    edits: [
      editContext("subscriptions", breakSubscriptionPorts),
      editContext("billing", breakBillingPorts),
    ],
  },
  {
    name: "tbd-contract-tests",
    edits: [
      editContext("billing", (c) => { c.tests.push({ invariant: "contract: week-charged", test: "payload: TBD — ask ddd-connect" }); }),
      editContext("fulfilment", (c) => { c.tests.push({ invariant: "contract: box-packed", test: "payload: TBD - ask ddd-connect" }); }),
      editCode((c) => { c.open_questions.push({ id: "Q2", text: "payload of week-charged?" }); }),
    ],
  },
  { name: "read-model-unknown-event", edits: [editContext("subscriptions", (c) => { c.read_models[0].source_events.push("ghost-event"); })] },
  { name: "aggregate-duplicate", edits: [editContext("subscriptions", (c) => { c.aggregates.push({ ...c.aggregates[0] }); })] },
  {
    name: "aggregate-empty",
    edits: [editContext("subscriptions", (c) => {
      c.aggregates.push(aggregate("ghost", { canvas_path: "wrong.md", invariants: [], commands: [], state_transitions: [] }));
    })],
  },
  {
    name: "aggregate-boundaries",
    edits: [editContext("subscriptions", (c) => {
      c.aggregates[0].commands.push("pack-box", "unowned-cmd");
      c.aggregates[0].events.push("box-packed");
      c.aggregates[0].invariants.push("New invariant");
      c.ports = c.ports.filter((p) => p.name !== "SubscriptionRepository");
    })],
  },
  { name: "owned-command-unhandled", edits: [editContext("subscriptions", (c) => { c.aggregates[0].commands = ["start-subscription"]; })] },
  {
    name: "owned-command-transaction-script",
    edits: [editContext("subscriptions", (c) => {
      c.aggregates[0].commands = ["start-subscription"];
      c.application_services[1].handled_by = "transaction-script";
    })],
  },
  {
    name: "dropped-candidate",
    edits: [
      editContext("subscriptions", (c) => { c.aggregates = []; }),
      editCode((c) => { c.deprecated = [{ collection: "aggregate_candidates", id: "subscription", reason: "too thin" }]; }),
    ],
  },
  { name: "scaffold-generated-empty", edits: [editCode((c) => { c.scaffold = { generated: true, files: [] }; })] },
  { name: "scaffold-files-not-generated", edits: [editCode((c) => { c.scaffold = { generated: false, files: ["src/a.ts", "ddd/manifest.json"] }; })] },
  { name: "plan-path-wrong", edits: [editCode((c) => { c.handoff.plan_path = "plan.md"; })] },
  { name: "plan-missing", edits: [remove(PLAN)] },
  { name: "plan-weak", edits: [writeText(PLAN, "# Plan\n\n## Slice 1 billing first\nTODO\n\nfulfilment\n")] },
  { name: "plan-slice-body-core", edits: [writeText(PLAN, "# Plan hand-off\n\n## Slice 1 first\nstart with subscriptions\nbilling fulfilment\n")] },
  { name: "design-missing", edits: [remove("09-code/billing/design.md")] },
  { name: "design-weak", edits: [writeText("09-code/billing/design.md", "# Billing\n\nTBD\n")] },
  { name: "design-short", edits: [writeText("09-code/billing/design.md", `# Module layout\n${"y ".repeat(70)}\n`)] },
  {
    name: "consumer-exactly-once",
    edits: [
      editJson("05-connect/connect.json", (conn) => { conn.messages.find((m) => m.id === "week-charged").delivery = "exactly-once"; }),
      editContext("fulfilment", (c) => dropTests(c, "idempotent:")),
    ],
  },
  { name: "design-tbd-phrase", edits: [writeText("09-code/billing/design.md", `# Module layout\npayload: TBD — ask ddd-connect\n${LONG}\n`)] },
  { name: "glossary-missing", edits: [remove("glossary.md"), editCode((c) => { c.coined_terms = [{ term: "Lock" }]; })] },
  {
    name: "glossary-coined",
    edits: [
      writeText("glossary.md", "# G\n\n## Billing context\n**Lock** — x\n\n## Coined by ddd-code\n**Cutoff** — y\n**Stray** — z\n"),
      editCode((c) => { c.coined_terms = [{ term: "Lock" }, { term: "Cutoff", definition: "d", context: "subscriptions" }]; }),
    ],
  },
  { name: "strict-warnings", edits: [remove("09-code/billing/design.md")], flags: ["--strict"] },
  { name: "strict-warn-only", edits: [editContext("subscriptions", (c) => { c.aggregates[0].state_transitions = []; })], flags: ["--strict"] },
  { name: "warn-only-json", edits: [editContext("subscriptions", (c) => { c.aggregates[0].state_transitions = []; })], flags: ["--json"] },
  { name: "prefill-removed", edits: [seedPrefill], prefill: true },
  { name: "prefill-removed-json", edits: [seedPrefill], flags: ["--json"], prefill: true },
  { name: "prefill-kept", edits: [seedPrefill], flags: ["--keep-prefill"], prefill: true },
  { name: "prefill-kept-on-fail", edits: [seedPrefill, remove(PLAN)], prefill: true },
];

async function checkReport(c, root, ddd) {
  const argv = c.argv ? c.argv(ddd) : [ddd, ...(c.flags ?? [])];
  const result = await runMain(main, argv);
  const extra = c.prefill ? `--- .prefill\n${listFiles(path.join(ddd, "09-code", ".prefill"))}` : "";
  return masked(report(result, extra), root);
}

export async function runCheckCase(c) {
  const { temp, root, ddd } = workspace(c.edits);
  const text = await checkReport(c, root, ddd);
  dispose(temp);
  return text;
}
