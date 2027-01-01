- `horch spawn pi` now uses any local or remote model configured in your `pi`
  setup instead of a fixed Ollama model: model selection follows `--model`,
  workflow step choice, `~/.config/horch/teammates/pi.md`, then `pi`'s default;
  unlisted models, empty model lists, missing provider key variables, and `pi`
  versions older than 1.1.0 under `hc` are refused before opening a pane;
  context size and compaction thresholds come from `pi`'s config; and teammate
  lists, Workflow Editor model choices, and routing show measured `local` vs
  `remote` locality while keeping local-pool fallbacks off remote `pi` models.
