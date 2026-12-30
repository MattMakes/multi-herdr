let failed = false;

function faultOf(error) {
  return error?.message || error?.code || String(error) || "an error with no text";
}

export async function check(name, find) {
  const found = await Promise.try(find).catch(faultOf);
  failed ||= Boolean(found);
  console.log(`ORACLE ${name}: ${found ? `fail ${String(found).replace(/\s+/g, " ")}` : "pass"}`);
}

export function finish() {
  process.exitCode = failed ? 1 : 0;
}
