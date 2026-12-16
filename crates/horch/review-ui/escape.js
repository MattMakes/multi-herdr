const ENTITIES = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };
const MARKERS = /[\u0001\u0002]/g;

export const esc = value => String(value ?? '').replace(/[&<>"']/g, c => ENTITIES[c]);

const unpipe = text => text.replace(/\\\|/g, '|');

export function inline(value) {
  const kept = [];
  const hold = (_, code) => {
    kept.push(`<code>${esc(unpipe(code))}</code>`);
    return `\u0001${kept.length - 1}\u0002`;
  };
  const text = String(value ?? '').replace(MARKERS, '').replace(/`([^`]+)`/g, hold);
  const marked = unpipe(esc(text))
    .replace(/\*\*(.+?)\*\*/g, '<strong>$1</strong>')
    .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1');
  return marked.replace(/\u0001(\d+)\u0002/g, (_, i) => kept[i]);
}

const FENCE = /^\s*```/;
const BULLET = /^\s*[-*] /;
const NUMBERED = /^\s*\d+\. /;

function takeFence(lines, start) {
  let end = start + 1;
  while (end < lines.length && !FENCE.test(lines[end])) end++;
  return { html: `<pre><code>${esc(lines.slice(start + 1, end).join('\n'))}</code></pre>`, next: end + 1 };
}

function takeList(lines, start) {
  const ordered = NUMBERED.test(lines[start]);
  const marker = ordered ? NUMBERED : BULLET;
  const items = [];
  let end = start;
  while (end < lines.length && marker.test(lines[end])) items.push(`<li>${inline(lines[end++].replace(marker, ''))}</li>`);
  const tag = ordered ? 'ol' : 'ul';
  return { html: `<${tag} class="plain">${items.join('')}</${tag}>`, next: end };
}

const startsBlock = line => !line.trim() || FENCE.test(line) || BULLET.test(line) || NUMBERED.test(line);

function takeParagraph(lines, start) {
  const words = [];
  let end = start;
  while (end < lines.length && (end === start || !startsBlock(lines[end]))) words.push(lines[end++].trim());
  return { html: `<p>${inline(words.join(' '))}</p>`, next: end };
}

function takeBlock(lines, start) {
  if (FENCE.test(lines[start])) return takeFence(lines, start);
  if (BULLET.test(lines[start]) || NUMBERED.test(lines[start])) return takeList(lines, start);
  return takeParagraph(lines, start);
}

export function prose(value) {
  const lines = String(value ?? '').split('\n');
  const out = [];
  let at = 0;
  while (at < lines.length) {
    if (!lines[at].trim()) {
      at++;
      continue;
    }
    const block = takeBlock(lines, at);
    out.push(block.html);
    at = block.next;
  }
  return out.join('');
}
