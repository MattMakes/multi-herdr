import assert from "node:assert/strict";
import { test } from "node:test";
import { crossParty, parseArgs } from "../../../../../skills/ddd-orchestrate/scripts/steps/ddd-contracts/lib.mjs";
import { isFilled, mergeEntry } from "../../../../../skills/ddd-orchestrate/scripts/steps/ddd-contracts/prefill.mjs";

const OPTIONS = {
  "--mode": { dest: "mode", choices: ["auto", "interactive"] },
  "--strict": { dest: "strict", flag: true },
  "--summary": { dest: "summary", flag: true },
};

function assertUsage(argv, message) {
  assert.throws(parseArgs.bind(undefined, argv, OPTIONS), { message });
}

function route(message, from, to, extra) {
  return { message, from, to, sync: true, via: "http", ...extra };
}

function flowWorkspace(steps) {
  return { connect: { flows: [{ id: "F1", steps }] } };
}

function messageRecord(id, producer, consumers, extra) {
  return {
    id, producer, consumers, kind: "query", pattern: null, payload: [], response_payload: [],
    delivery: "sync", idempotency: "", description: "", name: "", channels: [],
    flows: ["F1"], vias: ["http"], syncs: [true], source: "flow", ...extra,
  };
}

test("parseArgs resolves an abbreviated inline option", () => {
  assert.deepEqual(parseArgs(["--mo=auto", "--strict", "project"], OPTIONS), {
    help: false, ddd_dir: "project", mode: "auto", strict: true, summary: false,
  });
});

test("parseArgs reads a separated option value before the positional separator", () => {
  assert.deepEqual(parseArgs(["--mode", "interactive", "--", "--help"], OPTIONS), {
    help: false, ddd_dir: "--help", mode: "interactive", strict: false, summary: false,
  });
});

test("parseArgs returns immediately on help", () => {
  assert.deepEqual(parseArgs(["-h", "--bad"], OPTIONS), {
    help: true, ddd_dir: "ddd", mode: null, strict: false, summary: false,
  });
});

test("parseArgs rejects ambiguous option prefixes", () => {
  assertUsage(["--s"], "ambiguous option: --s could match --strict, --summary");
});

test("parseArgs rejects unknown options", () => {
  assertUsage(["--missing=test"], "unrecognized arguments: --missing=test");
});

test("parseArgs rejects values for flags", () => {
  assertUsage(["--strict=false"], "argument --strict: ignored explicit argument 'false'");
});

test("parseArgs rejects a missing option value before another option", () => {
  assertUsage(["--mode", "--strict"], "argument --mode: expected one argument");
});

test("parseArgs rejects an invalid choice", () => {
  assertUsage(["--mode=fast"], "argument --mode: invalid choice: 'fast' (choose from 'auto', 'interactive')");
});

test("parseArgs rejects extra positional paths", () => {
  assertUsage(["first", "second", "third"], "unrecognized arguments: second third");
});

test("crossParty adds a synchronous flow-only query", () => {
  const A = flowWorkspace([route("find", "caller", "catalog", { kind: "query" })]);
  const message = messageRecord("find", "caller", ["catalog"]);
  assert.deepEqual(crossParty(A), { xp: new Map([["find", message]]), inproc: new Map() });
});

test("crossParty places a shared deployable call in the in-process map", () => {
  const A = flowWorkspace([route("find", "caller", "catalog", { kind: "query" })]);
  A.organise = { deployables: [{ id: "app", contexts: ["caller", "catalog"] }] };
  const message = messageRecord("find", "caller", ["catalog"], { deployable: "app" });
  assert.deepEqual(crossParty(A), { xp: new Map(), inproc: new Map([["find", message]]) });
});

test("crossParty omits response and self-directed flow steps", () => {
  const A = flowWorkspace([route("self", "caller", "caller"), route("reply", "catalog", "caller", { kind: "response" })]);
  assert.deepEqual(crossParty(A), { xp: new Map(), inproc: new Map() });
});

test("crossParty keeps a shared-deployable call on the wire when the endpoint is an actor", () => {
  const A = flowWorkspace([route("find", "caller", "catalog", { kind: "query" })]);
  A.discover = { actors: [{ id: "caller" }] };
  A.organise = { deployables: [{ id: "app", contexts: ["caller", "catalog"] }] };
  assert.deepEqual(crossParty(A), {
    xp: new Map([["find", messageRecord("find", "caller", ["catalog"])]]), inproc: new Map(),
  });
});

test("isFilled treats a TODO-only array as unfilled", () => {
  assert.equal(isFilled(["", "TODO"]), false);
});

test("mergeEntry preserves filled prose and refreshes provenance", () => {
  const old = { description: "authored", provenance: { connect: "old" }, kind: "wrong", via: "http" };
  const draft = { description: "suggested", provenance: { connect: "new" }, kind: "query", via: "grpc" };
  assert.deepEqual(mergeEntry(old, draft), {
    description: "authored", provenance: { connect: "new" }, kind: "query", via: "http", channels: [{ via: "grpc" }],
  });
});
