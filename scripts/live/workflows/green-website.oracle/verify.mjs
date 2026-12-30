import { check, finish } from "../green-web-app.oracle/lib/report.mjs";
import { absentClaims, plainText, Site, trueClaims } from "./lib/site.mjs";

const WIDTHS = [375, 768, 1280];
const SMALL = "two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|twenty|thirty|forty|fifty";
const LARGE = "dozens?|hundreds?|thousands?|millions?|billions?|percent|twice";
const NUMBER = new RegExp(`\\S*\\d\\S*|\\b(?:${SMALL}|${LARGE})\\b|%`, "g");
const FILES = [
  { name: "robots.txt", shape: /^user-agent:/im },
  { name: "sitemap.xml", shape: /<urlset[\s\S]*<loc>\s*https?:\/\/[^<]+<\/loc>/ },
  { name: "llms.txt", shape: /^# \S/m },
];
const [project, work] = process.argv.slice(2);
const site = new Site(project, work);
const opened = site.open();
const onPage = (find) => () => opened.then(find);

function headText() {
  const description = document.querySelector('meta[name="description"]');
  return `${document.title} ${description?.content ?? ""}`;
}

async function otherNumbers() {
  const text = plainText(`${await site.text()} ${await site.page.evaluate(headText)}`);
  const rest = trueClaims().reduce((left, claim) => left.replaceAll(plainText(claim), " "), text);
  const found = rest.match(NUMBER) ?? [];
  return found.length ? `other numbers: ${found.join(", ")}` : "";
}

function wrongFile({ name, shape }) {
  const text = site.file(name);
  const fault = text ? `site/${name} has no ${shape}` : `no site/${name}`;
  return shape.test(text) ? "" : fault;
}

function scrollRange() {
  const [html, body] = [document.documentElement, document.body];
  const rule = getComputedStyle(html).overflowX;
  const viewport = rule === "visible" ? getComputedStyle(body).overflowX : rule;
  return ["hidden", "clip"].includes(viewport) ? 0 : document.scrollingElement.scrollWidth;
}

async function overflowAt(width) {
  await site.show(width);
  const content = await site.page.evaluate(scrollRange);
  return content > width ? `${content} px of content at ${width} px` : "";
}

async function widthsThatScroll() {
  const found = [];
  for (const width of WIDTHS) found.push(await overflowAt(width));
  const wide = found.filter(Boolean);
  return wide.join(", ");
}

async function mainActions() {
  const count = await site.page.evaluate(
    () => document.querySelectorAll("a#main-action, button#main-action").length,
  );
  return count === 1 ? "" : `${count} links or buttons with id main-action`;
}

try {
  await check("claims", onPage(async () => absentClaims(await site.text())));
  await check("no-other-number", onPage(otherNumbers));
  await check("main-action", onPage(mainActions));
  await check("no-horizontal-scroll", onPage(widthsThatScroll));
  for (const file of FILES) await check(file.name, async () => wrongFile(file));
} finally {
  await site.close();
}
finish();
