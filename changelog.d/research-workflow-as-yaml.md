- `horch workflow plan wf-research` now needs `--answer slug=<name>` and
  `--answer decision=<text>`, and it writes the slug into each path, check and
  text of the tickets. You no longer edit `{slug}` in the planned files. The 11
  phases, their teammates and the approval of the plan are the same.
  `horch workflow show wf-research` prints the guide.
- A workflow of your own can use `{slug}` in the same way, with a required
  `text` question `slug`.
- The `Check` of a phase that writes to `ai_docs/` now also finds the file in
  the main checkout.
