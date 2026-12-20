# Seams and dependency breaking in TypeScript

Addition (not in the book). The book has no TypeScript. This file maps each technique family to TypeScript. Every example type-checks with `tsc --noEmit --strict`.

TypeScript differs from the book's languages in 5 ways that matter here:

1. **Structural typing.** Any object with the right members fits a type. A fake needs no `implements` clause, and Extract Interface is often a type declaration only.
2. **Default parameters.** A constructor or a function can take a new last parameter with the real object as its default. No caller changes. This makes Parameterize Constructor and Parameterize Method cheap.
3. **Modules as seams.** Code that imports its dependencies directly has a link seam: the test runner can replace the module. This is common and has risks.
4. **Classes are open at run time.** Every method can be overridden or replaced on an instance or a prototype, except `#private` members.
5. **Types are erased.** A type parameter cannot change which class is created. `instanceof` checks are run-time checks that a structural fake fails.

## Map of the catalog

| Book technique | TypeScript form | Maps? |
|---|---|---|
| Extract Interface | `interface` with the used members, or `Pick<Real, "a" \| "b">` | yes, cheap |
| Extract Implementer | `interface X` plus `class ProdX implements X`. Each `new X()` fails and lists itself | yes |
| Parameterize Constructor | an optional last parameter with the real object as default | yes, cheap |
| Parameterize Method | an optional last parameter, or a new name | yes |
| Subclass and Override Method | `class extends Real { override m() {} }`. Needs `protected`, not `private` | yes |
| Extract and Override Call | a `protected` method that calls the import, overridden in a test subclass | yes |
| Extract and Override Factory Method | works, but subclass field initializers run after the base constructor | yes, with a hazard |
| Extract and Override Getter | a `protected` getter with `??=` lazy creation | yes |
| Supersede Instance Variable | a setter. Mark it by name | yes |
| Introduce Static Setter | an exported `setXForTesting()` on a module-level variable | yes, with shared state |
| Encapsulate Global References | gather module-level `let` values into 1 object and inject it | yes |
| Introduce Instance Delegator | wrap exported functions in an object and inject it | yes |
| Expose Static Method | an exported module function | yes, preferred |
| Break Out Method Object | a class with a constructor and `run()` | yes |
| Pull Up Feature, Push Down Dependency | `abstract class` | yes |
| Adapt Parameter | a narrow interface. Often not needed, because a literal fits | rarely needed |
| Pass Null | `null as unknown as Dep`. Any use throws `TypeError` | yes |
| Link Substitution | module mock (`vi.mock`, `jest.mock`), an import map, a path alias | yes |
| Text Redefinition | prototype assignment or `vi.spyOn(..).mockImplementation(..)`, restored after each test | yes |
| Replace Function with Function Pointer | a function held in a mutable property or module variable | yes |
| Template Redefinition | the type part only. A value must still be passed in | partly |
| Definition Completion | none | no |

## Structural fake and Parameterize Constructor

Declare an interface with only the members the code uses. Add an optional constructor parameter whose default is the real object. The default expression runs only when the argument is missing, so production builds the same object as before.

```ts
export class SmtpMailer {
  constructor(private host: string) {}
  send(to: string, body: string): boolean {
    return this.host.length > 0 && to.length > 0 && body.length > 0;
  }
  close(): void {}
}

export type Mailer = Pick<SmtpMailer, "send">;

export class Invoicer {
  constructor(
    private rate: number,
    private mailer: Mailer = new SmtpMailer("mail.example"),
  ) {}

  bill(to: string, hours: number): number {
    const total = hours * this.rate;
    this.mailer.send(to, `total ${total}`);
    return total;
  }
}

const sent: Array<[string, string]> = [];
const fake: Mailer = {
  send(to, body) {
    sent.push([to, body]);
    return true;
  },
};
const total: number = new Invoicer(50, fake).bill("ana", 3);
export const check: boolean = total === 150 && sent[0][1] === "total 150";
```

Warnings:

- Code that checks `mailer instanceof SmtpMailer` rejects a structural fake. Search for `instanceof` on the type before you choose a structural fake.
- A class with a `private` or `#private` field is not structurally the same as another class with the same field. A plain interface or `Pick` avoids this.
- Keep the default value exactly the old creation expression. A changed default is a behavior change for every caller that omits the argument.

## Subclass and Override Method, and `protected`

A subclass cannot override a `private` member, and an ES `#private` member is never reachable. Change `private` to `protected` on the method to override.

```ts
export class Report {
  render(rows: number[]): string {
    const sum = rows.reduce((a, b) => a + b, 0);
    this.publish(`sum=${sum}`);
    return `rows=${rows.length}`;
  }

  protected publish(line: string): void {
    throw new Error(`no network in this build: ${line}`);
  }
}

class RecordingReport extends Report {
  published: string[] = [];
  protected override publish(line: string): void {
    this.published.push(line);
  }
}

const r = new RecordingReport();
export const out: string = r.render([2, 3]);
export const seen: string[] = r.published;
```

## Extract and Override Factory Method: the field initializer hazard

The base constructor calls the override before the subclass field initializers run. An override that reads its own field sees `undefined`. Keep the override self-contained, or prefer Parameterize Constructor.

```ts
interface Conn {
  query(sql: string): string[];
}

class Repo {
  protected conn: Conn;
  constructor() {
    this.conn = this.makeConn();
  }
  protected makeConn(): Conn {
    return { query: (sql) => [`live:${sql}`] };
  }
  names(): string[] {
    return this.conn.query("select name");
  }
}

class BrokenTestRepo extends Repo {
  rows: string[] = ["ana"];
  protected override makeConn(): Conn {
    const rows = this.rows;
    return { query: () => rows };
  }
}

class TestRepo extends Repo {
  protected override makeConn(): Conn {
    return { query: () => ["ana"] };
  }
}

export const good: string[] = new TestRepo().names();
export const broken: string[] = new BrokenTestRepo().names();
```

`broken` holds `undefined` at run time, typed as `string[]`. The type checker does not see the hazard.

## `this` binding

A method passed as a callback loses `this`. An arrow-function property keeps it, but it lives on the instance, not on the prototype. So a prototype spy or a subclass method does not replace an arrow-function property that the base class sets.

```ts
class Ticker {
  count = 0;
  tick(): void {
    this.count += 1;
  }
  tickArrow = (): void => {
    this.count += 1;
  };
}

const t = new Ticker();
const loose: () => void = t.tick;
const bound: () => void = t.tick.bind(t);
const arrow: () => void = t.tickArrow;
bound();
arrow();
export const counted: number = t.count;
export const unsafe: () => void = loose;
```

Before you override or spy on a method, check whether it is a method or an arrow property. To make an arrow property replaceable, convert it to a method and bind it where it is passed. That is a structure commit of its own.

## Module substitution and its risks

When code imports a dependency directly, the test runner can replace the module. This is a link seam. Its enabling point is the test file.

```ts
import { vi, it, expect, afterEach } from "vitest";

vi.mock("./mailer", () => ({
  send: vi.fn(() => true),
}));

afterEach(() => {
  vi.clearAllMocks();
});

it("sends one mail for one invoice", async () => {
  const mailer = await import("./mailer");
  const { billOne } = await import("./invoice");
  billOne("ana");
  expect(vi.mocked(mailer.send)).toHaveBeenCalledTimes(1);
});
```

Risks:

1. The mock replaces the module for the whole test file. Every test in that file sees it. Reset it in `afterEach`.
2. `vi.mock` and `jest.mock` are hoisted above the imports. A variable that the factory reads must be declared with the `vi.hoisted` helper or inside the factory.
3. ESM imports are read-only live bindings. A test cannot assign `mailer.send = fake`. Use the runner's mock, or an injected function.
4. The path string must match how the code under test imports the module. A different path, or a re-export through an index file, can leave the real module in place with no error.
5. The enabling point is far from the code. A reader of `invoice.ts` does not see that tests replace `./mailer`.

Prefer an injected parameter for new seams. Use a module mock when the import is used in many places and no test protects the edit to inject it.

## Function held in a property: Replace Function with Function Pointer

Functions are values. Hold the dependency in a property that defaults to the import. Callers do not change.

```ts
function realNow(): number {
  return Date.now();
}

export const clock = { now: realNow };

export function isExpired(deadlineMs: number): boolean {
  return clock.now() > deadlineMs;
}

const saved = clock.now;
clock.now = () => 1_000;
export const expired: boolean = isExpired(999);
clock.now = saved;
```

This is a global seam. Under parallel workers each test file has its own module instance, but the tests inside 1 file share it. Restore it after each test.

## Pass Null

```ts
interface Audit {
  record(event: string): void;
}

export function total(items: number[], audit: Audit): number {
  void audit;
  return items.reduce((a, b) => a + b, 0);
}

export const five: number = total([2, 3], null as unknown as Audit);
```

Any use of `audit` throws `TypeError` at run time. Under `strict`, the double cast is required. Use it in tests only.

## Notes for each family

- **Lean on the Compiler:** works only with `strict` on and no `any` on the path. `any`, `as` casts, `obj[key]` access, optional interface members, and plain `.js` files hide uses. Read [safe-edit-disciplines.md](safe-edit-disciplines.md).
- **Preserve Signatures:** keep optional parameters and default values in the same order. A default moved to the call site changes behavior when a caller passes `undefined`.
- **Template Redefinition:** a type parameter is erased. You must also pass an instance or a constructor value, which is Parameterize Constructor.
- **Static setters:** test runners isolate module state per test file, not per test. Reset module state in `afterEach`.
- **Dependency-injection containers:** when a framework builds the object graph, the seam is the container registration. Register the fake in the test module of the container, not inside the class.
