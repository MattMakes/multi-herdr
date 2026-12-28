import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const SCRIPT = fileURLToPath(new URL("./bounded.pl", import.meta.url));

function requireRun({ error }) { if (error) throw error; }

export function runBounded(limitSeconds, command, options = {}) {
  const run = spawnSync("perl", [SCRIPT, String(limitSeconds), ...command], { encoding: "utf8", ...options });
  requireRun(run);
  return run;
}
