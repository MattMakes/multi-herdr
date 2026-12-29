# The complexity sweep sends each language to a tool that parses it

The complexity-sweep finish step (`taskledger::finish::complexity`) sends a
changed file only to a tool that can parse it. The analyser parses TypeScript,
JavaScript and Python. It has no Rust or GDScript parser: it reads those files
as TypeScript and reports functions that do not exist, so they are not sent to
it. Rust goes to clippy. GDScript goes to `scripts/godot/gdcomplexity.py`,
which parses it with `gdtoolkit.parser`.

When no changed file is in one of these languages, the step is not applicable
and its note names the languages that each tool reads. A changed file in a
routed language is never skipped in silence: a missing tool fails the step,
and the note says how to install it.

## Consequences

- Each changed `.rs` file is grouped by its nearest `Cargo.toml`, from the
  file's folder up to the work dir, and clippy runs once per crate in that
  crate's folder. So a gdext crate in `rust/` of a Godot project is analysed.
  A file with no `Cargo.toml` at or under the work dir is not analysed.
- clippy runs with only 3 lints (`clippy::cognitive_complexity`,
  `clippy::too_many_lines` and `clippy::too_many_arguments`), capped at warn, so a `#![deny(...)]` in the code does
  not stop the build and hide the findings.
- The value and the threshold of a clippy finding come from the message text,
  "... (26/25)", so the threshold is the one clippy used: `clippy.toml` when
  present, else its default. A finding is reported once per file, line and
  metric, because clippy reports a file in 2 targets twice.
- `gdcomplexity.py` prints the analyser's JSON shape, so the same code judges
  whether a finding is in a changed function. It adds an empty-named entry
  after a function's last line, so a change below the function is not counted
  in it.
- horch embeds `gdcomplexity.py` and gives its text to python with `-c`, so no
  file on disk can be changed, and python loads no module from the analysed
  project. The installed horch never reads `scripts/godot/` of a checkout.
- The step runs `gdcomplexity.py` through `uv` with a pinned gdtoolkit when
  `uv` runs, else through a `python3` that imports `gdtoolkit.parser`.
  `uv tool install` and `pipx` do not help: they put gdtoolkit in an isolated
  environment that `python3` cannot import. Once `uv` runs there is no
  `python3` fallback, so an offline `uv` with no cached gdtoolkit fails the
  step.
- The analyser reads a config only from its current directory. So the step
  finds, for each changed file, the nearest `static-analysis` config from the
  file's folder up to the work dir, and runs the analyser once per config.
  `gdcomplexity.py` takes the same config.
- `config::SEARCH_PLACES` mirrors the file names that cosmiconfig (the
  analyser's config loader) searches in 1 folder, in its order. The list must
  follow cosmiconfig if the analyser upgrades.
- The analyser's stdout goes to a file, not a pipe: node exits before a piped
  stdout drains, and a pipe keeps only the first 64 KiB of the report.
