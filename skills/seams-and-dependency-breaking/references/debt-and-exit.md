# Debt and exit

Every dependency-breaking technique leaves debt: wider visibility, a test-only setter, an odd class shape, a duplicate definition (WELC ch 25). The book accepts it as temporary and says to clean up once tests exist, but gives no procedure. This file gives the debt of each technique, how to record it, and the procedure to pay it.

## The debt of each technique

| Technique | Debt it leaves | Risk if it stays | Exit move, after tests exist |
|---|---|---|---|
| Pass Null | none in production | none | none |
| Extract Interface | an interface with 1 production implementation | low | keep it if it names a role. Rename it if it names an implementation |
| Extract Implementer | creation sites that name the production class | low | move creation behind a factory or a constructor parameter |
| Parameterize Constructor | a second constructor that only tests call | production starts to call it and spreads the parameter type | make the callers pass the dependency, and delete the old constructor. Or keep both and document the roles |
| Parameterize Method | a second method that only tests call | confusion between 2 entry points | fold them into 1 method that takes the dependency |
| Extract and Override Factory Method | an overridable method called from a constructor | an override reads fields that are not set yet | replace with Parameterize Constructor |
| Extract and Override Getter | a lazy getter, a field that is empty until first use | a direct field read gets "empty". The side effect moves in time | replace with constructor injection. Remove the lazy creation |
| Supersede Instance Variable | a test-only setter | production calls it, and behavior depends on history | inject the dependency in the constructor. Delete the setter |
| Subclass and Override Method | widened visibility, overridable methods | a production subclass overrides them | inject the dependency. Narrow the visibility |
| Extract and Override Call | a 1-line delegating method | low | inject the called function or object. Inline the method |
| Replace Global Reference with Getter | an overridable getter for a global | the global stays | pass the dependency in. Delete the getter |
| Introduce Static Setter | a static setter, a relaxed constructor, shared state | tests leak into each other. Production calls the setter. A second instance appears | pass the dependency in. Delete the setter. Restore the constructor guard if a single instance is a real need |
| Encapsulate Global References | 1 global instance, prefixed references | the global stays | pass the instance in. Delete the global |
| Introduce Instance Delegator | statics and delegators side by side | 2 ways to call the same code | move the bodies into the instance methods. Delete the statics |
| Expose Static Method | a static method with no clear owner | wide calls to it | move it to its owner, for example the parameter's class. Restrict access |
| Break Out Method Object | widened visibility on the original class, a back reference | callers use the new public methods | narrow the visibility. Give the method object only the data it needs |
| Pull Up Feature | features split over 2 classes | a weak, confusing split | move the bad dependency into its own object. Fold the classes together |
| Push Down Dependency | an inheritance split by environment | every new environment needs a subclass | pull pure parts up. Delegate environment calls to a separate object |
| Adapt Parameter | a wrapper with no unit test | the wrapper drifts from the old behavior | add a contract test. Keep the narrow interface |
| Primitivize Parameter | exposed internals, copied data, untested conversion code | the real dependency work never happens | bring the class under test. Fold the function back, or wrap it in a small class |
| Link Substitution | a fake library, a separate test executable | the fake drifts from the real library | add a contract test. Replace with an object seam where possible |
| Definition Completion | duplicate definitions of 1 class | 2 bodies to keep, a confused debugger | delete them soon after the class is under test |
| Header fake definitions | a separate test program and fake definitions | upkeep forever | remove them as the classes become testable |
| Replace Function with Function Pointer | a pointer table | a pointer not set before use | low: document the initialization. Keep it if production uses it |
| Preprocessing seam | macros and test includes in production source | macros hide bugs | replace with a function pointer or an object seam |
| Template Redefinition | a generic type and an alias | slower builds (C++ headers) | low in Rust. Keep it if it is a real design seam |
| Text Redefinition | a hidden replacement in a test file | leaks into later tests | replace with an object seam. Restore after each test until then |
| Thin wrapper, Skin and Wrap | a mirror layer | drifts with library versions | add a contract test. Keep it: it is the library boundary |
| Responsibility-Based Extraction | API-bound bodies without unit tests | your logic hides in them | move any logic out of the extracted bodies. Add contract tests |
| Extract command and query methods | awkward method boundaries, poor names | a method that breaks when called twice | rename and reshape under tests |

## Record the debt

Addition (not in the book). The debt list, the guard, the exit checklist and the rule for which seams to keep are additions.

After each structure commit, add 1 row to the debt list. Keep the list in the pull request description, or in the notes file of the task.

| Commit | Technique | Where | Debt | Exit move | Guard |
|---|---|---|---|---|---|
| `a1b2c3d` | Parameterize Constructor | `Checker::with_receiver` | second constructor | callers pass the receiver | none |
| `d4e5f6a` | Introduce Static Setter | `Rates::set_for_tests` | static setter, shared state | pass `Rates` in | test-only build flag on the setter |

"Guard" is what stops production from using the debt: a test-only build flag, a lint rule, a text search in the build for a marker name such as `supersede` or `for_testing`, or a run-time alarm.

## Exit checklist

Run this only when the characterization tests from `characterization-tests` exist for the area and pass. Each exit move is a structure commit of its own, under those tests. Do not mix it with the behavior change.

1. Read the debt list. Order it: high risk first (test-only setters, shared global state, production-reachable test constructors), then medium, then low. Check: each row has a risk.
2. For each row, confirm that the tests cover the code the exit move touches. Use a deliberate break: change 1 line in that code and run the tests. Check: a test fails. Revert the line. If no test fails, the exit move is not safe yet: hand the gap to `characterization-tests` first.
3. Apply the exit move from the table, with the disciplines of [safe-edit-disciplines.md](safe-edit-disciplines.md). Check: the build is clean, and the tests pass with the same count.
4. Search for the marker names of the removed debt. Check: no hit in production code.
5. Commit with a message that names the debt row. Remove the row from the list.
6. Repeat until the list holds only rows you keep on purpose. For each kept row, write 1 sentence of reason, for example "the trait is now a real design seam".

## When to keep a seam

Not every seam is debt. Keep a seam when:

- It names a role in the domain, not a test need (a `Clock`, a `MailSender`, a repository).
- Production has, or will soon have, a second implementation.
- It is the boundary to a library or an outside service.

Remove a seam when only tests use it, it has a marker name, or it widens access to state that callers can break.
