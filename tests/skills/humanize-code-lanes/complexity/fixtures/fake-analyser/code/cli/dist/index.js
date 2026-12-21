const fs = require("fs");
const path = require("path");

const args = process.argv.slice(2);
const configAt = args.indexOf("--config");
const config = configAt < 0 ? { thresholds: {} } : JSON.parse(fs.readFileSync(args[configAt + 1], "utf8"));
const cyclomatic = config.thresholds.cyclomaticComplexity || { error: 10 };
const files = args.filter((arg) => arg.endsWith(".rs") || arg.endsWith(".js"));

if (files.some((file) => path.basename(file) === "crash.rs")) {
  process.stderr.write("fake analyser: cannot parse crash.rs\nsecond line\n");
  process.exit(1);
}

if (fs.existsSync("fake-output.json")) {
  const planned = JSON.parse(fs.readFileSync("fake-output.json", "utf8"));
  const filePath = path.resolve(files[0]);
  const violations = planned.violations.map((violation) => ({ ...violation, filePath }));
  process.stdout.write(JSON.stringify({ files: [{ filePath, functions: planned.functions }], summary: {}, violations }));
  process.exit(0);
}

const violations = files.reverse().flatMap((file) => [
  { functionName: "tidy", filePath: path.resolve(file), line: 20, metric: "maintainabilityIndex", value: 55.5, threshold: 60, severity: "warn" },
  { functionName: "tangle", filePath: path.resolve(file), line: 5, metric: "cyclomaticComplexity", value: 14, threshold: cyclomatic.error, severity: "error" },
]);
process.stdout.write(JSON.stringify({ files: [], summary: {}, violations }));
