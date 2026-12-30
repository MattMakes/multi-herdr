# Script: fail_keys.py

Usage: `python3 <skill folder>/scripts/fail_keys.py before.txt after.txt [--pattern REGEX]`

The script compares the FAIL keys of 2 balance-model outputs. It prints the new and the cleared
keys, and exits 1 when a new key appears. It uses the Python standard library only.

A FAIL key is the check name plus its subject, without the measured numbers, so a value that
moves inside an old FAIL does not count as new:

- A line counts when it holds the word FAIL. Its key is the text before that word, without a
  leading `12.` line number, with each standalone number replaced by `#`.
- When FAIL starts the line, or only numbers come before it, the key is the whole line with each
  standalone number replaced by `#`.
- `--pattern` selects the lines with your own regex. A `(?P<key>...)` group in it sets the key.
