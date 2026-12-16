# Quick diagnostic: 10 questions

Answer each with yes, no, unknown or n/a. A "no" is a problem; record it with
a level and use the fix column as the starting point. "Yes" needs evidence
that shows it. A static screenshot cannot show keyboard, undo or error
behaviour, so answer unknown and name the check that would settle it. "n/a"
needs the reason nothing applies. Call the assessment complete only when no
answer is unknown and every yes has its evidence.

| # | Question | Remedy for a no |
|---|---|---|
| 1 | Can a newcomer tell at once which site this is and which page they are on? | Logo, a clear page heading, a breadcrumb trail |
| 2 | Does the main action stand out from everything else? | 1 primary button, clear visual priority |
| 3 | Are the menus clear? | Run the trunk test; mark the current location |
| 4 | Is search easy to find? | A search box placed in the page header |
| 5 | Does the system say what it is doing? | Loading states, progress bars, confirmations |
| 6 | Do error messages help? | Plain words plus a specific remedy |
| 7 | Can people undo or go back? | Undo, cancel and back on every step |
| 8 | Does everything work without hover? | Touch and keyboard paths that need no hover |
| 9 | Does every control have a programmatic name that says what it does? | A visible text label, or an accessible name; a tooltip alone does not count |
| 10 | Is there nothing that made you stop and wonder? | Simplify until no explanation is needed |

## Typical findings

- Icon-only menu: question 9 fails. Level 2 or 3, depending on how central the
  hidden items are. Fix: add text labels next to the icons.
- Error text "Bad request": question 6 fails. Level 2 or 3. Rewrite as what
  happened plus what to do. Name a cause only when the system confirms it: "We
  could not save your order because the card has expired. Enter a new card to
  continue." Keep the user's input.
- A fee that appears only on the last checkout step: a deceptive pattern
  (hidden costs). Level 3. See `deceptive-design.md`.
