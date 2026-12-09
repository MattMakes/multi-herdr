# The life cycle of characterization tests

Addition (not in the book). The book says that a test written to pin behavior becomes a test that preserves behavior for later changes (WELC ch 13). It does not say what to do with each test after the refactor. This file gives that rule.

A characterization test records what the code did. After the refactor, some of these records are the specification of the code, some pin a structure that no longer exists, and some repeat other tests. Sort them, then act.

## Procedure

Run this after the refactor or the swap is complete, and all characterization tests pass on the new code.

1. List every characterization test of the change. Check: the list matches the test column of the coverage table.
2. Put each test in 1 class from the table below. Check: each test has a class and a 1-line reason.
3. Act on each class, as the table says. Make each action its own commit. A test deletion or a test rewrite is not a structure commit of production code: commit it separately, with only test code in the diff (test files, golden files, test modules inside source files).
4. Resolve each suspicious test (see below). Check: a search for `suspicious` finds only tests with an open decision.
5. Remove each sensing variable and its assertions. Check: a search for the variable name finds nothing, and the dead-code check of the project passes.
6. Update the coverage table: each row shows the test that pins it now. Check: no row points to a deleted test.

## The classes

| Class | How to recognize it | Action |
|---|---|---|
| keep as specification | It pins a behavior that a caller or a user depends on, through a public interface. | Keep it. Rename it from "what the code did" to "what the code does", if the name reads as a record. |
| rewrite at a better level | It reaches the behavior through a structure the refactor replaced: a sensing variable, a private function made visible for tests, a golden master where a unit test now fits at a new seam. | Write the new test first. Prove it with a deliberate break. Then delete the old test. |
| pinned an internal call sequence | A mock asserts which internal calls happen in which order. | Rewrite it to assert the outcome, or delete it if an outcome test exists. |
| duplicate | Another test fails for every break that this test catches. | Delete it, after a break check proves the other test catches each case. |
| suspicious | Its name has the `suspicious_` prefix. | Follow the decision rule below. |
| obsolete | The behavior it pins was removed on purpose by an approved behavior change. | Delete it in the same behavior commit that removes the behavior. |

Rules:

1. Never delete a test only because it is slow or hard to read. Rewrite it at a better level first.
2. Never delete a test with no evidence that its behavior is pinned elsewhere or removed on purpose. The evidence is a deliberate break that another test catches, or the approved change.
3. A golden master stays until unit tests at the new seams cover each effect it pinned. Check each effect with a deliberate break before you delete it.

## Suspicious tests after the decision

The owner of the behavior decides each suspicious test. There are 3 outcomes:

1. **The behavior is correct.** Remove the `suspicious_` prefix. Rename the test so it states the behavior as intended. Record the decision in the commit message.
2. **It is a bug, and a fix is approved.** Make a behavior commit that changes the production code and the expected value together, and renames the test to state the corrected behavior. Check: the test fails before the fix and passes after it. For a deployed system, the fix also needs a note to the users or the systems that depended on the old behavior.
3. **No decision yet.** Keep the test as it is. It still protects the behavior. List it as open in the report.

Never fix a bug inside a refactor commit. The refactor must keep every recorded value, the wrong ones included.

## Snapshot and golden file updates

A changed snapshot or golden file is a behavior change. It needs a decision, never a blind update.

1. During a structure commit, no expected file may change. A diff means the refactor changed behavior. Revert the refactor step. Do not update the file.
2. During a behavior commit, read the full diff of each expected file before you accept it. Check: each changed line maps to the approved behavior change.
3. A diff line that the change does not explain is a second behavior change. Stop. Find its cause before you accept anything.
4. Accept updates file by file, not for the whole suite at once. A whole-suite accept command updates files you did not read.
5. Write the reason for each update in the commit message.

## Hand-offs after the life cycle

- To prove that the kept tests can fail, use `mutation-testing`.
- To find kept tests that cannot fail (weak assertions, assertions on values the test set itself), use `test-oracle-audit`.
