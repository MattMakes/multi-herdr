import { readdirSync, readFileSync } from "node:fs";
import { extname } from "node:path";

const FOLDER = new URL("../public/", import.meta.url);
const TYPES = { ".html": "text/html; charset=utf-8", ".js": "text/javascript", ".css": "text/css" };
const files = new Map(readdirSync(FOLDER).map(readFile));

export function pageFile(pathname) {
  return files.get(pathname === "/" ? "/index.html" : pathname);
}

function readFile(name) {
  const body = readFileSync(new URL(name, FOLDER));
  return [`/${name}`, { status: 200, type: TYPES[extname(name)], body }];
}
