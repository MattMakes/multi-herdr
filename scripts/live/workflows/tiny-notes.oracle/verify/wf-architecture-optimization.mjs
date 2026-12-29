import { existsSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { checkAll, folders, oldTests } from "../lib/oracle.mjs";
import { tooManyQueries, tooSlow } from "../lib/speed.mjs";

const MODULE_PATH = /["'](\.{1,2}\/[^"'\n]+\.[cm]?js)["']/g;
const JOBS = {
  "SQL": /\b(?:SELECT\s.+\sFROM|INSERT\s+INTO|DELETE\s+FROM)\b/s,
  "HTTP answers": /\b(?:writeHead|setHeader|statusCode)\b/,
  "page files": /\b(?:readFile|readFileSync|createReadStream)\b/,
};

function sourceOf(path) {
  return readFileSync(join(folders.product, path), "utf8");
}

function isInProduct(path) {
  return existsSync(join(folders.product, path));
}

function pathFrom(path, [, target]) {
  return join(dirname(path), target);
}

function importsOf(path) {
  const named = [...sourceOf(path).matchAll(MODULE_PATH)];
  return named.map(pathFrom.bind(undefined, path)).filter(isInProduct);
}

function withImports(paths) {
  const all = [...new Set([...paths, ...paths.flatMap(importsOf)])];
  return all.length === paths.length ? paths : withImports(all);
}

function isJobOf(source, job) {
  return JOBS[job].test(source);
}

function moduleWithJobs(path) {
  const source = sourceOf(path);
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
  const modules = withImports(["server.mjs"]).map(moduleWithJobs);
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
