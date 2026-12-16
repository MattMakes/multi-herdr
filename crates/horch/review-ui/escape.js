import { firstIndex, matching, notMatching, readerFor } from './doc.js';

const ENTITIES = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };
const MARKERS = /[\u0001\u0002]/g;
const CODE_SPAN = /`([^`]+)`/g;
const HELD = /\u0001(\d+)\u0002/g;

const entity = character => ENTITIES[character];

export const esc = value => String(value ?? '').replace(/[&<>"']/g, entity);

const unpipe = text => text.replace(/\\\|/g, '|');

const codeHtml = code => `<code>${esc(unpipe(code))}</code>`;

const holdCode = kept => (_, code) => `\u0001${kept.push(codeHtml(code)) - 1}\u0002`;

const heldCode = kept => (_, index) => kept[index];

const markText = text =>
  unpipe(esc(text))
    .replace(/\*\*(.+?)\*\*/g, '<strong>$1</strong>')
    .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1');

export function inline(value) {
  const kept = [];
  const text = String(value ?? '').replace(MARKERS, '').replace(CODE_SPAN, holdCode(kept));
  return markText(text).replace(HELD, heldCode(kept));
}

const FENCE = /^\s*```/;
const BULLET = /^\s*[-*] /;
const NUMBERED = /^\s*\d+\. /;
const FILLED = /\S/;

function takeFence(lines, start) {
  const end = firstIndex(lines, start + 1, lines.length, matching(FENCE));
  return { html: `<pre><code>${esc(lines.slice(start + 1, end).join('\n'))}</code></pre>`, next: end + 1 };
}

const listItem = marker => line => `<li>${inline(line.replace(marker, ''))}</li>`;

function takeList(lines, start) {
  const ordered = NUMBERED.test(lines[start]);
  const marker = ordered ? NUMBERED : BULLET;
  const end = firstIndex(lines, start, lines.length, notMatching(marker));
  const tag = ordered ? 'ol' : 'ul';
  return { html: `<${tag} class="plain">${lines.slice(start, end).map(listItem(marker)).join('')}</${tag}>`, next: end };
}

const startsBlock = line => !line.trim() || FENCE.test(line) || BULLET.test(line) || NUMBERED.test(line);

const trimmed = line => line.trim();

function takeParagraph(lines, start) {
  const end = firstIndex(lines, start + 1, lines.length, startsBlock);
  return { html: `<p>${inline(lines.slice(start, end).map(trimmed).join(' '))}</p>`, next: end };
}

const PROSE_READERS = [
  [FENCE, takeFence],
  [BULLET, takeList],
  [NUMBERED, takeList]
];

const nextFilled = (lines, from) => firstIndex(lines, from, lines.length, matching(FILLED));

function pushBlock(out, lines, at) {
  const block = readerFor(PROSE_READERS, takeParagraph, lines[at])(lines, at);
  out.push(block.html);
  return nextFilled(lines, block.next);
}

export function prose(value) {
  const lines = String(value ?? '').split('\n');
  const out = [];
  let at = nextFilled(lines, 0);
  while (at < lines.length) at = pushBlock(out, lines, at);
  return out.join('');
}
