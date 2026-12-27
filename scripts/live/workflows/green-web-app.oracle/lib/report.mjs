let failed = false;

export async function check(name, find) {
  const found = await find().catch((error) => error.message);
  if (found) failed = true;
  console.log(found ? `ORACLE ${name}: fail ${found}` : `ORACLE ${name}: pass`);
}

export function finish() {
  process.exitCode = failed ? 1 : 0;
}
