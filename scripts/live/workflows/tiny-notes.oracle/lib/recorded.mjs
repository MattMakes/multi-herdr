import { readFileSync } from "node:fs";
import { isDeepStrictEqual } from "node:util";

const REQUESTS = JSON.parse(readFileSync(new URL("../recorded/requests.json", import.meta.url), "utf8"));

export async function recordedDifference(program) {
  const differences = await Array.fromAsync(REQUESTS, differenceOf.bind(undefined, program));
  return differences.filter(Boolean).join("; ");
}

async function differenceOf(program, request) {
  const found = await program.call(request.method, request.path, request.body);
  const isEqual = isDeepStrictEqual(found, { status: request.status, body: request.answer });
  return isEqual ? "" : `${request.method} ${request.path} gives ${found.status} ${JSON.stringify(found.body)}`;
}
