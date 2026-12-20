# The seam model

A seam is a place where the behavior of a program can change without an edit at that place (WELC ch 4). Every dependency-breaking technique either uses a seam that is already there or makes one with a small, mechanical edit. Learn to see seams first. Then the choice of technique is a choice between seams.

## Words

- **Seam**: a place where behavior can change without an edit at that place.
- **Enabling point**: the place where you select which behavior the seam uses. Every seam has exactly 1.
- **Separation**: the test removes the behavior of a dependency so that the code can run in the harness at all.
- **Sensing**: the test can see a value or an action that the code produces but does not return.
- **Fake**: a test-only implementation that replaces a real dependency. It returns fixed values (separation) or records what it receives (sensing).

The rule that makes a seam safe: the source text of the code under test is the same in the test build and in the production build. Only the enabling point differs. If you must delete or edit the problem line to run the test, you do not have a seam. You have a different program.

## The 3 seam types of the book

### Object seam

The call goes to a method of an object, and the object decides which body runs. The enabling point is the place that creates the object, or the argument list that receives it.

```text
function process(order, notifier):
    total = price(order)
    notifier.send(order.customer, total)      # seam: which `send` runs depends on `notifier`
    return total

# production: process(order, EmailNotifier())   <- enabling point
# test:       process(order, RecordingNotifier())
```

A call is not an object seam when the method creates the receiver itself (`notifier = EmailNotifier()` on the line before the call). Move the creation out first. See [catalog-object-techniques-1.md](catalog-object-techniques-1.md), Parameterize Constructor and Parameterize Method.

Object seams are the default choice in an object-oriented language (WELC ch 4). A reader sees them in the code. They also improve the design, because the same seam can carry a second production behavior later.

### Link seam

The build links a different definition of the same names. The enabling point is outside the program text: a build script, a linker line, a class path, a module resolver.

```text
# file billing.c calls  post_event(code, text)
# production build:  link  events_real.o
# test build:        link  events_fake.o    <- defines post_event, records its arguments
```

Use a link seam when the language has no object seam (procedural code) or when the dependency is called from so many places that an object seam would need a large edit. The best targets are "tell" calls: calls whose return value the caller ignores. For an "ask" call, a fake that returns a default value often sends the code down the wrong path. See [catalog-build-and-procedural.md](catalog-build-and-procedural.md).

### Preprocessing seam

A macro preprocessor replaces text before the compiler sees it. The enabling point is a define, for example `TESTING`.

```text
#include "real_db.h"
#include "test_overrides.h"     # empty unless TESTING is defined
# test_overrides.h, under TESTING:  #define db_update(acct, item)  record_update(acct, item)
```

Use it only in C and C++, and only for a dependency that is everywhere and has no better seam. Macros hide bugs, and conditional compilation makes several programs in 1 file (WELC ch 4).

## Seam types of modern languages

The book has 3 types. Modern languages give more places to make a decision. Each one below is an object seam, a link seam or a preprocessing seam in a new form.

Addition (not in the book).

| Seam type | What it is | Enabling point | Family |
|---|---|---|---|
| Trait or interface parameter | A field or a parameter whose type is a trait (Rust) or an interface (TypeScript, Java, C#, Go) | the caller or the constructor that passes the value | object |
| Generic parameter | A type parameter with a bound: `struct Port<S: Socket>` | the type argument at the creation site, or a type alias | object, resolved at compile time |
| Function value | A field or a parameter that holds a function or a closure | the place that sets the field or passes the function | object |
| Module substitution | The test runner or the build replaces a whole module: `vi.mock`, `jest.mock`, an import map, a path alias, a Cargo `[patch]` | the test file or the runner configuration | link |
| Conditional compilation | `#[cfg(test)]`, a Cargo feature, a build tag, a bundler define | the compiler flags of the test build | preprocessing |
| Runtime patching | The test replaces a method on a class or a module at run time: `jest.spyOn`, a prototype assignment, Python `monkeypatch` | the test file | link, at run time |

Order of preference, from best to worst, when more than 1 fits:

1. Trait or interface parameter, generic parameter, or function value. They are explicit, local, and safe under parallel tests.
2. Conditional compilation, only for code that is private to 1 module and tested from inside that module.
3. Module substitution or runtime patching. The enabling point is far from the code, and state can leak between tests.
4. A global that a test sets. Use it only when nothing above fits. See [hidden-inputs.md](hidden-inputs.md), "Global seams under parallel tests".

## Find the enabling point

1. Name the exact call or reference whose behavior the test must replace or observe. Check: you can point at 1 line.
2. Ask: "Where is the decision made about what this line does?" Walk outward: the line, the method, the creator of the object, the build. Check: you can name the enabling point.
3. Confirm that the test can reach the enabling point without an edit to the code under test. Check: you can write the test setup in words.
4. If the enabling point is outside the program text (a build file, a runner config), add a short note next to the test that says which file selects the fake. Check: a reader of the test finds the note.

## Seam inventory at 1 call

Before you choose a technique, list every seam you could use at the problem call (WELC ch 4). The list makes the options visible. Then choose.

Procedure:

1. Write the problem call down: its receiver, its name, its arguments, and what it does that the test cannot accept. Check: 1 line of text.
2. List the object seam: an overridable method, a trait field, a function field, or a parameter that would carry the call. Write its enabling point.
3. List the link seam: a module or library swap that would replace the called name. Write its enabling point.
4. List the preprocessing seam, if the language has one: a define or a `cfg` swap. Write its enabling point.
5. Choose the object seam unless the dependency is called from so many places that the object seam needs a wide edit and no tests protect that edit. Check: you can give 1 sentence of reason for the choice.

Example inventory for a method that calls a global function `post_error(code, text)`:

| Option | Edit to the code under test | Enabling point |
|---|---|---|
| Object seam: a method `post_error(code, text)` on the class that only calls the global, overridden in a test subclass (Extract and Override Call) | 1 new method that delegates. The call site now calls the method. | the place that creates the object |
| Object seam without inheritance: a function field `post_error` that defaults to the global | 1 new field, 1 changed call site | the constructor argument |
| Link seam: a test library that defines `post_error` | none | the test build |
| Preprocessing seam: a macro `post_error` under `TESTING` | 1 include line | the define |

## Sensing or separation, and how far to go

- For separation, the fake does nothing, or returns a neutral value that keeps the code on the path under test.
- For sensing, the fake records each call and its arguments in a list that the test reads. Start with the simplest record that the test needs: often the last call only. Add detail when a test needs it (WELC ch 4).
- A fake for an "ask" call must return a value that sends the code down the path under test. A default value (0, empty, null) often sends it down a different path. Check: the test asserts something that only the intended path produces.

## Limits

- A seam shows options. It does not tell you which option keeps the tests easy to keep. Use [decision-tree.md](decision-tree.md) to choose.
- Not every call is a seam. A direct call to a free function, a static method, or an inherent method of a concrete type is a seam only through the link or preprocessing route, until you route it through an object seam.
- A seam whose enabling point is hard to see (a build script, a global mock) surprises the next reader. Mark it.
