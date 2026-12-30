- `horch workflow plan` now plans a phase that writes to `ai_docs/`. A phase
  with all outputs there gets `Kind: report` and no `Own` line. A phase with
  outputs there and in git owns only the paths in git. The `Check` proves that
  each output exists and is not empty.
- `horch workflow check` refuses a phase that changes code and has all its
  outputs in `ai_docs/`.
