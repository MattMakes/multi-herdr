export default async function* reporter(events) {
  for await (const { type, data } of events) {
    if (type !== "test:pass" && type !== "test:fail") continue;
    if (data.details.type === "suite") continue;
    const passed = type === "test:pass" && data.skip === undefined && data.todo === undefined;
    const asserted = data.details.error?.cause?.code === "ERR_ASSERTION";
    yield `${JSON.stringify({ name: data.name, passed, asserted })}\n`;
  }
}
