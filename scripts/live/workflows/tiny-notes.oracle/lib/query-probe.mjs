import { appendFileSync } from "node:fs";
import { DatabaseSync, StatementSync } from "node:sqlite";

["all", "get", "iterate", "run"].forEach(countCalls, StatementSync.prototype);
["exec"].forEach(countCalls, DatabaseSync.prototype);

function countCalls(name) {
  const original = this[name];
  this[name] = function counted(...values) {
    appendFileSync(process.env.QUERY_LOG, ".");
    return original.apply(this, values);
  };
}
