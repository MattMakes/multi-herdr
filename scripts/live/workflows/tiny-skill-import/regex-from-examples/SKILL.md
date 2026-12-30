---
name: regex-from-examples
description: Build a regular expression from example strings. Use this whenever somebody gives you strings that should match and strings that should not, and wants a pattern.
license: MIT
---

# Regex From Examples

People are bad at describing patterns but good at pointing at examples, so always start from the examples and never from the description alone.

## Collect the examples

- Ask for at least three strings that must match and three that must not.
- If the person only gave you matching strings, invent near misses yourself and ask whether each one should be rejected.
- Write every example down in a plain text table before you touch the pattern.

## Write the first pattern

1. Look for the parts that never change and write them literally.
2. Replace the parts that vary with the narrowest character class that still covers every matching example.
3. Anchor the pattern at both ends unless the person told you that it searches inside longer text.
4. Prefer a named group over a numbered one when the caller wants to pull a value out.

## Test the pattern

Run the pattern against every row of the table in the same language that will use it, because engines disagree about lookbehind, unicode classes and named groups.

If a row fails, change one thing at a time and run the whole table again from the top.

## Watch for slow patterns

Nested quantifiers such as a repeated group that itself ends in a repeat can take exponential time on a long string that almost matches.

Try the final pattern on a string of ten thousand characters that fails on the very last one, and rewrite it if that takes longer than a blink.

## Hand it over

Give the person the pattern, the table of examples with the result of each row, and one sentence for every group that says what it captures.

Do not hand over a pattern that you have not run.
Say which engine you used to run it.
