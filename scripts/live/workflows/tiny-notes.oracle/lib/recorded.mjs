import { readFileSync } from "node:fs";
import { isDeepStrictEqual } from "node:util";

const REQUESTS = JSON.parse(readFileSync(new URL("../recorded/requests.json", import.meta.url), "utf8"));

export async function recordedDifference(program) {
  const wrong = [];
  for (const { method, path, body, status, answer } of REQUESTS) {
    const found = await program.call(method, path, body);
    if (!isDeepStrictEqual(found, { status, body: answer })) {
      wrong.push(`${method} ${path} gives ${found.status} ${JSON.stringify(found.body)}`);
    }
  }
  return wrong.join("; ");
}
