---
name: complexity-sweep
description: Use when horch ledger complexity or the complexity-sweep finish step reports findings on your change. Names the code shape that clears each metric (scope depth, live variables, Halstead, maintainability, global data, essential complexity, Clippy cognitive complexity, GDScript cyclomatic complexity) and the moves that are forbidden.
---

# Complexity sweep

The complexity-sweep finish step runs the project's analyzer on every function that your diff changes. TypeScript, JavaScript and Python go to the static analyzer with the nearest config. Rust goes to Clippy. GDScript goes to `scripts/godot/gdcomplexity.py`. This skill gives the shapes that clear findings. `code-standard` rule 4 (function shape) and rule 8 (tests) govern every refactor here. Longer synthetic before/after examples are in `references/examples.md`.

## 1. Workflow

1. Run `horch ledger complexity`. Exit 0 means no findings. Exit 1 means findings. Exit 2 means no analysable file: your diff changes no file that an analyzer reads, and the finish step does not apply. On exit 2, go to step 7.
2. Read every finding. The finish note shows at most 10. Fix all of them, not only the 10 that finish displays.
3. For each finding, confirm that its line is a function definition in your diff. If the line is a comment, a call or an expression, the parser is wrong. Report it to the orchestrator with the file, the line and the metric. Do not rewrite the code.
4. Pick the matching shape in section 2. Use the threshold from the nearest config, not a remembered number.
5. Refactor by `code-standard` rule 4. Each extracted function takes its inputs as parameters.
6. Run `horch ledger complexity` again. Repeat steps 2 to 5 until it exits 0.
7. Run the project tests. A refactor that breaks a test is not done.
8. Commit, then run `horch ledger finish`.

## 2. Shapes per metric

### scopeDepthRatio, scopeDepthWeightedLoc

This is the most frequent finding. The cause is a callback or predicate with its own condition, loop or error handling, nested inside another function. Name it at module scope and pass its inputs.

Bad:

```js
form.on("change", e => { if (e.field.required) missing.delete(e.field.name); });
```

Good:

```js
function clearMissing(missing, event) {
  if (event.field.required) missing.delete(event.field.name);
}
form.on("change", clearMissing.bind(undefined, missing));
```

The same shape applies to `page.evaluate` bodies, event handlers, `.map`/`.filter` predicates and returned closures.

### Tests: scopeDepthRatio, abcScore, halsteadEffort, maintainabilityIndex

Register tests at top level. Give each test 1 scenario. Put shared setup in named fixture builders.

Bad:

```ts
describe("cart", () => {
  it("adds items, applies a coupon and empties", () => {
    cart.add(pen); expect(cart.total()).toBe(150);
    cart.applyCoupon("TEN"); expect(cart.total()).toBe(135);
  });
});
```

Good:

```ts
it("cart adds an item", () => expect(cartWith(pen).total()).toBe(150));
it("cart applies a coupon", () => expect(discounted(cartWith(pen)).total()).toBe(135));
```

### peakLiveVariables, variableSpan, halsteadEffort

Separate the work on 1 item from the traversal and the aggregation. Declare each value in the phase that uses it.

Bad:

```js
let longest = "", total = 0;
for (const line of lines) for (const word of line.split(" ")) {
  total += word.length;
  if (word.length > longest.length) longest = word;
}
```

Good:

```js
const words = lines.flatMap(wordsOf);
return { total: words.reduce(addLength, 0), longest: words.reduce(longer, "") };
```

For variableSpan, move a declaration down to its first use, or pass only that phase's inputs to a named helper.

### maintainabilityIndex

Build configuration and acquire or release resources in named operations. Keep the orchestration function to the sequence of steps.

Bad:

```ts
const chart = new Chart(canvas);
chart.configure({ title: "Sales", series: sales.map(amountOf), axes: {/* 20 lines */} });
chart.draw();
```

Good:

```ts
const chart = new Chart(canvas);
chart.configure(salesOptions(sales));
chart.draw();
```

### globalDataComplexity

Pass state and dependencies as parameters. Do not read several module globals inside 1 function.

Bad: `function sendInvoice() { mailer.send(customer.email, TEMPLATE); }`

Good: `function sendInvoice(mailer, customer, template) { mailer.send(customer.email, template); }`

### essentialComplexity

Use a lookup table for cases that differ only in data. Keep each real exception in an explicit branch.

Bad:

```js
if (file.hidden) return "ghost";
if (file.type === "image") return imageIcon(file);
if (file.type === "folder") return folderIcon(file);
return "page";
```

Good:

```js
const ICON_BY_TYPE = new Map([["image", imageIcon], ["folder", folderIcon]]);
if (file.hidden) return "ghost";
return ICON_BY_TYPE.get(file.type)?.(file) ?? "page";
```

### Rust: clippy::cognitive_complexity, too_many_lines, too_many_arguments

Split a long function or test into named setup, action and assertion helpers. Keep every check. For too_many_arguments, group the values that travel together into a struct that the domain already names.

Bad:

```rust
#[test]
fn hung_fetch_is_rescued() { /* start, poll the deadline, kill, 12 inline asserts */ }
```

Good:

```rust
#[test]
fn hung_fetch_is_rescued() {
    let fleet = start_fetch();
    wait_for_termination(&fleet);
    assert_rescue_runs(&fleet);
}
```

### GDScript: gdcomplexity.py (cyclomaticComplexity, parameterCount)

Use the same shapes. The analyzer reports an inner-class function as `Inner.func`. Find that function, then name the branch or loop body as its own function. Use a `Dictionary` lookup for data-only `match` arms. For parameterCount, pass a `Resource` or a typed object that the code already uses.

## 3. Forbidden moves

Never clear a finding with one of these moves:

- A suppression: `#[allow(clippy::...)]`, `eslint-disable`, `# noqa` or a config exclude. It hides the code from the gate and the next reader.
- A threshold raise in any config. The threshold belongs to the project, not to your task.
- A skipped or deleted test, or a removed assertion. The behavior check is the reason the code can be refactored safely.
- An inline lambda or immediately invoked function that hides branches. The complexity stays, and the analyzer no longer sees it.
- A helper with no distinct job, such as `part2(a, b, c, d)` that continues half of a loop. It moves the score and makes the code harder to read.
- Tuple or object packing to lower a live-variable count. It hides the same values in 1 name.
- A waiver request for code that your diff owns. Report a reproducible parser or diff-base defect instead, with the file, the line and the metric.
