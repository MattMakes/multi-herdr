import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const UI = fileURLToPath(new URL('../ui/', import.meta.url));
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

const files = readdirSync(UI, { recursive: true }).filter(name => name.endsWith('.js')).sort();

for (const name of ['charts.js', 'format.js', 'tables.js']) test(`the UI holds ${name}`, () => assert.ok(files.includes(name)));

for (const name of files) {
  const source = readFileSync(join(UI, name), 'utf8');

  test(`${name} parses as an ES module`, () => {
    const result = parse(source);
    assert.equal(result.status, 0, result.stderr);
  });

  test(`${name} obeys the CSP and has no comment`, () => assert.deepEqual(findViolations(source), []));
}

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
