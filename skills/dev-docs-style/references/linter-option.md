# Optional: automate the English word checks

Offer this only on a request to check words, spelling or punctuation by
tool. The orchestrator decides. Do not set it up unasked, and do not run any
command on this page.

## What to report

1. Vale is an open-source prose linter. It reads a config file at the root of
   the docs folder and applies style packages to the files it matches.
2. Warning: Vale's sync step downloads the Google style package from the
   network. That package is third-party content. Review it before you use it,
   and run the sync step only if the project's policy allows it.
3. A clean lint result proves only that the configured rules ran and found
   nothing. It does not prove diagnostic check 10: a reviewer still checks the
   `[EN]` terms, serial comma, contractions and spelling that the rules do not
   cover, and reads the page for the reader, the page type, procedures,
   reference entries and facts.

## Sample config

Save this as `.vale.ini` in the docs folder. `DOCS_GLOB` is the file pattern
of the pages to lint, for example `*.md`:

```ini
StylesPath = styles
MinAlertLevel = suggestion
Packages = Google

[DOCS_GLOB]
BasedOnStyles = Vale, Google
```

After the package is synced, Vale reports each match with a rule name from
the Google package. Map those results to rule W8, S12 or V10 before you cite
them in a report.
