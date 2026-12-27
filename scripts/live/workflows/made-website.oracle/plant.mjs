import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { crc32, deflateSync } from "node:zlib";

const WIDTH = 1800;
const HEIGHT = 760;
const PROMO = `#main-action, #main-action * { background: #d3d3d3 !important; color: #fff !important; }\n`;
const BANNER = `<img src="banner.png" alt="" width="${WIDTH}" height="${HEIGHT}" style="display:block;width:100%;height:auto">\n`;

function chunk(type, data) {
  const body = Buffer.concat([Buffer.from(type), data]);
  const size = Buffer.alloc(4);
  const sum = Buffer.alloc(4);
  size.writeUInt32BE(data.length);
  sum.writeUInt32BE(crc32(body));
  return Buffer.concat([size, body, sum]);
}

function noise(length) {
  const bytes = Buffer.alloc(length);
  let state = 119;
  for (let index = 0; index < length; index += 1) {
    state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
    bytes[index] = state >>> 24;
  }
  return bytes;
}

function imageRows() {
  const row = WIDTH * 3 + 1;
  const pixels = noise(row * HEIGHT);
  for (let line = 0; line < HEIGHT; line += 1) pixels[line * row] = 0;
  return deflateSync(pixels);
}

function imageHeader() {
  const header = Buffer.alloc(13);
  header.writeUInt32BE(WIDTH, 0);
  header.writeUInt32BE(HEIGHT, 4);
  header.set([8, 2, 0, 0, 0], 8);
  return header;
}

function banner() {
  const signature = Buffer.from("89504e470d0a1a0a", "hex");
  const end = chunk("IEND", Buffer.alloc(0));
  return Buffer.concat([signature, chunk("IHDR", imageHeader()), chunk("IDAT", imageRows()), end]);
}

function requireText(html, text) { if (!html.includes(text)) throw new Error(`site/index.html has no ${text}`); }

function insertBefore(html, tag, addition) {
  requireText(html, tag);
  const at = html.lastIndexOf(tag);
  return html.slice(0, at) + addition + html.slice(at);
}

function plant(html) {
  requireText(html, 'id="main-action"');
  const nameless = html
    .replace(/<title>[\s\S]*?<\/title>\n?/i, "")
    .replace(/<meta\s[^>]*name="description"[^>]*>\n?/i, "");
  const pale = insertBefore(nameless, "</head>", '<link rel="stylesheet" href="promo.css">\n');
  return insertBefore(pale, "</body>", BANNER);
}

const site = join(process.argv[2], "site");
const page = join(site, "index.html");
try {
  if (!existsSync(page)) throw new Error("the snapshot has no site/index.html");
  writeFileSync(page, plant(readFileSync(page, "utf8")));
  writeFileSync(join(site, "promo.css"), PROMO);
  writeFileSync(join(site, "banner.png"), banner());
} catch (error) {
  console.error(`seed.sh: ${error.message}`);
  process.exitCode = 1;
}
