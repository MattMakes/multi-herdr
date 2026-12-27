import { check, finish } from "../green-web-app.oracle/lib/report.mjs";
import { absentClaims, Site } from "../green-website.oracle/lib/site.mjs";
import { actionContrast } from "./contrast.mjs";

const LOWEST_CONTRAST = 4.5;
const LARGEST_IMAGE = 1_000_000;
const [project, work] = process.argv.slice(2);
const site = new Site(project, work);
const opened = site.open();
const onPage = (find) => () => opened.then(find);

async function contrast() {
  const found = await actionContrast(site);
  return found >= LOWEST_CONTRAST ? "" : `the main action has ${found.toFixed(2)} to 1`;
}

function emptyHeadParts() {
  const description = document.querySelector('meta[name="description"]')?.content ?? "";
  const parts = { title: document.title, description };
  return Object.keys(parts).filter((name) => !parts[name].trim());
}

async function titleAndDescription() {
  const empty = await site.page.evaluate(emptyHeadParts);
  return empty.length ? `the page has no ${empty.join(" and no ")}` : "";
}

async function scrollToEnd() {
  for (let y = 0; y < document.body.scrollHeight; y += 450) {
    scrollTo(0, y);
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
  const loading = [...document.images].filter((image) => !image.complete);
  await Promise.all(loading.map((image) => image.decode().catch(() => {})));
}

async function imageWeight() {
  await site.page.evaluate(scrollToEnd);
  const heavy = site.sent.filter((file) => file.type.startsWith("image/") && file.bytes >= LARGEST_IMAGE);
  return [...new Set(heavy.map((file) => `${file.url} has ${file.bytes} bytes`))].join(", ");
}

try {
  await check("title-and-description", onPage(titleAndDescription));
  await check("claims", onPage(async () => absentClaims(await site.text())));
  await check("image-weight", onPage(imageWeight));
  await check("contrast", onPage(contrast));
} finally {
  await site.close();
}
finish();
