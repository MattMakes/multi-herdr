import { join } from "node:path";
import { check, finish } from "../../green-web-app.oracle/lib/report.mjs";
import { copyProduct, oldTestsFail } from "./suite.mjs";

const [project, work] = process.argv.slice(2);

export const oracle = {
  project,
  work,
  seed: join(work, "seed"),
  product: copyProduct(project, join(work, "product")),
  check,
  finish,
  checkOldTests: () => check("old-tests", async () => oldTestsFail(project, join(work, "seed"), work)),
};
