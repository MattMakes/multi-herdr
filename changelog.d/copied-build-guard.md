- Only the installed horch upgrades the shared task ledger. A development build
  that was copied to another folder now refuses, as one in `target/` does.
  `HORCH_ALLOW_LEDGER_MIGRATE=1` still allows it.
- `horch skills search`, `horch skills read` and `horch teammates search` no
  longer upgrade an older task ledger. They print a warning and skip the record.
