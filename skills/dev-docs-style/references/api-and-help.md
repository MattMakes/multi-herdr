# API reference, docstrings and command-line help

Rules A1 to A7 in `rule-catalog.md`. This file gives the patterns.

## Coverage (A1)

Write docstrings only in a project that requires public API docs. Otherwise
code carries no comments, and A1 to A6 apply to reference pages only.

Document each element that the language treats as public: exported names in
Go, names without a leading underscore in Python, `public` members in Java
and C#, exported symbols in a JavaScript or TypeScript module. Do not document
private helpers.

## Summary verb (A2)

The first sentence starts with a verb that matches the element's category:

| Element | First word | Example |
|---------|-----------|---------|
| Getter that returns a boolean | Checks whether | Checks whether the queue is empty. |
| Any other getter | Gets | Gets the retry limit. |
| Setter | Sets | Sets the retry limit. |
| Factory or constructor | Creates | Creates a client for one region. |
| Anything else | A plain action verb | Deletes, Sends, Parses, Lists |

Never start with words that repeat the element, such as "This method ...",
"The `remove_dir` function ..." or "Function that ...".

## Parameters (A3)

- A parameter that is not a boolean starts with "The" or "A": "The number of
  retries before the call fails."
- A boolean that triggers an action: "If `true`, deletes the contents first.
  If `false`, fails when the folder is not empty."
- A boolean that describes a state: "`true` if the job is paused, `false`
  otherwise."

## Values (A4)

For each value, give its unit (seconds, bytes), its allowed range, and its
default. "The timeout in seconds, from 1 to 300. Default: 30."

## Returns and errors (A5)

List every return value, what comes back when there is no result (`None`,
an empty list, `-1`), and each error or exception type with the condition that
raises it. If the code is not available, write the entry with
`TODO(verify): RETURN_OR_ERROR_TO_CONFIRM`. Do not guess a type.

## Deprecation (A6)

The first sentence names the replacement and the version that removes the
element: "Deprecated: use `remove_tree()` instead. Removed in version 4.0."
The changelog and any runtime warning use the same replacement and version
(rule N5).

## Worked example: docstring

Before (fictional):

```python
def remove_dir(path, recursive=False):
    """This function removes a dir.

    recursive: recursive
    """
```

After:

```python
def remove_dir(path, recursive=False):
    """Deletes a folder.

    Args:
        path: The path of the folder to delete.
        recursive: If True, deletes the folder and everything inside it.
            If False, deletes the folder only when it is empty.

    Returns:
        None. TODO(verify): confirm that the function returns nothing.

    Raises:
        TODO(verify): the error types for a missing folder, a folder that
        is not empty, and a permission failure.
    """
```

## Command-line help (A7)

Help text has these parts in this order:

1. Usage line: `stashbox backup [OPTIONS] SOURCE`
2. A 1-line summary.
3. A longer description.
4. Positional inputs, each with a short explanation.
5. Flags. Each flag shows its value name in capitals and its default:
   `--dest PATH   The backup folder. Default: ./backups`
6. Examples that work as written.
7. Exit codes and what each one means.

Example (fictional):

```text
Usage: stashbox backup [OPTIONS] SOURCE

Copies SOURCE to the backup folder.

Copies every file under SOURCE that changed since the last backup. Files
that did not change are skipped.

Arguments:
  SOURCE           The folder to back up.

Options:
  --dest PATH      The backup folder. Default: ./backups
  --keep COUNT     The number of old backups to keep, from 1 to 99.
                   Default: 7

Examples:
  stashbox backup notes
  stashbox backup --dest usb-backups --keep 3 notes

Exit codes:
  0  The backup finished.
  1  SOURCE does not exist.
  2  The arguments are not valid.
```
