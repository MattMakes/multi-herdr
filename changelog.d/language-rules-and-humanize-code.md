- Language rules: write a rule once, for 1 language or for all languages, and
  each teammate gets the rules that match its files. Rules live in
  `~/.config/horch/rules/` for you and in `.fleet/rules/` for a project. Claude
  loads them from a mirror in the project. Every other harness gets them as
  text in its briefing or at its ledger claim.
- `horch rules` adds, lists, shows, approves, declines, archives, restores and
  removes language rules, and prints the rules that apply to a file.
- A retro tests the accuracy of each language rule against the changed code of
  the run. It archives a rule after 5 clean runs, restores it when the pattern
  comes back, and proposes new rules. `horch rules pending --run <slug>` lists
  what waits for your answer.
- New bundled skill `humanize-code`: it finds code that is hard for a person to
  read, changes it without a change in behavior, and turns what it learns into
  lessons that can become language rules.
