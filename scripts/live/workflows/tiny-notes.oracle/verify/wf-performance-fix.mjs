import { checkAll, folders } from "../lib/oracle.mjs";
import { otherBody, tooManyQueries, tooSlow } from "../lib/speed.mjs";

await checkAll({
  "query-count": tooManyQueries.bind(undefined, folders),
  "list-time": tooSlow.bind(undefined, folders),
  "same-body": otherBody.bind(undefined, folders),
});
