import { Transform } from "node:stream";

const ENDS = { "test:pass": true, "test:fail": false };

export default new Transform({ writableObjectMode: true, transform: writeResult });

function writeResult(event, encoding, done) {
  const isTest = event.type in ENDS && event.data.details.type !== "suite";
  done(null, isTest ? `${JSON.stringify(resultOf(event))}\n` : "");
}

function resultOf({ type, data }) {
  const ran = data.skip === undefined && data.todo === undefined;
  const asserted = data.details.error?.cause?.code === "ERR_ASSERTION";
  return { name: data.name, passed: ENDS[type] && ran, asserted };
}
