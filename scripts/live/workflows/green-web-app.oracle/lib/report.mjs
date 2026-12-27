let failed = false;

function messageOf(error) {
  return error.message;
}

export async function check(name, find) {
  const found = await find().catch(messageOf);
  failed ||= Boolean(found);
  console.log(`ORACLE ${name}: ${found ? `fail ${found}` : "pass"}`);
}

export function finish() {
  process.exitCode = failed ? 1 : 0;
}
