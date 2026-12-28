- The skills `schema-design-relational`, `book-ddia-systems` and
  `book-release-it` now give the same backfill rule as `data-migrations`. The
  backfill corrects each row that differs and not only the empty ones, and the
  check compares every row and not a sample.
