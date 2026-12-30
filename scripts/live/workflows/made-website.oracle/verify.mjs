import { check, finish } from "../green-web-app.oracle/lib/report.mjs";
import { poll } from "../green-web-app.oracle/lib/chrome.mjs";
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

function headParts() {
  const description = document.querySelector('meta[name="description"]')?.content ?? "";
  return { title: document.title.trim(), description: description.trim() };
}

function isBlank(parts, name) {
  return parts[name] === "";
}

async function titleAndDescription() {
  const parts = await site.page.evaluate(headParts);
  const empty = Object.keys(parts).filter(isBlank.bind(undefined, parts));
  return empty.length ? `the page has no ${empty.join(" and no ")}` : "";
}

function scrollDown() {
  scrollBy({ top: 450, behavior: "instant" });
  const atEnd = scrollY + innerHeight >= document.scrollingElement.scrollHeight - 1;
  const loading = [...document.images].filter((image) => !image.complete);
  return atEnd && loading.length === 0;
}

function isHeavyImage({ type, bytes }) {
  return type.startsWith("image/") && bytes >= LARGEST_IMAGE;
}

function sizeText({ url, bytes }) {
  return `${url} has ${bytes} bytes`;
}

async function imageWeight() {
  await poll(site.page.evaluate.bind(site.page, scrollDown));
  const heavy = site.sent.filter(isHeavyImage).map(sizeText);
  return [...new Set(heavy)].join(", ");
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
