import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { checkAll, folders, oldTests } from "../lib/oracle.mjs";
import { tooManyQueries, tooSlow } from "../lib/speed.mjs";

const NOT_PRODUCT = /^(?:docs|public|tests?|scripts|bench[^/]*)\/|\.(?:test|bench)\./;
const JOBS = {
  "SQL": /\b(?:SELECT\s.+\sFROM|INSERT\s+INTO|DELETE\s+FROM)\b/s,
  "HTTP answers": /\b(?:writeHead|setHeader|statusCode)\b/,
  "page files": /\b(?:readFile|readFileSync|createReadStream)\b/,
};

function isProductModule(path) {
  return /\.m?js$/.test(path) && !NOT_PRODUCT.test(path);
}

function isJobOf(source, job) {
  return JOBS[job].test(source);
}

function moduleWithJobs(path) {
  const source = readFileSync(join(folders.product, path), "utf8");
  return { path, jobs: Object.keys(JOBS).filter(isJobOf.bind(undefined, source)) };
}

function mixesSqlWithOthers({ jobs }) {
  return jobs.length > 1 && jobs.includes("SQL");
}

function describeModule({ path, jobs }) {
  return `${path} has ${jobs.join(", ")}`;
}

function jobsOf(module) {
  return module.jobs;
}

async function unsplitModules() {
  const modules = readdirSync(folders.product, { recursive: true }).filter(isProductModule).map(moduleWithJobs);
  const missing = new Set(Object.keys(JOBS)).difference(new Set(modules.flatMap(jobsOf)));
  const absent = [...missing].join(" and ");
  return absent ? `no module has the job ${absent}` : modules.filter(mixesSqlWithOthers).map(describeModule).join("; ");
}

await checkAll({
  "query-count": tooManyQueries.bind(undefined, folders),
  "list-time": tooSlow.bind(undefined, folders),
  "module-split": unsplitModules,
  "old-tests": oldTests,
});
