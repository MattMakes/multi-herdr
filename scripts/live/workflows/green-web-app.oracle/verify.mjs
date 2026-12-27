import { runCheckScript } from "./lib/app-server.mjs";
import { check, finish } from "./lib/report.mjs";
import { BREAD, checkShopping, expectItems, MILK, Shopping } from "./lib/shopping.mjs";

const [project, work] = process.argv.slice(2);

async function staysAfterRestart(shopping) {
  await shopping.restart();
  return expectItems(await shopping.visit(), { [MILK]: "ticked", [BREAD]: "absent" });
}

await checkShopping(new Shopping(project, work), { name: "restart", find: staysAfterRestart });
await check("check-script", async () => runCheckScript(project));
finish();
