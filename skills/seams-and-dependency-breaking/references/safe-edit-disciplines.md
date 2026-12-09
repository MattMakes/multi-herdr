# Safe edit disciplines

Every dependency-breaking technique is done before tests exist. No test catches a mistake in the break. These disciplines are the protection (WELC ch 23, ch 25). Follow all of them on every break.

## Hyperaware editing

**When:** every edit during a break.

**Procedure:**

1. Before each edit, classify it: it changes behavior, or it does not. Check: you can say which, for this edit.
2. Edits that do not change behavior: whitespace, formatting, comments, a visibility modifier, a rename that the compiler checks everywhere, a move by copy.
3. Edits that change behavior: a changed literal in code that runs, a changed condition, a changed order of calls, a changed default value, the edit that connects a call to new code.
4. If an edit is in the second group, stop. It does not belong in a structure commit.
5. Run the fastest check you have after each small group of edits: the build, then the existing tests.

**Why it works:** you always know which kind of edit you make. A behavior edit cannot slip into a structure commit unnoticed.

**Limits:** it is attention, not a proof. It can fail. The diff review below is the backstop.

## Single-goal editing

**When:** every break, and every time you notice a second thing to change.

**Procedure:**

1. Write the 1 goal of the current edit in 1 sentence, for example "make `send` overridable". Check: 1 sentence with 1 verb.
2. When you see a second thing to change (a bad name, a bug, dead code), write it in a notes file or a ticket. Do not start it.
3. Complete the current edit. Build. Run the tests. Check: green.
4. Commit. Then take the next item from the list.

**Why it works:** each change is small and complete before the next starts. A failure points at 1 change.

**Limits:** it feels slower. It removes long repair phases, so it is faster overall.

## Preserve Signatures

**When:** every extract, move or wrap during a break: Parameterize Constructor, Extract and Override Call, Expose Static Method, Break Out Method Object, Introduce Instance Delegator, Pull Up Feature, Push Down Dependency, Skin and Wrap.

**Procedure for extracting a body into a new function:**

1. Copy the full parameter list of the original function, with types, as text. Do not retype it.
2. Write the new function declaration with an empty parameter list. Paste the copied list into it.
3. Write the call to the new function in the original body. Paste the copied list into the call. Delete the types, so only the names stay.
4. Copy the body by cut and paste. Do not retype a line.
5. Do not rename, reorder, regroup, retype or wrap a parameter. Do not add a helper type. Do not change a default value.
6. Check that the new name does not hide or shadow an existing function with the same name in a base type, a trait in scope, or an outer scope.
7. Check: the diff shows the old text and the new text as the same characters in a new place.

**Procedure for fields from parameters (Break Out Method Object):** copy the parameter list. Reformat it into field declarations only as far as the syntax needs: add separators, keep each type.

**Why it works:** copied text already compiles and runs. No new decision enters the code during the break. A rename tool in an editor gives the same guarantee, and you can prefer it when it exists.

**Limits:** the result is not good design. Improve it later, under tests. Adapt Parameter is the 1 technique that cannot preserve the signature: do its diff review twice.

Language notes:

- Rust: copy `&`, `&mut`, owned types, lifetimes and generic bounds exactly. `String` to `&str` is a signature change. `&mut self` becomes an explicit `&mut Type` parameter in a free function.
- TypeScript: keep optional parameters and default values in the same order. An omitted type annotation becomes `any` or an inferred type and hides errors.

## Lean on the Compiler

**When:** a change must reach every use of a declaration: a type changes to an interface, globals move into a struct, a function becomes a method.

**Procedure:**

1. Make a change that breaks every use on purpose: change the type, comment out the global, rename the declaration.
2. Build.
3. Treat each error as 1 item. Fix it with the smallest edit the technique gives.
4. Build again. Repeat until the build is clean.
5. Check the list of what the compiler cannot see (below) for your language. Search for each by text. Check: each search is empty, or each hit is fixed.

**Why it works:** the type checker finds every static use.

**What it cannot see:**

- Inheritance: you remove a method, and a parent type has a method with the same name. The build passes and calls the parent method. The same for fields.
- Rust: a trait method with the same name resolves when you remove an inherent method and the trait is in scope. A trait default runs when you remove an impl method. `Deref` resolves a method on the target type. A `_` match arm hides a new enum variant. Code under an inactive `#[cfg]` is not checked. A macro can hide a use.
- TypeScript: `any`, `as` casts, `obj[key]` access, optional interface members, extra fields in a structural match, and plain `.js` files hide uses. It works only with `strict`.
- C and C++: a missing definition appears only at link time. Making a method virtual can change which method runs with a clean build.
- Reflection, dynamic dispatch by name, string-built names, configuration that names a class.
- Dynamic languages (JavaScript, Python, Ruby, shell): the technique does not apply. Use a text search plus a test run.

**Limits:** a clean build is not a proof of behavior.

## The agent replacement for pair work

Addition (not in the book).

The book asks for a second person on every dependency-breaking edit (WELC ch 23). An agent that works alone replaces the partner with these checks. Do all of them before each structure commit.

1. **Diff review.** Read the full diff of the commit, line by line. For each changed line, name the technique step that made it. Check: every line has a step. A line with no step is a mistake or a second goal: revert it.
2. **Mechanical check.** For each moved block, compare the old text and the new text. A tool helps: a diff with moved-line detection, or a word diff. Check: the moved text is identical, apart from the edits the technique names.
3. **Build and tests.** Build every configuration the project has (test and release, each feature set, each target). Run the existing tests. Check: green, with the same test count as before.
4. **Deliberate break.** Prove the new seam works: put a fake through the enabling point and make it return a wrong value. Check: the new test fails, at its assertion. Revert the wrong value.
5. **Second reading for risky edits.** For Adapt Parameter, Extract and Override Getter (timing changes), and any hand edit between tool steps: read the diff a second time, after a pause of other work, with only this question: "what can now run differently in production?" If `test-oracle-audit` is available, use it on the new tests.

## Trust in a refactoring tool

An automated refactoring is safe only if the tool checks what it claims (WELC ch 5).

**Test a tool before you trust it:**

1. Read what the tool claims about safety.
2. In a scratch file, not in the production code, try: extract a method with the name of a method that exists already in the same type. Check: the tool refuses or warns.
3. Extract a method with the name of a method in a base type, or of a trait method in scope. Check: the tool sees the clash.
4. Inline a variable whose initializer has a side effect, and use the variable twice. Check: the tool refuses, or you see that it duplicates the side effect.
5. If the tool fails a check, do not use that refactoring. Edit by hand with the disciplines above.

**Rules:**

- A chain of safe tool refactorings with no hand edits between them keeps behavior. The hand edits between tool steps are the riskiest part.
- Inlining an expression with a side effect runs the side effect once for each use. The Rust borrow checker refuses many such inlines, but not a call through `&self` with interior mutability, or an I/O call.
- An extract tool can leave a field out of the parameter list, because the new method can read the field. The result is correct, but it is not the signature you want for a seam. Fix it in a separate step.
- A tool does not know what you meant. Run the diff review on tool edits too.
