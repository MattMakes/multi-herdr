- `horch workflow plan --out` now needs `--request <text>` or
  `--request @<file>`: what the operator asked for, word for word. The plan
  folder gets it as `request.md`, and the first step of each ticket names that
  file. Another request in the same folder gets `request-2.md`, so the tickets
  of the earlier plan keep their own. A workflow in a skill takes no request.
