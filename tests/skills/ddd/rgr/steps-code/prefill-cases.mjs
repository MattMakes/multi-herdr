import fs from "node:fs";
import path from "node:path";
import { main } from "../../../../../skills/ddd-orchestrate/scripts/steps/ddd-code/prefill.mjs";
import { contextOf, dispose, editJson, hasField, listFiles, masked, remove, report, runMain, workspace, writeRootText } from "./harness.mjs";

const CODE = "09-code/code.json";
const FRESH = remove(CODE);

function bcOf(dec, id) {
  return dec.bounded_contexts.find(hasField.bind(undefined, "id", id));
}

function canvasOf(dfn, id) {
  return dfn.canvases.find(hasField.bind(undefined, "context", id));
}

function messageOf(conn, id) {
  return conn.messages.find(hasField.bind(undefined, "id", id));
}

function isNot(field, value, item) {
  return item[field] !== value;
}

const frontendHost = editJson("06-organise/organise.json", (org) => {
  org.deployables.push({ id: "web", name: "Web", kind: "frontend", contexts: [], hosts_runtime_of: ["subscriptions"] });
});

const billingInWarehouse = editJson("06-organise/organise.json", (org) => {
  org.deployables[0].contexts = ["subscriptions"];
  org.deployables[1].contexts.push("billing");
});

const eventSourced = editJson("04-strategize/strategize.json", (st) => {
  st.classifications[0].implementation_pattern = "event-sourced-domain-model";
});

const RICH_CONNECT = {
  messages: [
    { id: "recipe-details", kind: "query", producer: "fulfilment", consumers: ["subscriptions"], delivery: "sync", payload: ["recipeIds"] },
    { id: "charge-failed", kind: "event", producer: "stripe", consumers: ["billing"], delivery: "at-least-once" },
    { id: "charge-result", kind: "response", producer: "stripe", consumers: ["billing"] },
  ],
  flow: { id: "F2", steps: [
    { seq: 1, from: "fulfilment", to: "courier", message: "ship-label", kind: "command" },
    { seq: 2, from: "courier", to: "fulfilment", message: "label-ready", kind: "response" },
  ] },
  parties: [{ id: "bank", kind: "external-system", name: "Bank" }, { id: "ops", kind: "actor", name: "Ops" }],
  concerns: [{ id: "CC9", severity: "high", text: "billing waits on stripe", contexts: ["billing"] }],
};

function enrichConnect(rich, conn) {
  conn.messages.push(...rich.messages);
  conn.flows.push(rich.flow);
  conn.parties = rich.parties;
  conn.coupling_concerns = rich.concerns;
}

const richMessages = editJson("05-connect/connect.json", enrichConnect.bind(undefined, RICH_CONNECT));

const canvasEdges = editJson("08-define/define.json", (dfn) => {
  canvasOf(dfn, "fulfilment").outbound.push({ collaborator: "subscriptions", relationship: "published-language", messages: [
    { id: "box-shipped", kind: "event", payload: ["boxId"] },
  ] });
  canvasOf(dfn, "fulfilment").inbound.push({ collaborator: "courier", relationship: "conformist", messages: [
    { id: "delivered", kind: "event", payload: ["boxId"] }, { id: "ack", kind: "response" },
  ] });
  dfn.quality_attributes.push({ context: "system", attribute: "availability", requirement: "99.5%", priority: "medium" });
});

const codeNotes = editJson("03-decompose/decompose.json", (dec) => {
  dec.notes_for_downstream = [
    { id: "N1", text: "billing must stay a transaction script", for: ["code"], kind: "decision" },
    { id: "N2", text: "Use one database for all", for: ["code"] },
    { id: "N3", text: "not for code", for: ["define"] },
  ];
});

const stackReadme = writeRootText("README.md", "We build it in Python with FastAPI, maybe Django. Some Go later.\n");

const RICH = [FRESH, frontendHost, billingInWarehouse, eventSourced, richMessages, canvasEdges, codeNotes, stackReadme];

const noCandidates = [
  FRESH,
  editJson("03-decompose/decompose.json", (dec) => { bcOf(dec, "subscriptions").owns_aggregates = []; }),
  editJson("02-discover/discover.json", (disc) => { disc.aggregate_candidates = disc.aggregate_candidates.filter(isNot.bind(undefined, "id", "subscription")); }),
];

function setTransactionScript(service) {
  service.handled_by = "transaction-script";
}

const looseDesign = [
  editJson("03-decompose/decompose.json", (dec) => {
    bcOf(dec, "subscriptions").subdomains.push("billing");
  }),
  editJson("04-strategize/strategize.json", (st) => {
    delete st.classifications[2].implementation_pattern;
  }),
  editJson("06-organise/organise.json", (org) => {
    org.deployables[1].contexts = [];
  }),
  editJson("05-connect/connect.json", (conn) => {
    conn.flows[0].steps[0].via = "grpc";
  }),
];

const allTransactionScripts = editJson(CODE, (code) => {
  contextOf(code, "subscriptions").application_services.forEach(setTransactionScript);
  code.deprecated = [{ collection: "aggregate_candidates", id: "subscription", reason: "veto" }];
});

const halfHandled = [
  FRESH,
  editJson("02-discover/discover.json", (disc) => { disc.aggregate_candidates[0].handles = ["start-subscription"]; }),
];

const previousDesign = editJson(CODE, (code) => {
  const c = contextOf(code, "billing");
  c.ports.push({ name: "StripeAcl", kind: "driven", description: "wraps Stripe" });
  c.adapters.push({ port: "BillingEventHandlers", implementation: "InProcessBillingEventConsumer" });
  c.read_models.push({ name: "Invoices", source_events: [] });
  c.also_compiled_into = ["web"];
  code.deprecated = [{ collection: "adapters", id: "HttpBillingController" }, { collection: "ports", id: "BillingCommands" }];
  code.open_questions.push({ id: "Q3", text: "taken id" });
});

const edgeSources = [
  FRESH,
  editJson("05-connect/connect.json", (conn) => {
    delete messageOf(conn, "week-charged").payload;
    conn.messages.push({ id: "box-packed", kind: "event", producer: "fulfilment", consumers: ["subscriptions"], delivery: "exactly-once" });
    conn.flows.push({ id: "F3", steps: [{ seq: 1, from: "billing", to: "subscriptions", message: "refund-requested", kind: "command" }] });
    conn.integration_patterns.push({ relationship: "R3", mechanism: "async-events" });
    conn.messages.push({ id: "menu-published", kind: "event", producer: "subscriptions", consumers: ["fulfilment"] });
  }),
  editJson("03-decompose/decompose.json", (dec) => {
    dec.relationships.push({ id: "R3", upstream: "subscriptions", downstream: "fulfilment", pattern: "conformist" });
  }),
  editJson("08-define/define.json", (dfn) => {
    canvasOf(dfn, "subscriptions").outbound.push({ collaborator: "fulfilment", messages: [{ id: "meals-chosen", kind: "event" }] });
    canvasOf(dfn, "billing").outbound.push({ collaborator: "fulfilment", messages: [{ id: "week-charged", kind: "event", payload: ["week"] }] });
  }),
];

const emitsOnlyCandidate = editJson("02-discover/discover.json", (disc) => {
  disc.aggregate_candidates.push({ id: "ledger", name: "Ledger (money) — the books", handles: [], emits: ["week-charged"] });
});

const takenQuestionId = editJson(CODE, (code) => {
  delete code.language;
  code.open_questions = [{ id: "Q2", text: "taken" }];
});

const noContexts = editJson("03-decompose/decompose.json", (dec) => { dec.bounded_contexts = []; });

function rootTextEntry([rel, text]) {
  return writeRootText(rel, text);
}

function detectFiles(files) {
  return Object.entries(files).map(rootTextEntry);
}

const DETECTS = {
  node: { "package.json": JSON.stringify({ dependencies: { "@nestjs/core": "1", "@prisma/client": "1", kafkajs: "1" }, devDependencies: { vitest: "1" } }), "tsconfig.json": "{}" },
  "node-plain": { "package.json": "{}" },
  python: { "pyproject.toml": "fastapi\nsqlalchemy\naiokafka\npytest\n" },
  "python-bare": { "requirements.txt": "requests\n" },
  go: { "go.mod": "module x\nrequire github.com/gin-gonic/gin v1\nrequire gorm.io/gorm v1\nrequire github.com/stretchr/testify v1\n" },
  "go-plain": { "go.mod": "module x\n" },
  kotlin: { "build.gradle.kts": "plugins { kotlin(\"jvm\") }\nspring-boot\nspring-boot-starter-data-jpa\nspring-kafka\nkotest\n" },
  java: { "pom.xml": "<x>quarkus</x>" },
  csharp: { "Api.csproj": "<Project Sdk=\"Microsoft.NET.Sdk.Web\"><PackageReference Include=\"Microsoft.EntityFrameworkCore\"/><PackageReference Include=\"MassTransit\"/><PackageReference Include=\"xunit\"/></Project>" },
  "csharp-sln": { "App.sln": "" },
};

function detectCase([name, files]) {
  return { name: `detect-${name}`, edits: detectFiles(files), flags: ["--detect"] };
}

function languageCase(language) {
  return { name: `skeleton-fresh-${language}`, edits: [FRESH], flags: ["--skeleton", "--language", language] };
}

function richLanguageCase(language) {
  return { name: `skeleton-rich-${language}`, edits: RICH, flags: ["--skeleton", "--language", language] };
}

const LANGUAGES = ["python", "go", "java", "kotlin", "csharp", "ruby", "javascript"];

export const PREFILL_CASES = [
  { name: "help", edits: [], argv: () => ["--help"] },
  { name: "bad-format", edits: [], flags: ["--format", "xml"] },
  { name: "not-a-dir", edits: [], argv: (ddd) => [path.join(ddd, "nope")] },
  { name: "missing-discover", edits: [remove("02-discover"), remove("03-decompose")] },
  { name: "context-unknown", edits: [], flags: ["--context", "ghost"] },
  { name: "default", edits: [], files: true },
  { name: "default-stale-brief", edits: [writeRootText("ddd/09-code/.prefill/old.md", "old\n")], files: true },
  { name: "context-print", edits: [writeRootText("ddd/09-code/.prefill/old.md", "old\n")], flags: ["--context", "billing", "--print"], files: true },
  { name: "print-all", edits: [], flags: ["--print"] },
  { name: "format-json", edits: [], flags: ["--format", "json"] },
  { name: "format-json-context", edits: [], flags: ["--format", "json", "--context", "fulfilment"] },
  { name: "detect-none", edits: [], flags: ["--detect"] },
  ...Object.entries(DETECTS).map(detectCase),
  { name: "skeleton", edits: [], flags: ["--skeleton"] },
  { name: "skeleton-previous-design", edits: [previousDesign, frontendHost], flags: ["--skeleton"] },
  { name: "skeleton-fresh", edits: [FRESH], flags: ["--skeleton", "--mode", "interactive"] },
  { name: "skeleton-fresh-flags", edits: [FRESH], flags: ["--skeleton", "--language", "typescript", "--framework", "hono", "--db", "sqlite"] },
  ...LANGUAGES.map(languageCase),
  { name: "skeleton-rich", edits: RICH, flags: ["--skeleton"] },
  ...["csharp", "java", "go", "typescript"].map(richLanguageCase),
  { name: "skeleton-rich-detected", edits: [...RICH, ...detectFiles(DETECTS.node)], flags: ["--skeleton"] },
  { name: "rich-default", edits: RICH, files: true },
  { name: "rich-format-json", edits: RICH, flags: ["--format", "json"] },
  { name: "skeleton-no-candidates", edits: noCandidates, flags: ["--skeleton"] },
  { name: "skeleton-all-transaction-scripts", edits: [allTransactionScripts], flags: ["--skeleton"] },
  { name: "skeleton-half-handled", edits: halfHandled, flags: ["--skeleton"] },
  { name: "skeleton-edge-sources", edits: edgeSources, flags: ["--skeleton"] },
  { name: "edge-sources-json", edits: edgeSources, flags: ["--format", "json"] },
  { name: "emits-only-candidate", edits: [emitsOnlyCandidate], flags: ["--context", "billing", "--print"] },
  { name: "skeleton-taken-question-id", edits: [takenQuestionId], flags: ["--skeleton"] },
  { name: "skeleton-loose-design", edits: looseDesign, flags: ["--skeleton"] },
  { name: "no-contexts", edits: [noContexts] },
  { name: "out", edits: [], flags: ["--skeleton", "--out", "OUT"], out: true },
];

function outPath(root, flag) {
  return flag === "OUT" ? path.join(root, "out", "code.json") : flag;
}

function flagArgv(c, ddd, root) {
  return [ddd, ...(c.flags ?? []).map(outPath.bind(undefined, root))];
}

function argvOf(c, ddd, root) {
  return c.argv ? c.argv(ddd) : flagArgv(c, ddd, root);
}

function extraOf(c, ddd, root) {
  const briefs = c.files ? `--- .prefill\n${listFiles(path.join(ddd, "09-code", ".prefill"))}` : "";
  const written = c.out ? `--- out\n${fs.readFileSync(path.join(root, "out", "code.json"), "utf8")}` : "";
  return briefs + written;
}

async function prefillReport(c, root, ddd) {
  const result = await runMain(main, argvOf(c, ddd, root));
  return masked(report(result, extraOf(c, ddd, root)), root);
}

export async function runPrefillCase(c) {
  const { temp, root, ddd } = workspace(c.edits);
  const text = await prefillReport(c, root, ddd);
  dispose(temp);
  return text;
}
