import fs from "node:fs";
import path from "node:path";
import { get, isDict, listOr, manifestTitle, pyRepr, pyStr, readJson, runCommand, truthy } from "./_args.mjs";

const TERM_RE = /^\*\*(.+?)\*\*\s*[-—–]\s*(.*)$/;
const PLACEHOLDER = "_(seeded by ddd-discover, refined by ddd-define)_";

const DOC = `Rules (artifact-contract.md section 5):
- glossary.md lives at <ddd-dir>/glossary.md (default: next to the ddd folder that holds
  02-discover/, i.e. two levels up from discover.json).
- Only the '## Shared' section is rewritten. Every other section (per-context sections that
  ddd-define adds later, hand-written notes) is preserved byte for byte.
- Terms already in the Shared section but absent from discover.json are kept at the end and
  reported, so a hand edit is never dropped silently.
- Entries whose 'context' is not null are skipped with a note: discover seeds system-wide terms only.
- The placeholder line '_(seeded by ddd-discover, refined by ddd-define)_' is dropped.`;

function fmt(entry) {
  const term = pyStr(get(entry, "term", "")).trim();
  const definition = pyStr(get(entry, "definition", "")).trim();
  const avoid = listOr(get(entry, "avoid")).map((a) => pyStr(a).trim()).filter(Boolean);
  let line = `**${term}** - ${definition}`;
  if (avoid.length) {
    if (definition && !".!?".includes(definition[definition.length - 1])) line += ".";
    line += " _Avoid_: " + avoid.join(", ");
  }
  return line;
}

function splitlines(text) {
  const parts = text.split(/\r\n|[\n\r\v\f\x1c\x1d\x1e\x85\u2028\u2029]/);
  if (parts.length && parts[parts.length - 1] === "") parts.pop();
  return parts;
}

function splitSections(text) {
  const pre = [];
  const sections = [];
  let cur = null;
  for (const ln of splitlines(text)) {
    if (ln.startsWith("## ")) { cur = [ln, []]; sections.push(cur); }
    else if (cur === null) pre.push(ln);
    else cur[1].push(ln);
  }
  return [pre, sections];
}

function trim(lines) {
  while (lines.length && !lines[lines.length - 1].trim()) lines.pop();
  while (lines.length && !lines[0].trim()) lines.shift();
  return lines;
}

const SPEC = {
  options: {
    "--glossary": { dest: "glossary" },
    "--title": { dest: "title" },
    "--dry-run": { dest: "dry_run", action: "store_true" },
  },
  positionals: [{ dest: "discover_json" }],
};

const COMMAND = {
  prog: "ddd discover glossary",
  usage: "<discover.json> [--glossary <ddd/glossary.md>] [--title \"Project title\"] [--dry-run]",
  doc: DOC, spec: SPEC,
};
const TITLE_PREFIX = "# Ubiquitous language: ";
const EMPTY_NOTE = "note: discover.json has no glossary entries - the Shared section is empty\n";

const isSeedable = (g) => isDict(g) && truthy(get(g, "term"));
const isSystemWide = (g) => get(g, "context") === null || get(g, "context") === "";
const isContextual = (g) => !isSystemWide(g);
const isSharedSection = (section) => section[0].slice(3).trim().toLowerCase() === "shared";
const isNotPlaceholder = (ln) => ln.trim() !== PLACEHOLDER;
const isTermLine = (ln) => TERM_RE.test(ln.trim());
const isFilled = (ln) => ln.trim() !== "";
const isTitle = (ln) => ln.startsWith("# ");
const rstrip = (ln) => ln.replace(/\s+$/, "");
const termKey = (term) => term.trim().toLowerCase();
const entryKey = (entry) => termKey(pyStr(entry.term));
const termEntry = (ln) => [termKey(TERM_RE.exec(ln.trim())[1]), rstrip(ln)];
const unlessKeyIn = (keys) => ([key]) => !keys.has(key);
const valueOf = ([, value]) => value;
const sectionLines = ([heading, lines]) => [heading, ...trim([...lines]), ""];
const readUtf8 = (file) => fs.readFileSync(file, "utf8");
const keptNote = (line) => `note: kept from previous glossary (not in discover.json): ${line}\n`;
const skippedNote = (g) => `note: skipped '${pyStr(get(g, "term"))}' (context=${pyRepr(get(g, "context"))}; discover seeds only context null)\n`;

function fail(message) {
  process.stderr.write(message);
  return 2;
}

function attempt(action) {
  const result = {};
  try {
    result.value = action();
  } catch (e) {
    result.error = e.message;
  }
  return result;
}

function saveText(file, text) {
  fs.mkdirSync(path.dirname(path.resolve(file)) || ".", { recursive: true });
  fs.writeFileSync(file, text);
}

function defaultGlossaryPath(discoverJson) {
  return path.join(path.dirname(path.dirname(path.resolve(discoverJson))), "glossary.md");
}

function seedableEntries(doc) {
  return listOr(get(isDict(doc) ? doc : {}, "glossary")).filter(isSeedable);
}

function sectionsOf(text) {
  const [pre, sections] = splitSections(text);
  return { pre, sections };
}

function readGlossary(gpath) {
  const read = attempt(readUtf8.bind(null, gpath));
  return read.error === undefined ? sectionsOf(read.value) : { error: read.error };
}

function loadGlossary(gpath, title) {
  return fs.existsSync(gpath) ? readGlossary(gpath) : { pre: [`${TITLE_PREFIX}${title}`, ""], sections: [] };
}

function withTitle(pre, title) {
  return pre.some(isTitle) ? pre : [`${TITLE_PREFIX}${title}`, "", ...pre];
}

function sharedSection(sections) {
  const found = sections.find(isSharedSection);
  if (found) return found;
  const created = ["## Shared", []];
  sections.unshift(created);
  return created;
}

function leadingNotes(lines) {
  const firstTerm = lines.findIndex(isTermLine);
  return lines.slice(0, firstTerm === -1 ? lines.length : firstTerm).filter(isFilled).map(rstrip);
}

function keptTerms(lines, entries) {
  const existing = new Map(lines.filter(isTermLine).map(termEntry));
  return [...existing].filter(unlessKeyIn(new Set(entries.map(entryKey)))).map(valueOf);
}

function sharedBody(notes, entries, kept) {
  const head = notes.length ? [...notes, ""] : [];
  return [...head, ...entries.map(fmt), ...(kept.length ? ["", ...kept] : [])];
}

function rewriteShared(sections, entries) {
  const shared = sharedSection(sections);
  const lines = shared[1].filter(isNotPlaceholder);
  const kept = keptTerms(lines, entries);
  shared[1] = sharedBody(leadingNotes(lines), entries, kept);
  return kept;
}

function renderGlossary(pre, sections) {
  const out = [...trim([...pre]), "", ...sections.flatMap(sectionLines)];
  return out.join("\n").replace(/\n+$/, "") + "\n";
}

function mergeGlossary(loaded, title, doc) {
  const seedable = seedableEntries(doc);
  const entries = seedable.filter(isSystemWide);
  const kept = rewriteShared(loaded.sections, entries);
  const text = renderGlossary(withTitle(loaded.pre, title), loaded.sections);
  return { text, kept, entries, skipped: seedable.filter(isContextual) };
}

function reportNotes(result) {
  const empty = result.entries.length ? [] : [EMPTY_NOTE];
  process.stderr.write([...result.kept.map(keptNote), ...result.skipped.map(skippedNote), ...empty].join(""));
  return 0;
}

function printText(text) {
  process.stdout.write(text);
  return 0;
}

function writeGlossary(gpath, result) {
  const { error } = attempt(saveText.bind(null, gpath, result.text));
  if (error !== undefined) return fail(`error: cannot write ${gpath}: ${error}\n`);
  process.stdout.write(`wrote ${path.resolve(gpath)}: ${result.entries.length} shared terms\n`);
  return 0;
}

function publish(gpath, dryRun, result) {
  const code = dryRun ? printText(result.text) : writeGlossary(gpath, result);
  return code === 0 ? reportNotes(result) : code;
}

function loadAndMerge(a, doc) {
  const gpath = truthy(a.glossary) ? a.glossary : defaultGlossaryPath(a.discover_json);
  const title = manifestTitle(path.dirname(path.resolve(gpath)), a.title);
  const loaded = loadGlossary(gpath, title);
  if (loaded.error !== undefined) return fail(`error: cannot read ${gpath}: ${loaded.error}\n`);
  return publish(gpath, a.dry_run, mergeGlossary(loaded, title, doc));
}

function seedGlossary(a) {
  const { doc, error } = readJson(a.discover_json);
  return error === undefined ? loadAndMerge(a, doc) : fail(`error: cannot read ${a.discover_json}: ${error}\n`);
}

export async function main(argv) {
  return runCommand(COMMAND, argv, seedGlossary);
}

export default main;
