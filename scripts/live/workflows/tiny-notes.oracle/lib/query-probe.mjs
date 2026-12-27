import { appendFileSync } from "node:fs";
import { DatabaseSync, StatementSync } from "node:sqlite";

for (const [type, names] of [[StatementSync, ["all", "get", "iterate", "run"]], [DatabaseSync, ["exec"]]]) {
  for (const name of names) countCalls(type.prototype, name);
}

function countCalls(prototype, name) {
  const original = prototype[name];
  prototype[name] = function counted(...values) {
    appendFileSync(process.env.QUERY_LOG, ".");
    return original.apply(this, values);
  };
}
