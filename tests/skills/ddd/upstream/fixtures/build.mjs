import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { MEALKIT_DDD } from "../../paths.mjs";

export const STEPS = ["understand", "discover", "decompose", "strategize", "connect",
  "organise", "balance", "define", "code", "contracts"];
const FOLDER = Object.fromEntries(STEPS.map((s, i) => [s, `${String(i + 1).padStart(2, "0")}-${s}`]));

export const DANGLING_EVENT = "subscription-teleported";

export const FIXTURES = {
  mealkit(root) { void root; },

  "truncated-3"(root) {
    const ddd = path.join(root, "ddd");
    for (const step of STEPS.slice(3)) {
      fs.rmSync(path.join(ddd, FOLDER[step]), { recursive: true, force: true });
    }
    const mp = path.join(ddd, "manifest.json");
    const manifest = readJson(mp);
    for (const step of STEPS.slice(3)) manifest.steps[step] = { status: "pending" };
    writeJson(mp, manifest);
  },

  "broken-refs"(root) {
    const dp = path.join(root, "ddd", FOLDER.decompose, "decompose.json");
    const decompose = readJson(dp);
    const ctx = decompose.bounded_contexts?.[0] ?? decompose.contexts?.[0];
    if (!ctx || !Array.isArray(ctx.owns_events)) {
      throw new Error(`broken-refs: cannot find a bounded context with owns_events in ${dp}`);
    }
    ctx.owns_events.push(DANGLING_EVENT);
    writeJson(dp, decompose);
  },
};

export const FIXTURE_NAMES = Object.keys(FIXTURES);

export function materialise(name, destDir) {
  const mutate = FIXTURES[name];
  if (!mutate) throw new Error(`unknown fixture '${name}' (known: ${FIXTURE_NAMES.join(", ")})`);
  const root = path.join(destDir, name);
  fs.rmSync(root, { recursive: true, force: true });
  fs.cpSync(MEALKIT_DDD, path.join(root, "ddd"), { recursive: true });
  mutate(root);
  return root;
}

function readJson(p) {
  return JSON.parse(fs.readFileSync(p, "utf8"));
}

function writeJson(p, value) {
  fs.writeFileSync(p, JSON.stringify(value, null, 2) + "\n");
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const dest = process.argv[2];
  if (!dest) {
    console.error("usage: node build.mjs <destDir>");
    process.exit(2);
  }
  for (const name of FIXTURE_NAMES) console.log(materialise(name, path.resolve(dest)));
}
