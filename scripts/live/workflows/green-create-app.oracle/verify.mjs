import { runCheckScript } from "../green-web-app.oracle/lib/app-server.mjs";
import { check, finish } from "../green-web-app.oracle/lib/report.mjs";
import {
  addItem,
  BREAD,
  checkShopping,
  expectAfterReload,
  expectItems,
  MILK,
  Shopping,
} from "../green-web-app.oracle/lib/shopping.mjs";

const TEA = "Green tea";
const [project, work] = process.argv.slice(2);

async function sharedByTwoBrowsers(shopping) {
  const second = await shopping.visit();
  const before = await expectItems(second, { [MILK]: "ticked", [BREAD]: "absent" });
  await addItem(second, TEA);
  const added = await expectItems(second, { [TEA]: "open" });
  const wanted = { [MILK]: "ticked", [TEA]: "open" };
  return before || added || expectAfterReload(shopping.page, shopping.app.url, wanted);
}

const shopping = new Shopping(project, work);
await checkShopping(shopping, { name: "two-browsers", find: sharedByTwoBrowsers });
await check("check-script", async () => runCheckScript(project));
finish();
