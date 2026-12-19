const HEADING = /^(#+) (.*)/;
const JUMP = /^(##|###) (.*)/;
const FENCE = /^\s*```/;
const RULE = /^---+$/;
const SEPARATOR = /^\|[\s:|-]+$/;
const TABLE_ROW = /^\|/;
const ITEM = /^\s*([-*]|\d+\.) /;
const PARAGRAPH_END = /^(#|\||\s*```|\s*[-*] |\s*\d+\. )/;

export const matching = pattern => line => pattern.test(line);

export const notMatching = pattern => line => !pattern.test(line);

export function firstIndex(lines, from, end, predicate) {
  const offset = lines.slice(from, end).findIndex(predicate);
  return offset < 0 ? end : from + offset;
}

const matchesLine = line => ([pattern]) => pattern.test(line);

export const readerFor = (readers, fallback, line) => readers.find(matchesLine(line))?.[1] ?? fallback;

export const splitLines = text => String(text ?? '').split('\n');

const trimmed = text => text.trim();

export const cells = line => line.trim().replace(/^\||\|$/g, '').split(/(?<!\\)\|/).map(trimmed);

const rowStart = prefix => line => line.startsWith(prefix);

export const rowOf = (lines, id) => lines.findIndex(rowStart(`| ${id} |`)) + 1;

function rowRange(lines, from, to) {
  const a = rowOf(lines, from);
  const b = rowOf(lines, to);
  return a && b ? [Math.min(a, b), Math.max(a, b)] : null;
}

const headingDepth = line => line.match(HEADING)?.[1].length ?? 0;

function fenceFlags(lines) {
  const flags = [];
  let fenced = false;
  for (const line of lines) {
    fenced = FENCE.test(line) !== fenced;
    flags.push(fenced);
  }
  return flags;
}

const closesSection = (flags, start, depth) => (line, offset) => !flags[start + offset] && headingDepth(line) > 0 && headingDepth(line) <= depth;

const sectionEnd = (lines, start, depth) => firstIndex(lines, start, lines.length, closesSection(fenceFlags(lines), start, depth));

const headingWith = text => line => HEADING.test(line) && line.includes(text);

export function sectionOf(lines, text) {
  const at = lines.findIndex(headingWith(text));
  return at < 0 ? null : [at + 1, sectionEnd(lines, at + 1, headingDepth(lines[at]))];
}

const rangeRef = (lines, text) => rowRange(lines, ...text.split('..').map(trimmed));

function singleRef(lines, text) {
  const row = rowOf(lines, text);
  return row ? [row, row] : sectionOf(lines, text);
}

const noRef = () => null;

const refReader = text => (text.includes('..') ? rangeRef : text ? singleRef : noRef);

export function resolveRef(lines, ref) {
  const text = String(ref ?? '').trim();
  return refReader(text)(lines, text);
}

const resolveIn = lines => ref => resolveRef(lines, ref);

export const stepRanges = (lines, step) => (step.spec_refs ?? []).map(resolveIn(lines)).filter(Boolean);

const covers = line => ([a, b]) => line >= a && line <= b;

export const inRanges = (ranges, line) => ranges.some(covers(line));

function fenceBlock(lines, at, end) {
  const close = firstIndex(lines, at + 1, end, matching(FENCE));
  return { block: { kind: 'code', a: at + 1, b: close + 1, text: lines.slice(at + 1, close).join('\n') }, next: close + 1 };
}

function headingBlock(lines, at) {
  const match = lines[at].match(HEADING);
  return { block: { kind: 'heading', depth: match[1].length, a: at + 1, b: at + 1, text: match[2] }, next: at + 1 };
}

const numberedFrom = at => (line, offset) => [at + offset + 1, line];

const dataRow = ([, line]) => !SEPARATOR.test(line);

const withCells = ([number, line]) => [number, cells(line)];

function tableBlock(lines, at, end) {
  const next = firstIndex(lines, at, end, notMatching(TABLE_ROW));
  const rows = lines.slice(at, next).map(numberedFrom(at)).filter(dataRow).map(withCells);
  const head = SEPARATOR.test(lines[at + 1] ?? '');
  return { block: { kind: 'table', a: at + 1, b: next, head, rows }, next };
}

const itemText = (_, marker) => (/\d/.test(marker) ? `${marker} ` : '');

function itemBlock(lines, at) {
  const line = lines[at];
  const indent = line.match(/^\s*/)[0].length;
  return { block: { kind: 'item', indent, a: at + 1, b: at + 1, text: line.replace(ITEM, itemText) }, next: at + 1 };
}

const endsParagraph = line => !line.trim() || PARAGRAPH_END.test(line);

function paragraphBlock(lines, at, end) {
  const next = firstIndex(lines, at + 1, end, endsParagraph);
  const text = lines.slice(at, next).map(trimmed).join(' ');
  return { block: { kind: 'paragraph', a: at + 1, b: next, text }, next };
}

const DOC_READERS = [
  [FENCE, fenceBlock],
  [HEADING, headingBlock],
  [TABLE_ROW, tableBlock],
  [ITEM, itemBlock]
];

const shown = line => !!line.trim() && !RULE.test(line) && !/^\s*<!--/.test(line);

const nextShown = (lines, from, end) => firstIndex(lines, from, end, shown);

function pushRead(out, lines, at, end) {
  const read = readerFor(DOC_READERS, paragraphBlock, lines[at])(lines, at, end);
  out.push(read.block);
  return nextShown(lines, read.next, end);
}

export function blocks(lines, [a, b]) {
  const out = [];
  let at = nextShown(lines, a - 1, b);
  while (at < b) at = pushRead(out, lines, at, b);
  return out;
}

function jumpEntry(line, at) {
  const match = line.match(JUMP);
  return match ? { line: at + 1, depth: match[1].length, text: match[2] } : null;
}

const jumpOutsideFence = flags => (line, at) => (flags[at] ? null : jumpEntry(line, at));

export const headings = lines => lines.map(jumpOutsideFence(fenceFlags(lines))).filter(Boolean);
