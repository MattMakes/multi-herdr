import { readdirSync, readFileSync } from "node:fs";
import { extname } from "node:path";

const FOLDER = new URL("../public/", import.meta.url);
const TYPES = { ".html": "text/html; charset=utf-8", ".js": "text/javascript", ".css": "text/css" };
const names = new Set(readdirSync(FOLDER));

export function pageFile(pathname) {
  const name = pathname === "/" ? "index.html" : pathname.slice(1);
  if (!names.has(name)) return undefined;
  return { status: 200, type: TYPES[extname(name)], body: readFileSync(new URL(name, FOLDER)) };
}
