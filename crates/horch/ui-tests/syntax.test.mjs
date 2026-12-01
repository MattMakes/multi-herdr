import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { readdirSync, readFileSync } from 'node:fs';
import { join, relative } from 'node:path';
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
  ['eval', /\beval\b/],
  ['new Function', /\bFunction\s*\(/],
  ['style attribute', /setAttribute\(\s*["'`]style["'`]/]
];

function regexMayFollow(token) {
  if (!token) return true;
  if (token.kind === 'word') return REGEX_KEYWORDS.has(token.text);
  return token.kind === 'punctuation' && !')]}'.includes(token.text);
}

function matchAt(kind, source, index) {
  const pattern = PATTERNS[kind];
  pattern.lastIndex = index;
  return pattern.exec(source)?.[0];
}

function candidates(previous, templateDepths) {
  const kinds = ['space', 'comment'];
  if (regexMayFollow(previous)) kinds.push('regex');
  kinds.push('string');
  return templateDepths.at(-1) === 0 ? [...kinds, 'template', 'word', 'punctuation'] : [...kinds, 'word', 'punctuation'];
}

function nextToken(source, index, previous, templateDepths) {
  const opensTemplate = source[index] === '`';
  const kinds = opensTemplate ? ['template'] : candidates(previous, templateDepths);
  for (const kind of kinds) {
    const text = matchAt(kind, source, index);
    if (text) return { kind, text };
  }
  throw new Error(`no token at ${index}`);
}

function trackTemplate({ kind, text }, depths) {
  if (kind === 'template') {
    if (text[0] === '}') depths.pop();
    if (text.endsWith('${')) depths.push(0);
  }
  if (kind !== 'punctuation' || !depths.length) return;
  if (text === '{') depths[depths.length - 1] += 1;
  if (text === '}') depths[depths.length - 1] -= 1;
}

function tokenize(source) {
  const tokens = [];
  const depths = [];
  let previous;
  for (let index = 0; index < source.length;) {
    const token = nextToken(source, index, previous, depths);
    trackTemplate(token, depths);
    tokens.push(token);
    if (token.kind !== 'space' && token.kind !== 'comment') previous = token;
    index += token.text.length;
  }
  return tokens;
}

function findViolations(source) {
  const tokens = tokenize(source);
  const found = tokens.some(token => token.kind === 'comment') ? ['comment'] : [];
  const markup = tokens.filter(token => token.kind === 'string' || token.kind === 'template');
  for (const [name, pattern] of MARKUP_RULES) {
    if (markup.some(token => pattern.test(token.text))) found.push(name);
  }
  const code = tokens.filter(token => token.kind !== 'comment' && token.kind !== 'regex').map(token => token.text).join('');
  for (const [name, pattern] of CODE_RULES) if (pattern.test(code)) found.push(name);
  return found;
}

function parse(source) {
  return spawnSync(process.execPath, ['--input-type=module', '--check'], { input: source, encoding: 'utf8' });
}

const files = readdirSync(UI, { recursive: true }).filter(name => name.endsWith('.js')).sort();

test('the UI holds the 3 drawing modules', () => {
  for (const name of ['charts.js', 'format.js', 'tables.js']) assert.ok(files.includes(name), `${name} is missing`);
});

for (const name of files) {
  const path = join(UI, name);
  test(`${relative(UI, path)} parses as an ES module and obeys the CSP`, () => {
    const source = readFileSync(path, 'utf8');
    const result = parse(source);
    assert.equal(result.status, 0, result.stderr);
    assert.deepEqual(findViolations(source), []);
  });
}

test('the parser check rejects a broken module', () => {
  assert.notEqual(parse('export const a = ;').status, 0);
  assert.equal(parse("import { b } from './b.js';\nexport const a = b;").status, 0);
});

test('each forbidden form is found', () => {
  const cases = [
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
  for (const [source, rule] of cases) assert.ok(findViolations(source).includes(rule), `${rule} not found in ${source}`);
});

test('allowed forms pass', () => {
  const cases = [
    "const url = 'http://127.0.0.1/';",
    'const a = b / c / d;',
    'const a = s.replace(/[&<>"\']/g, c => c);',
    'const a = `${x ? `//${y}` : ""}`;',
    'element.style.left = x;',
    'const once = 1; const style = 2;',
    'const a = `<rect fill="var(--c0)" width="${w}"/>`;'
  ];
  for (const source of cases) assert.deepEqual(findViolations(source), [], source);
});
