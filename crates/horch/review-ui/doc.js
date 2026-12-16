const HEADING = /^(#+) (.*)/;
const FENCE = /^\s*```/;
const RULE = /^---+$/;
const SEPARATOR = /^\|[\s:|-]+$/;
const ITEM = /^\s*([-*]|\d+\.) /;
const PARAGRAPH_END = /^(#|\||\s*```|\s*[-*] |\s*\d+\. )/;

export const splitLines = text => String(text ?? '').split('\n');

export const cells = line => line.trim().replace(/^\||\|$/g, '').split(/(?<!\\)\|/).map(cell => cell.trim());

export function rowOf(lines, id) {
  const prefix = `| ${id} |`;
  return lines.findIndex(line => line.startsWith(prefix)) + 1;
}

function rowRange(lines, from, to) {
  const a = rowOf(lines, from);
  const b = rowOf(lines, to);
  return a && b ? [Math.min(a, b), Math.max(a, b)] : null;
}

const headingDepth = line => line.match(HEADING)?.[1].length ?? 0;

function sectionEnd(lines, start, depth) {
  let fenced = false;
  for (let at = start; at < lines.length; at++) {
    if (FENCE.test(lines[at])) fenced = !fenced;
    const depthHere = fenced ? 0 : headingDepth(lines[at]);
    if (depthHere && depthHere <= depth) return at;
  }
  return lines.length;
}

const headingWith = text => line => HEADING.test(line) && line.includes(text);

export function sectionOf(lines, text) {
  const at = lines.findIndex(headingWith(text));
  if (at < 0) return null;
  return [at + 1, sectionEnd(lines, at + 1, headingDepth(lines[at]))];
}

export function resolveRef(lines, ref) {
  const text = String(ref ?? '').trim();
  if (!text) return null;
  if (text.includes('..')) return rowRange(lines, ...text.split('..').map(part => part.trim()));
  const row = rowOf(lines, text);
  return row ? [row, row] : sectionOf(lines, text);
}

export const stepRanges = (lines, step) => (step.spec_refs ?? []).map(ref => resolveRef(lines, ref)).filter(Boolean);

export const inRanges = (ranges, line) => ranges.some(([a, b]) => line >= a && line <= b);

function fenceBlock(lines, at, end) {
  let close = at + 1;
  while (close < end && !FENCE.test(lines[close])) close++;
  return { block: { kind: 'code', a: at + 1, b: close + 1, text: lines.slice(at + 1, close).join('\n') }, next: close + 1 };
}

function headingBlock(lines, at) {
  const match = lines[at].match(HEADING);
  return { block: { kind: 'heading', depth: match[1].length, a: at + 1, b: at + 1, text: match[2] }, next: at + 1 };
}

function tableBlock(lines, at, end) {
  const rows = [];
  let next = at;
  while (next < end && lines[next].startsWith('|')) {
    if (!SEPARATOR.test(lines[next])) rows.push([next + 1, cells(lines[next])]);
    next++;
  }
  const head = at + 1 < lines.length && SEPARATOR.test(lines[at + 1]);
  return { block: { kind: 'table', a: at + 1, b: next, head, rows }, next };
}

function itemBlock(lines, at) {
  const line = lines[at];
  const indent = line.match(/^\s*/)[0].length;
  const text = line.replace(ITEM, (_, marker) => (/\d/.test(marker) ? `${marker} ` : ''));
  return { block: { kind: 'item', indent, a: at + 1, b: at + 1, text }, next: at + 1 };
}

function paragraphBlock(lines, at, end) {
  const words = [];
  let next = at;
  while (next < end && lines[next].trim() && (next === at || !PARAGRAPH_END.test(lines[next]))) words.push(lines[next++].trim());
  return { block: { kind: 'paragraph', a: at + 1, b: Math.max(next, at + 1), text: words.join(' ') }, next: Math.max(next, at + 1) };
}

const skipped = line => !line.trim() || RULE.test(line) || /^\s*<!--/.test(line);

function readBlock(lines, at, end) {
  const line = lines[at];
  if (FENCE.test(line)) return fenceBlock(lines, at, end);
  if (HEADING.test(line)) return headingBlock(lines, at);
  if (line.startsWith('|')) return tableBlock(lines, at, end);
  if (ITEM.test(line)) return itemBlock(lines, at);
  return paragraphBlock(lines, at, end);
}

export function blocks(lines, [a, b]) {
  const out = [];
  let at = a - 1;
  while (at < b) {
    if (skipped(lines[at] ?? '')) {
      at++;
      continue;
    }
    const read = readBlock(lines, at, b);
    out.push(read.block);
    at = read.next;
  }
  return out;
}

const jumpHeading = (fenced, line) => (fenced ? null : line.match(/^(##|###) (.*)/));

export function headings(lines) {
  const out = [];
  let fenced = false;
  lines.forEach((line, at) => {
    if (FENCE.test(line)) fenced = !fenced;
    const match = jumpHeading(fenced, line);
    if (match) out.push({ line: at + 1, depth: match[1].length, text: match[2] });
  });
  return out;
}
