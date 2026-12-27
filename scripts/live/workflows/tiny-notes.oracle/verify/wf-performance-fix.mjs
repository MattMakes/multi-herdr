import { oracle } from "../lib/oracle.mjs";
import { otherBody, tooManyQueries, tooSlow } from "../lib/speed.mjs";

await oracle.check("query-count", () => tooManyQueries(oracle));
await oracle.check("list-time", () => tooSlow(oracle));
await oracle.check("same-body", () => otherBody(oracle));
oracle.finish();
