import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const UI = fileURLToPath(new URL('../ui/', import.meta.url));
const REVIEW_UI = fileURLToPath(new URL('../review-ui/', import.meta.url));
const PATTERNS = {
  space: /\s+/y,
  comment: /\/\/[^\n]*|\/\*[\s\S]*?(?:\*\/|$)/y,
  string: /"(?:\\[\s\S]|[^"\\])*"|'(?:\\[\s\S]|[^'\\])*'/y,
  regex: /\/(?:\\.|\[(?:\\.|[^\]\\\n])*\]|[^/\\\n[])+\/[a-z]*/y,
  template: /[`}](?:\\[\s\S]|\$(?!\{)|[^`\\$])*(?:`|\$\{|$)/y,
  word: /[\w$]+/y,
  punctuation: /[\s\S]/y
};
const REGEX_KEYWORDS = new Set(['return', 'typeof', 'case', 'in', 'of', 'do', 'else', 'void', 'delete', 'await', 'yield']);
const MARKUP_RULES = [
  ['style attribute', /(?:^|[\s"'`/}])style\s*=/i],
  ['style element', /<style\b/i],
  ['inline handler', /(?:^|[\s"'`/}])on[a-z]+\s*=/i],
  ['HTML comment', /<!--/]
];
const CODE_RULES = [
  ['comment', /^\/[/*]/],
  ['eval', /\beval\b/],
  ['new Function', /\bFunction\s*\(/],
  ['style attribute', /setAttribute\(\s*["'`]style["'`]/]
];

const followsOperator = token => token.kind === 'punctuation' && !')]}'.includes(token.text);
const followsKeyword = token => token.kind === 'word' && REGEX_KEYWORDS.has(token.text);
const regexMayFollow = token => !token || followsOperator(token) || followsKeyword(token);

const templateMayStart = (source, index, depths) => source[index] === '`' || (source[index] === '}' && depths.at(-1) === 0);
const KIND_CONDITIONS = {
  regex: ({ previous }) => regexMayFollow(previous),
  template: ({ source, index, depths }) => templateMayStart(source, index, depths)
};
const KINDS = ['space', 'comment', 'regex', 'string', 'template', 'word', 'punctuation'];
const isAllowed = (kind, state) => KIND_CONDITIONS[kind]?.(state) ?? true;

function matchAt(kind, { source, index }) {
  const pattern = PATTERNS[kind];
  pattern.lastIndex = index;
  return { kind, text: pattern.exec(source)?.[0] };
}

const hasText = token => token.text !== undefined;
const nextToken = state => KINDS.filter(kind => isAllowed(kind, state)).map(kind => matchAt(kind, state)).find(hasText);

const closesExpression = text => text[0] === '}' ? -1 : undefined;
const afterTemplate = (text, depths) => depths.slice(0, closesExpression(text)).concat(text.endsWith('${') ? [0] : []);
const DEPTH_CHANGES = { '{': 1, '}': -1 };
const afterPunctuation = (text, depths) => depths.length ? depths.with(-1, depths.at(-1) + (DEPTH_CHANGES[text] ?? 0)) : depths;
const DEPTHS_AFTER = { template: afterTemplate, punctuation: afterPunctuation };
const depthsAfter = ({ kind, text }, depths) => DEPTHS_AFTER[kind]?.(text, depths) ?? depths;
const isCode = token => token.kind !== 'space' && token.kind !== 'comment';

const stateAfter = (state, token) => ({
  source: state.source,
  index: state.index + token.text.length,
  depths: depthsAfter(token, state.depths),
  previous: isCode(token) ? token : state.previous
});

function readToken(state, tokens) {
  const token = nextToken(state);
  tokens.push(token);
  return stateAfter(state, token);
}

function tokenize(source) {
  const tokens = [];
  let state = { source, index: 0, depths: [], previous: undefined };
  while (state.index < source.length) state = readToken(state, tokens);
  return tokens;
}

const textOf = token => token.text;
const ofKinds = (tokens, kinds) => tokens.filter(token => kinds.includes(token.kind)).map(textOf);
const broken = (rules, texts) => rules.filter(([, pattern]) => texts.some(text => pattern.test(text))).map(([name]) => name);

function findViolations(source) {
  const tokens = tokenize(source);
  const markup = ofKinds(tokens, ['string', 'template']);
  const comments = ofKinds(tokens, ['comment']);
  const code = ofKinds(tokens, ['space', 'string', 'template', 'word', 'punctuation']).join('');
  return [...broken(MARKUP_RULES, markup), ...broken(CODE_RULES, [code, ...comments])];
}

const parse = source => spawnSync(process.execPath, ['--input-type=module', '--check'], { input: source, encoding: 'utf8' });

const scripts = root => readdirSync(root, { recursive: true }).filter(name => name.endsWith('.js')).sort();
const files = scripts(UI);
const reviewFiles = scripts(REVIEW_UI);

for (const name of ['charts.js', 'format.js', 'tables.js']) test(`the UI holds ${name}`, () => assert.ok(files.includes(name)));

for (const name of ['app.js', 'api.js', 'doc.js', 'escape.js', 'render.js', 'state.js']) {
  test(`the review UI holds ${name}`, () => assert.ok(reviewFiles.includes(name)));
}

function assertParses(source) {
  const result = parse(source);
  assert.equal(result.status, 0, result.stderr);
}

const assertClean = source => assert.deepEqual(findViolations(source), []);

function checkModule(label, path) {
  const source = readFileSync(path, 'utf8');
  test(`${label} parses as an ES module`, assertParses.bind(undefined, source));
  test(`${label} obeys the CSP and has no comment`, assertClean.bind(undefined, source));
}

files.forEach(name => checkModule(name, join(UI, name)));
reviewFiles.forEach(name => checkModule(`review-ui/${name}`, join(REVIEW_UI, name)));

const PAGE_RULES = [
  ['inline script', /<script\b(?![^>]*\bsrc=)[^>]*>/i],
  ['style element', /<style\b/i],
  ['style attribute', /\sstyle\s*=/i],
  ['inline handler', /\son[a-z]+\s*=/i],
  ['HTML comment', /<!--/],
  ['javascript URL', /javascript:/i]
];

const pageViolations = html => PAGE_RULES.filter(([, pattern]) => pattern.test(html)).map(([name]) => name);

test('review-ui/index.html has no inline script, style, handler or comment', () => {
  assert.deepEqual(pageViolations(readFileSync(join(REVIEW_UI, 'index.html'), 'utf8')), []);
});

test('review-ui/index.html loads only its own stylesheet and module', () => {
  const html = readFileSync(join(REVIEW_UI, 'index.html'), 'utf8');
  assert.match(html, /<link rel="stylesheet" href="\/assets\/styles\.css">/);
  assert.match(html, /<script type="module" src="\/assets\/app\.js"><\/script>/);
});

test('review-ui/styles.css has no comment and no import', () => {
  const css = readFileSync(join(REVIEW_UI, 'styles.css'), 'utf8');
  assert.doesNotMatch(css, /\/\*|@import|url\(/);
});

const PAGE_FORBIDDEN = [
  ['<script>go()</script>', 'inline script'],
  ['<style>a{}</style>', 'style element'],
  ['<p style="color:red">', 'style attribute'],
  ['<b onclick="go()">', 'inline handler'],
  ['<!-- note -->', 'HTML comment'],
  ['<a href="javascript:go()">', 'javascript URL']
];

for (const [html, rule] of PAGE_FORBIDDEN) test(`${rule} is found in the page ${html}`, () => assert.ok(pageViolations(html).includes(rule)));

test('a module script with a src is allowed in the page', () => {
  assert.deepEqual(pageViolations('<script type="module" src="/assets/app.js"></script>'), []);
});

test('the parser check rejects a broken module', () => assert.notEqual(parse('export const a = ;').status, 0));

test('the parser check accepts a module with imports', () => {
  assert.equal(parse("import { b } from './b.js';\nexport const a = b;").status, 0);
});

const FORBIDDEN = [
  ['const a = `<i style="color:red">`;', 'style attribute'],
  ['const a = `<i ${b}style=x>`;', 'style attribute'],
  ["node.setAttribute('style', value);", 'style attribute'],
  ["const a = '<style>';", 'style element'],
  ['const a = `<b class="x" onclick="go()">`;', 'inline handler'],
  ["const a = '<b onfocus=go()>';", 'inline handler'],
  ['eval(text);', 'eval'],
  ['const f = new Function("a");', 'new Function'],
  ['const a = 1; // note', 'comment'],
  ['const a = /* note */ 1;', 'comment'],
  ['const a = `${b /* note */}`;', 'comment'],
  ['const a = `${{ b: `${c}` }.b}`; // note', 'comment'],
  ['const a = b.replace(/[/"\']/g, c); // note', 'comment'],
  ["const a = '<!-- note -->';", 'HTML comment']
];

for (const [source, rule] of FORBIDDEN) {
  test(`${rule} is found in ${source}`, () => assert.ok(findViolations(source).includes(rule)));
}

const ALLOWED = [
  "const url = 'http://127.0.0.1/';",
  'const a = b / c / d;',
  'const a = s.replace(/[&<>"\']/g, c => c);',
  'const a = `${x ? `//${y}` : ""}`;',
  'element.style.left = x;',
  'const once = 1; const style = 2;',
  'const a = `<rect fill="var(--c0)" width="${w}"/>`;'
];

for (const source of ALLOWED) test(`${source} is allowed`, () => assert.deepEqual(findViolations(source), []));
