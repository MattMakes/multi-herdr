# Complexity sweep: longer examples

Every example is synthetic. The names and the domains are invented. Each TypeScript and JavaScript value is what the analyzer reports for the "Before" code with its default thresholds, as value over threshold. Use the thresholds of your nearest config. On the "After" code, the analyzer reports no finding at the error level.

## Nested callback: scopeDepthRatio 1.8 / 1.5

Before:

```ts
export function rowFormatter(separator: string = DEFAULT_SEPARATOR): RowFormatter {
  return (cells) => {
    const padded = cells.map(padCell);
    if (padded.length === 0) return "";
    return padded.join(separator) + "\n";
  };
}
```

After:

```ts
function formatRow(separator: string, cells: string[]): string {
  return cells.length === 0 ? "" : cells.map(padCell).join(separator) + "\n";
}

export function rowFormatter(separator: string = DEFAULT_SEPARATOR): RowFormatter {
  return formatRow.bind(undefined, separator);
}
```

`scopeDepthRatio` is now 1 in both functions. The inner function has a name, takes its inputs as parameters and sits at module scope.

## Nested callback inside a browser helper: scopeDepthRatio 2.25 / 1.5

Before:

```js
function watchCart(page, limit) {
  return page.evaluate((max) => {
    const rows = document.querySelectorAll(".cart-row");
    function priceOf(row) {
      const text = row.querySelector(".price").textContent;
      return Number(text.replace("$", ""));
    }
    for (const row of rows) {
      if (priceOf(row) > max) {
        row.classList.add("over-limit");
      }
    }
  }, limit);
}
```

After, with each inner function at module scope in its own file:

```js
function priceOf(row) {
  return Number(row.querySelector(".price").textContent.replace("$", ""));
}

function isOver(max, row) { return priceOf(row) > max; }

function markRow(row) { row.classList.add("over-limit"); }

function markCart(max) {
  const rows = [...document.querySelectorAll(".cart-row")];
  rows.filter(isOver.bind(undefined, max)).forEach(markRow);
}
```

The caller loads that file into the page:

```js
async function watchCart(page, limit) {
  await page.addScriptTag({ path: CART_HELPERS });
  return page.evaluate("markCart(" + JSON.stringify(limit) + ")");
}
```

`scopeDepthRatio` is now 1 or less in every function. A test can call each helper without `page.evaluate`.

## Resource lifetime: scopeDepthRatio 1.5 / 1.5

Before:

```ts
export async function openFeed(url: string): Promise<Feed> {
  const socket = await connect(url);
  const timer = setInterval(() => {
    if (socket.idle()) {
      socket.ping();
    }
  }, PING_MS);
  try {
    await socket.send(HELLO);
  } catch (error) {
    clearInterval(timer);
    await socket.end();
    throw new FeedError(url, { cause: error });
  }
  return {
    url,
    async stop() {
      clearInterval(timer);
      await socket.send(GOODBYE);
      await socket.end();
    },
  };
}
```

After:

```ts
function pingIfIdle(socket: Socket): void { if (socket.idle()) socket.ping(); }

class LiveFeed implements Feed {
  readonly #timer: Timer;

  constructor(readonly url: string, private readonly socket: Socket) {
    this.#timer = setInterval(pingIfIdle, PING_MS, socket);
  }

  async abort(error: unknown): Promise<never> {
    clearInterval(this.#timer);
    await this.socket.end();
    throw new FeedError(this.url, { cause: error });
  }

  async stop(): Promise<void> {
    clearInterval(this.#timer);
    await this.socket.send(GOODBYE);
    await this.socket.end();
  }
}

export async function openFeed(url: string): Promise<Feed> {
  const socket = await connect(url);
  const feed = new LiveFeed(url, socket);
  await socket.send(HELLO).catch(feed.abort.bind(feed));
  return feed;
}
```

`scopeDepthRatio` is now at most 1 in every function. `abort` owns the failure handling. `stop` owns the normal release.

## Setup and orchestration: maintainabilityIndex 50.31 / 60, variableSpan 22 / 20

Before:

```ts
export function drawSalesChart(canvas: Canvas, sales: Sale[]): Chart {
  const months = monthNames(sales);
  const options = {
    title: { text: "Sales by month", align: "center", size: 18 },
    legend: { position: "bottom", visible: sales.length > 1 },
    axes: {
      x: {
        labels: months,
        grid: false,
        rotate: months.length > 6 ? 45 : 0,
      },
      y: {
        min: 0,
        max: Math.max(...sales.map(amountOf)) * 1.1,
        ticks: 5,
        format: formatMoney,
      },
    },
    series: [{ kind: "bar", values: sales.map(amountOf), color: "teal" }],
    animation: { enabled: true, duration: 300 },
  };

  const chart = new Chart(canvas);
  chart.configure(options);
  chart.draw();
  return chart;
}
```

After:

```ts
function salesAxes(sales: Sale[]): Axes {
  const labels = monthNames(sales);
  const x = { labels, grid: false, rotate: labels.length > 6 ? 45 : 0 };
  const y = { min: 0, max: Math.max(...sales.map(amountOf)) * 1.1, ticks: 5, format: formatMoney };
  return { x, y };
}

function salesOptions(sales: Sale[]): ChartOptions {
  return {
    ...SALES_STYLE,
    legend: { position: "bottom", visible: sales.length > 1 },
    axes: salesAxes(sales),
    series: [{ kind: "bar", values: sales.map(amountOf), color: "teal" }],
  };
}

export function drawSalesChart(canvas: Canvas, sales: Sale[]): Chart {
  const chart = new Chart(canvas);
  chart.configure(salesOptions(sales));
  chart.draw();
  return chart;
}
```

The lowest `maintainabilityIndex` is now 68.3, and `variableSpan` is at most 5. `SALES_STYLE` holds the title and the animation, which do not depend on the input. `drawSalesChart` keeps only the sequence of steps.

## Fake with state and methods in 1 closure: variableSpan 25 / 20, scopeDepthRatio 1.71 / 1.5

Before:

```ts
export function createFakeStore(clock: Clock): FakeStore {
  const entries = new Map<string, Entry>();
  let hits = 0;
  let misses = 0;

  const read = (key: string): string | undefined => {
    const entry = entries.get(key);
    if (entry === undefined || entry.expires <= clock.now()) {
      entries.delete(key);
      misses += 1;
      return undefined;
    }
    hits += 1;
    return entry.value;
  };

  const write = (key: string, value: string, ttl: number): void => {
    if (ttl <= 0) {
      throw new Error("fake store: ttl must be positive");
    }
    entries.set(key, { value, expires: clock.now() + ttl });
  };

  return {
    read,
    write,
    stats: () => ({ hits, misses, size: entries.size }),
  };
}
```

After:

```ts
function requirePositive(ttl: number): void { if (ttl <= 0) throw new Error("fake store: ttl must be positive"); }

class MemoryStore implements FakeStore {
  readonly #entries = new Map<string, Entry>();
  #hits = 0;
  #misses = 0;

  constructor(private readonly clock: Clock) {}

  read(key: string): string | undefined {
    const value = this.#live(key)?.value;
    this.#count(value !== undefined);
    return value;
  }

  write(key: string, value: string, ttl: number): void {
    requirePositive(ttl);
    this.#entries.set(key, { value, expires: this.clock.now() + ttl });
  }

  stats(): StoreStats {
    return { hits: this.#hits, misses: this.#misses, size: this.#entries.size };
  }

  #count(hit: boolean): void {
    this.#hits += Number(hit);
    this.#misses += Number(!hit);
  }

  #live(key: string): Entry | undefined {
    const entry = this.#entries.get(key);
    if (entry && entry.expires > this.clock.now()) return entry;
    this.#entries.delete(key);
    return undefined;
  }
}

export function createFakeStore(clock: Clock): FakeStore {
  return new MemoryStore(clock);
}
```

`variableSpan` is now at most 3, and `scopeDepthRatio` is at most 1.25. When a factory returns an object whose methods share mutable state, use a class or a named state object.

## Multi-phase test: abcScore 41.19 / 30, halsteadEffort 1.983e+04 / 10000

Before:

```ts
it("adds items, applies a coupon, rejects a bad coupon and empties the cart", () => {
  const cart = new Cart();
  cart.add("pen", 2, 150);
  cart.add("book", 1, 1200);
  expect(cart.lines.length).toBe(2);
  expect(cart.total()).toBe(2 * 150 + 1200);
  expect(cart.lines[0]!.name).toBe("pen");

  const before = cart.total();
  cart.applyCoupon("TEN");
  expect(cart.total()).toBe(before - before / 10);
  expect(cart.coupon).toBe("TEN");
  expect(cart.messages).toEqual(["coupon TEN applied"]);

  const discounted = cart.total();
  expect(() => cart.applyCoupon("OLD")).toThrow("expired");
  expect(cart.total()).toBe(discounted);
  expect(cart.coupon).toBe("TEN");
  expect(cart.messages.length).toBe(2);

  cart.remove("pen");
  expect(cart.total()).toBe(1200 - 1200 / 10);
  cart.clear();
  expect(cart.lines).toEqual([]);
  expect(cart.total()).toBe(0);
  expect(cart.coupon).toBe(undefined);
});
```

After:

```ts
function filledCart(): Cart {
  const cart = new Cart();
  cart.add("pen", 2, 150);
  cart.add("book", 1, 1200);
  return cart;
}

function discountedCart(): Cart {
  const cart = filledCart();
  cart.applyCoupon("TEN");
  return cart;
}

it("adds items", () => {
  const cart = filledCart();
  expect(cart.lines.map(lineName)).toEqual(["pen", "book"]);
  expect(cart.total()).toBe(1500);
});

it("applies a coupon", () => {
  const cart = discountedCart();
  expect(cart.total()).toBe(1350);
  expect(cart.coupon).toBe("TEN");
  expect(cart.messages).toEqual(["coupon TEN applied"]);
});

it("rejects an expired coupon and keeps the first one", () => {
  const cart = discountedCart();
  expect(cart.applyCoupon.bind(cart, "OLD")).toThrow("expired");
  expect(cart.total()).toBe(1350);
  expect(cart.coupon).toBe("TEN");
  expect(cart.messages.length).toBe(2);
});

it("keeps the coupon when an item is removed", () => {
  const cart = discountedCart();
  cart.remove("pen");
  expect(cart.total()).toBe(1080);
});

it("clears the items and the coupon", () => {
  const cart = discountedCart();
  cart.clear();
  expect(cart.lines).toEqual([]);
  expect(cart.total()).toBe(0);
  expect(cart.coupon).toBe(undefined);
});
```

The highest `abcScore` is now 11.05, and the highest `halsteadEffort` is 892. Each test has 1 scenario and starts from a named fixture. Every check stayed.

## Describe wrapper: scopeDepthRatio 1.95 / 1.5, variableSpan 22 / 20

Before:

```ts
describe("recipe search", () => {
  let index: RecipeIndex;

  beforeEach(() => {
    index = new RecipeIndex();
    for (const name of ["apple pie", "apple tart", "plum cake"]) {
      index.add({ name, minutes: name.length * 5 });
    }
  });

  it("finds recipes by word", () => {
    const found = index.find("apple");
    expect(found.length).toBe(2);
    expect(found[0]!.name).toBe("apple pie");
  });

  describe("with a time limit", () => {
    it("drops slow recipes", () => {
      const found = index.find("apple", { maxMinutes: 45 });
      expect(found.map((r) => r.name)).toEqual(["apple pie"]);
    });

    it("returns nothing when all are slow", () => {
      const found = index.find("apple", { maxMinutes: 10 });
      expect(found).toEqual([]);
    });
  });
});
```

After:

```ts
function recipe(name: string): Recipe {
  return { name, minutes: name.length * 5 };
}

function names(recipes: Recipe[]): string[] {
  return recipes.map(nameOf);
}

function filledIndex(): RecipeIndex {
  return RecipeIndex.from(["apple pie", "apple tart", "plum cake"].map(recipe));
}

it("recipe search finds recipes by word", () => {
  expect(names(filledIndex().find("apple"))).toEqual(["apple pie", "apple tart"]);
});

it("recipe search with a time limit drops slow recipes", () => {
  expect(names(filledIndex().find("apple", { maxMinutes: 45 }))).toEqual(["apple pie"]);
});

it("recipe search with a time limit returns nothing when all are slow", () => {
  expect(filledIndex().find("apple", { maxMinutes: 10 })).toEqual([]);
});
```

`scopeDepthRatio` is now 1 in every function. The tests register at top level, and each test name carries the group name. A fixture builder replaces the shared variable and `beforeEach`.

## Iteration and aggregation: scopeDepthRatio 2.33 / 1.5, halsteadEffort 1.056e+04 / 10000

Before:

```js
function wordStats(lines) {
  let words = 0, letters = 0, longest = "";
  for (const line of lines) {
    for (const word of line.split(" ")) {
      if (word !== "") {
        words += 1;
        letters += word.length;
        if (word.length > longest.length) longest = word;
      }
    }
  }
  const mean = words === 0 ? 0 : Math.round((letters / words) * 10) / 10;
  return { words, letters, longest, mean, perLine: lines.length === 0 ? 0 : Math.round(words / lines.length) };
}
```

After:

```js
function wordsOf(line) { return line.split(" ").filter(Boolean); }
function longer(a, b) { return b.length > a.length ? b : a; }
function rounded(total, count, scale) { return count === 0 ? 0 : Math.round((total / count) * scale) / scale; }
function wordStats(lines) {
  const all = lines.flatMap(wordsOf);
  const letters = all.join("").length;
  return {
    words: all.length,
    letters,
    longest: all.reduce(longer, ""),
    mean: rounded(letters, all.length, 10),
    perLine: rounded(all.length, lines.length, 1),
  };
}
```

`halsteadEffort` of `wordStats` is now 1049. The traversal, the comparison and the rounding each have a name.

## Iteration with I/O: peakLiveVariables 9 / 7, scopeDepthRatio 1.75 / 1.5

Before:

```js
async function backup(files, target) {
  const started = Date.now(), done = [], failed = [];
  let bytes = 0;
  for (const file of files) {
    const data = await read(file);
    const sum = checksum(data);
    const copy = target + "/" + file;
    await write(copy, data);
    const written = checksum(await read(copy));
    if (written === sum) { done.push(file); bytes += data.length; }
    else failed.push({ file, sum, written });
  }
  return { done, failed, bytes, seconds: (Date.now() - started) / 1000 };
}
```

After:

```js
async function copyFile(file, target) {
  const copy = target + "/" + file;
  const data = await read(file);
  await write(copy, data);
  return { file, bytes: data.length, sum: checksum(data), written: checksum(await read(copy)) };
}

async function copyFiles(files, target) {
  const copies = [];
  for (const file of files) copies.push(await copyFile(file, target));
  return copies;
}

function matches(copy) { return copy.sum === copy.written; }
function differs(copy) { return !matches(copy); }
function addBytes(total, copy) { return total + copy.bytes; }
function fileOf(copy) { return copy.file; }
function mismatch({ file, sum, written }) { return { file, sum, written }; }

function report(copies, seconds) {
  const good = copies.filter(matches);
  const failed = copies.filter(differs).map(mismatch);
  return { done: good.map(fileOf), failed, bytes: good.reduce(addBytes, 0), seconds };
}

async function backup(files, target) {
  const started = Date.now();
  const copies = await copyFiles(files, target);
  return report(copies, (Date.now() - started) / 1000);
}
```

`peakLiveVariables` is now at most 4. Keep the I/O sequential, as `copyFiles` does. Do not replace a bounded loop with unbounded concurrency to lower a score.

## Policy dispatch: essentialComplexity 5 / 4

Before:

```js
function iconFor(file) {
  if (file.hidden) {
    return "ghost";
  }
  if (file.type === "image") {
    return file.width > file.height ? "landscape" : "portrait";
  }
  if (file.type === "audio") {
    return "note";
  }
  if (file.type === "folder") {
    return file.count === 0 ? "folder-empty" : "folder";
  }
  return "page";
}
```

After:

```js
function imageIcon(file) { return file.width > file.height ? "landscape" : "portrait"; }
function audioIcon() { return "note"; }
function folderIcon(file) { return file.count === 0 ? "folder-empty" : "folder"; }
function pageIcon() { return "page"; }
const ICON_BY_TYPE = new Map([["image", imageIcon], ["audio", audioIcon], ["folder", folderIcon]]);
function iconFor(file) {
  if (file.hidden) return "ghost";
  const icon = ICON_BY_TYPE.get(file.type) ?? pageIcon;
  return icon(file);
}
```

`essentialComplexity` of `iconFor` is now 2. The table holds the cases that differ only in their rule. The real exception, `hidden`, stays an explicit branch.

## Rust test assertions: clippy::cognitive_complexity

Each assertion macro expands to a branch, so a test with many inline assertions goes over the threshold.

Before:

```rust
#[test]
fn settings_load_from_file_and_defaults() {
    let settings = Settings::parse(FULL_FILE).unwrap();
    assert_eq!(settings.window.width, 1280);
    assert_eq!(settings.window.height, 720);
    assert_eq!(settings.audio.volume, 80);
    assert!(!settings.audio.muted);
    ...

    let settings = Settings::parse("").unwrap();
    assert_eq!(settings.window.width, 800);
    ...
}
```

After:

```rust
#[test]
fn settings_load_from_file_and_defaults() {
    let settings = Settings::parse(FULL_FILE).unwrap();
    assert_full_window(&settings);
    assert_full_audio(&settings);

    let settings = Settings::parse("").unwrap();
    assert_default_window(&settings);
    assert_default_audio(&settings);
}
```

The branches move out of the test body. Each helper checks 1 part of the settings. Every assertion stayed. A `...` line marks assertions that are left out.

## Parser artifacts: not a function

A finding can point at a line that is not a function definition:

- `peakLiveVariables` labelled `#`: the line is a comment inside a Python dictionary literal. Move the comment above the declaration. No code changes.
- `peakLiveVariables` labelled `enumerate`: the line is a dictionary comprehension at module scope. Name the list and build the dictionary with `zip`.
- `peakLiveVariables` labelled with a function name: the line is a call site, not the definition. A rewrite of the named function does not clear it. Name the list that the call passes.

Confirm the line first. Report a parser defect to the orchestrator with the file, the line and the metric.
