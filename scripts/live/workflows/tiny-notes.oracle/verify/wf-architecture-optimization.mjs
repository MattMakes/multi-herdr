import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { oracle } from "../lib/oracle.mjs";
import { tooManyQueries, tooSlow } from "../lib/speed.mjs";

const PRODUCT_FILE = /^(?!(?:docs|public|tests?|scripts|bench[^/]*)\/)(?!.*\.(?:test|bench)\.).*\.m?js$/;
const JOBS = {
  "SQL": /\b(?:SELECT\s.+\sFROM|INSERT\s+INTO|DELETE\s+FROM)\b/s,
  "HTTP answers": /\b(?:writeHead|setHeader|statusCode)\b/,
  "page files": /\b(?:readFile|readFileSync|createReadStream)\b/,
};

function jobsOf(path) {
  const source = readFileSync(join(oracle.product, path), "utf8");
  return Object.keys(JOBS).filter((job) => JOBS[job].test(source));
}

async function unsplitModules() {
  const modules = readdirSync(oracle.product, { recursive: true }).filter((path) => PRODUCT_FILE.test(path));
  const jobs = modules.map((path) => ({ path, found: jobsOf(path) }));
  const missing = Object.keys(JOBS).filter((job) => !jobs.some(({ found }) => found.includes(job)));
  if (missing.length) return `no module has the job ${missing.join(" and ")}`;
  const mixed = jobs.filter(({ found }) => found.length > 1 && found.includes("SQL"));
  return mixed.map(({ path, found }) => `${path} has ${found.join(", ")}`).join("; ");
}

await oracle.check("query-count", () => tooManyQueries(oracle));
await oracle.check("list-time", () => tooSlow(oracle));
await oracle.check("module-split", unsplitModules);
await oracle.checkOldTests();
oracle.finish();
