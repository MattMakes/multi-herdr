# Understanding code that nobody understands

How to learn code well enough to name its change points. Read this file when you cannot write procedure step 2 (the change points), or when the effect sketch makes no sense to you.

Time spent to understand code is part of the work. If reading does not help, do not start to code what you know and hope for the best (WELC ch 16).

## 1. Notes and sketches (WELC ch 16)

**When to use it.** When you lose track of what you read.

**Procedure.**

1. Open a notes file outside the source tree, or a section of the map.
2. Write the name of the last important thing you read.
3. Write the name of the next important thing.
4. If they are related, write a line `A -> B  <relation>`.
5. Continue as you read. Make the notation more formal only if the confusion grows.

Check: each name in the notes exists in the code (search for it).

**Why it is safe.** No code changes.

**Limits.** Notes from reading are often unclear later. Keep the lines that feed the map. Delete the rest.

**Debt it leaves.** None.

## 2. Listing markup (WELC ch 16)

**When to use it.** With a very long function.

**Procedure.**

1. Copy the function into a scratch file with line numbers.
2. To separate responsibilities: give each line a tag for its responsibility, such as `[parse]`, `[validate]`, `[write]`. Check: every line has a tag.
3. To see the structure: list each block with its first and last line and the condition or loop that opens it. An editor's fold or bracket match does this.
4. To plan extractions: list each block to extract, with its coupling count (see `pinch-points.md`, "Coupling count").
5. To trace the effects of a change in 1 listing:
   1. Mark each line you will change.
   2. Mark each variable whose value can change because of those lines, and each call that can be affected.
   3. Mark each variable and call that the new marks affect.
   4. Repeat until no new mark appears.
   5. The marked lines show what you must test. Copy them into the effect sketch.
   Check: each mark has a reason, written as `line N: <why>`.

**Why it is safe.** You mark a copy.

**Limits.** It works inside 1 listing. Effects that leave the listing need the effect sketch (`effect-analysis.md`).

**Debt it leaves.** None. Delete the scratch file.

## 3. Scratch refactoring (WELC ch 16)

**When to use it.** When reading alone does not give understanding and there are no tests.

**Procedure.**

1. Make a throwaway copy: a new branch or a separate worktree that you will delete. Check: `git status` in the copy shows a clean start.
2. Do not write tests.
3. Refactor freely until you understand the code: extract functions, rename, move variables, restructure.
4. Write what you learned in the map: the change points, the responsibilities, the flows.
5. Throw the scratch work away. Delete the branch or the worktree. Never commit it to a branch that will merge. Check: the branch is gone, or `git log` of the real branch has no scratch commit.
6. Later, do the real refactoring under tests. Do not copy the scratch result.

**Why it is safe.** The scratch work is deleted. It cannot change the product.

**Limits.** 2 risks:

- A mistake in the scratch work can give you a false view of the program. Treat each lesson as a guess. Check it against the original code before you put it in the map.
- You can become attached to the scratch design and miss a better design later.

The compiler catches many scratch mistakes in Rust. In TypeScript, run `tsc --noEmit` on the scratch copy.

**Debt it leaves.** None, if step 5 happens.

## 4. Code that nothing uses (WELC ch 16)

**When to use it.** When the area holds code that confuses you and may be unused.

**Procedure.**

1. Prove that nothing uses it. Run the backward search of `use-case-inventory.md`, including every hidden caller kind. Check: every search returns no caller.
2. In the map, mark the code as "unused, proved by" and list the searches.
3. Do not delete it inside the map. The deletion is its own structure commit, made with `safe-swap`. Version control keeps the old code.

**Why it is safe.** Step 1 is the protection. The map changes no code.

**Limits.** Code that reflection, a plugin loader, a build script or an outside consumer of a public API calls can look unused. The Rust compiler warns on unused private items only. Public items and TypeScript exports need a search.

**Debt it leaves.** None.

## 5. A written story of the system (WELC ch 17)

The book tells the story aloud between 2 people. An agent writes it instead.

**When to use it.** When nobody knows the overall structure, or when 2 designs for the change are possible.

**Procedure.**

1. Write the story of the area in at most 3 sentences, with 2 or 3 concepts. Write it for a reader who knows nothing.
2. Add the next most important facts, 1 sentence each, until the core design is covered.
3. Under the story, list each simplification it makes: each place where the code is more complex than the story. Check: each simplification names a file or a function.
4. For each simplification, ask: could the code become as simple as the story? Write the answer.
5. When 2 designs for the change are possible, write how each design changes the short story. Prefer the design that keeps the story most true.
6. Check the story against the code: for each sentence, find the function or type that does it. A sentence with no code is a false part of the story. Correct it.
7. Put the story and its simplifications at the top of the map, under "Change".

Addition (not in the book): step 6 replaces the listener, who would ask questions.

**Why it is safe.** No code changes.

**Limits.** The choice of the main concepts is an opinion. The story is a guide, not a test.

**Debt it leaves.** None.

## 6. A runtime walk of 1 scenario (WELC ch 17)

The book shows runtime interaction with cards on a table. An agent writes a sequence list instead.

Addition (not in the book): the sequence list form.

**When to use it.** When you must understand how runtime objects or tasks interact in 1 use case.

**Procedure.**

1. Choose 1 use case from the inventory.
2. List each runtime instance in it, not each type. 2 instances of 1 type are 2 rows. A collection is 1 row with "many".
3. Write each call or message in order: `caller -> callee: action`.
4. Mark each line that touches a change point.
5. Check each line against the code: find the call. Check: each line names a file and a function.

**Why it is safe.** No code changes.

**Limits.** It shows 1 scenario. Other use cases can take other paths.

**Debt it leaves.** None.

## 7. Compare the words with the code (WELC ch 17)

**When to use it.** When the words used for the design do not appear in the code.

**Procedure.**

1. Read how people describe the area: the ticket, the docs, the glossary, the commit messages.
2. List the concepts in that text.
3. For each concept, find the type or function that holds it. Check: each concept has a name in the code, or "no name".
4. A concept with no name in the code often hides inside a long function as counters and flags. Write it in the map as a design note.

**Why it is safe.** It reads.

**Limits.** Code must meet more rules than ease of talk, so a full match is not expected.

**Debt it leaves.** None.
