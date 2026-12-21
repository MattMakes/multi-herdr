# Deck template test

Maintainers use this test. The skill workflow never runs it. Save the `js`
block as a file, then run `node <saved file> <path of deck-template.md>`.

What it checks, with a small fake document and no browser:

- The template HTML has no remote address, `<link>`, `@import` or
  `<script src>`.
- Every animation name the CSS uses has its `@keyframes`.
- The inline script parses.
- In a 4-slide deck, Left Arrow on slide 1 does nothing and Right Arrow stops
  at slide 4 with a full progress bar.
- In a 6-slide deck, a click on the next button moves 1 slide only.
- Line, bar, doughnut and radar charts draw as inline SVG.
- The CSS keeps a 16:9 stage on wide screens, 4 metric columns that become 2
  at 768px and 1 at 480px.

```js
'use strict';
const fs = require('fs');
const vm = require('vm');
const assert = require('assert');

const md = fs.readFileSync(process.argv[2], 'utf8');
const html = md.split('```html\n')[1].split('\n```')[0];

assert(!/(src|href)\s*=\s*["']?(https?:)?\/\//i.test(html), 'remote src or href');
assert(!/url\(\s*["']?(https?:)?\/\//i.test(html), 'remote url()');
assert(!/@import/i.test(html), '@import');
assert(!/<link\b/i.test(html), 'link tag');
assert(!/<script[^>]*\ssrc=/i.test(html), 'script src');
assert(!/https?:/i.test(html), 'http address');

const css = html.split('<style>')[1].split('</style>')[0];
const defined = new Set([...css.matchAll(/@keyframes\s+([\w-]+)/g)].map((m) => m[1]));
const used = [...css.matchAll(/animation:\s*([\w-]+)/g)].map((m) => m[1]);
assert(used.length > 0, 'no animation used');
for (const name of used) assert(defined.has(name), 'undefined animation ' + name);

const wide = css.split('@media')[0];
const mid = css.split('@media (max-width: 768px)')[1].split('@media')[0];
const small = css.split('@media (max-width: 480px)')[1];
assert(/\.deck\s*\{[^}]*width:\s*min\(100vw,\s*177\.78vh\)[^}]*height:\s*min\(100vh,\s*56\.25vw\)/.test(wide), 'wide stage is not 16:9');
assert(/\.cols-4\s*\{\s*grid-template-columns:\s*repeat\(4,/.test(wide), 'wide metrics not 4 columns');
assert(/\.cols-4\s*\{\s*grid-template-columns:\s*repeat\(2,/.test(mid), '768px metrics not 2 columns');
assert(/\.cols-4\s*\{\s*grid-template-columns:\s*1fr;/.test(small), '480px metrics not 1 column');

const script = html.split('<script>')[1].split('</script>')[0];
new vm.Script(script);

function runDeck(slideCount, chartEl) {
  const handlers = { keydown: [], click: [] };
  const own = {};
  const slides = Array.from({ length: slideCount }, () => {
    const classes = new Set();
    return {
      classes,
      classList: { toggle: (name, on) => (on ? classes.add(name) : classes.delete(name)) },
      querySelectorAll: () => [],
    };
  });
  const nav = {};
  const el = (id) => ({ id, textContent: '', style: {}, addEventListener: (t, f) => { own[id] = f; } });
  const ids = { counter: el('counter'), progress: el('progress'), prev: el('prev'), next: el('next') };
  const document = {
    querySelectorAll: (sel) => {
      if (sel === '.deck > .slide') return slides;
      if (sel === '.chart[data-values]') return chartEl ? [chartEl] : [];
      return [];
    },
    getElementById: (id) => ids[id],
    addEventListener: (type, f) => handlers[type].push(f),
  };
  vm.runInNewContext(script, { document, requestAnimationFrame: () => 0, Math, Number, String, Array, isFinite, parseFloat });
  const inNav = { closest: (s) => (s === '.nav' ? nav : null) };
  const onSlide = { closest: () => null };
  return {
    key(k) { handlers.keydown.forEach((f) => f({ key: k, preventDefault() { this.prevented = true; } })); },
    clickButton(id) { own[id]({ target: inNav }); handlers.click.forEach((f) => f({ target: inNav })); },
    clickSlide() { handlers.click.forEach((f) => f({ target: onSlide })); },
    counter: () => ids.counter.textContent,
    bar: () => ids.progress.style.width,
    visible: () => slides.filter((s) => s.classes.has('active')).length,
  };
}

const t4 = runDeck(4);
assert.strictEqual(t4.counter(), '1 / 4');
assert.strictEqual(t4.visible(), 1);
t4.key('ArrowLeft');
assert.strictEqual(t4.counter(), '1 / 4');
const seen = [];
for (let i = 0; i < 5; i++) { t4.key('ArrowRight'); seen.push(t4.counter()); }
assert.deepStrictEqual(seen, ['2 / 4', '3 / 4', '4 / 4', '4 / 4', '4 / 4']);
assert.strictEqual(t4.bar(), '100%');
assert.strictEqual(t4.visible(), 1);

const t5 = runDeck(6);
t5.key(' ');
assert.strictEqual(t5.counter(), '2 / 6');
t5.clickButton('next');
assert.strictEqual(t5.counter(), '3 / 6');
t5.clickButton('prev');
assert.strictEqual(t5.counter(), '2 / 6');
t5.clickSlide();
assert.strictEqual(t5.counter(), '3 / 6');

const attrs = { 'data-type': 'line', 'data-labels': 'Week 1,Week 2,Week 3,Week 4', 'data-values': '40,95,160,310' };
const chart = { getAttribute: (k) => attrs[k] || null, innerHTML: '' };
runDeck(3, chart);
assert(chart.innerHTML.startsWith('<svg'), 'chart not drawn');
assert(chart.innerHTML.includes('<polyline'), 'line missing');
assert(!/https?:/.test(chart.innerHTML), 'chart has an address');
for (const type of ['bar', 'doughnut', 'radar']) {
  attrs['data-type'] = type;
  chart.innerHTML = '';
  runDeck(2, chart);
  assert(chart.innerHTML.startsWith('<svg'), type + ' not drawn');
}

console.log('deck template: all checks pass');
```
