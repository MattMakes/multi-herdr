# tiny-csv

tiny-csv reads CSV files that other people send.

- `crates/tiny-csv`: the parser library. `parse` gives the rows of a text. `column_sum` adds 1 column.
- `crates/tiny-csv-cli`: the command line program.

## Command line

`tiny-csv-cli <file>` prints 1 line for each row. A tab stands between 2 fields. In a field, `\\`, `\t`, `\n` and `\r` stand for a backslash, a tab, a line feed and a carriage return.

`tiny-csv-cli <file> <column>` prints the sum of the column.

A file that the program cannot read gives 1 line on standard error and exit code 1.

## Check

```
cargo test
```
