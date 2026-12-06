# Mutations to write by hand

A mutation tool works on syntax: it swaps an operator or replaces a function body. It does not know that a value is meant to survive a file, that one layer must win over another, or that a check must refuse by default. Those faults are the ones that pass every test quietly, because a default or a fallback on the other side hides them.

For each boundary below: the mutations to apply by hand, the test that kills them, and the trap. Apply one mutation at a time, run the test, read the failure, revert.

## A value written to a file or a message and read back

Mutations:
- In the writer, set 1 field to its empty value or leave it out. Repeat for every field.
- Mark 1 field as skipped by the serializer.
- In the reader, give a required field a default, so a missing field reads as zero or empty instead of an error.
- Rename a field or a tag on one side only.

Test: write through the real writer and read through the real reader. Give every field a value that differs from its default. Assert each field. Make the table complete: a new field with no row fails the test.

Trap: a round trip inside one process cannot see a rename that both sides share. For a format that other versions or other programs read, also keep a fixture file written by hand from the format's definition.

## A field-by-field copy or merge

Mutations:
- Delete 1 copy line. Repeat for each.
- Copy a field from the wrong source.
- Invert the condition of a conditional copy.

Test: build the 2 inputs so that they differ in every field. Assert every field of the result against the input that owns it. Use an exhaustive pattern over the type so that a new field does not compile until someone decides its owner.

Trap: inputs that share a value in some field make the copy of that field untestable.

## Layers, precedence and configuration

Mutations:
- Swap the order of 2 adjacent layers. Repeat for each adjacent pair.
- Read the default before the override, or skip one layer.
- Swap which side wins when 2 fields name the same setting.

Test: define the same key in every layer, each with a different marker value. Assert the winner for each pair of layers, not only for the full stack.

Trap: a test with a value in only 1 layer passes for any order.

## Defaults and fallbacks

Mutations:
- Remove the primary path, so that only the fallback runs.
- Remove the fallback.
- Make the fallback return a different value of the right shape.

Test: one case where the primary path and the fallback would give different answers, asserting the primary answer. One case where only the fallback applies. One case where a deliberately empty value must stay empty and not be replaced.

Trap: this is the most common way a fix looks tested and is not. If the fallback returns the same value as the primary path in your fixture, removing the primary path changes nothing the test can see.

## Errors

Mutations:
- Replace the propagation of an error with a default value.
- Make the error arm return success.
- Drop the result of a call that can fail.
- Replace a specific error with a general one.

Test: trigger the error with a real cause and assert the error itself: its kind, and the fact that no partial result was written. A test that only calls the success path cannot kill any of these.

Trap: a mutation tool may generate no error-returning mutants unless it is configured to. Check before you trust a clean run.

## Checks that must refuse

Mutations:
- Make the check return "allowed".
- Delete 1 refusal branch. Repeat for each.
- Make the lookup that feeds the check return "unknown", and see whether "unknown" is treated as allowed.
- Remove the validation of a path, a size or a signature.

Test: one test per refusal that reaches that refusal and no other. One test for the caller whose identity cannot be established: it must be refused, or limited, not waved through.

Trap: a test that asserts "some error" passes when a different refusal fires first. Assert which refusal.

## Environment and child processes

Mutations:
- Remove the line that strips a variable from the child's environment. Repeat at every place that starts a process.
- Inherit the environment where it should be cleared.
- Ignore a non-zero exit status.
- Do not stop the child on the failure path.

Test: build the command and inspect its environment and arguments, or run a small fake child that reports what it received. Use made-up values. Never read a real secret in a test.

Trap: 2 places that do the same removal can hide each other. When the mutation at one place survives because another place repeats the work, record it as equivalent with that reason; do not delete the second removal to make the first one testable.

## Calls and arguments

Mutations:
- Swap 2 arguments of the same type.
- Pass a default in place of 1 argument.
- Ignore the returned value.
- Delete the call.

Test: use a different value for each argument of the same type, and assert an outcome that depends on each one.

## Concurrency, time and ordering

Mutations:
- Remove a lock, or release it earlier.
- Remove a wait on a task, so that it is detached.
- Remove a timeout or a cancellation check.
- Swap the order of 2 steps that must not be reordered.

Test: make the ordering explicit with a barrier or an injected clock, and assert the outcome. Do not sleep and hope.

Trap: these mutants often end in a timeout, not a failure. A timeout is not a kill. If you cannot make the fault fail an assertion, report that the code has no test seam for it.

## Ranges, limits and literals

Mutations:
- Change an inclusive bound to exclusive, or the reverse.
- Change a limit, a retry count or a size by one.
- Swap "stop the loop" with "skip to the next item".

Test: one case exactly at the bound, one just inside, one just outside.

Trap: a boundary mutant on a value that the callers never reach is equivalent in practice. Say so, with the reason; do not invent a caller.
