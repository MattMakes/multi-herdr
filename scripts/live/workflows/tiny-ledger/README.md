# tiny-ledger

A command line program that adds up the entries of 1 account. It uses Python 3 and the standard library only, with no package install.

```
python3 -m ledger statement account.json
python3 -m ledger reminders account.json
python3 -m ledger export account.json
```

The first command prints every entry with the balance after it. The second command prints the invoices that are late. The third command prints the entries as rows with `;` between the values.

An open invoice that is more than 14 days late costs a late fee of 2 % of its amount, with a limit of 18.75. The 3 commands show this fee.

## Check

`python3 -m unittest discover -s tests`

## Coverage

`python3 -m trace --count --summary --missing -C coverage --module unittest discover -s tests | grep " ledger\."`

A line counts only when it runs in the process of the tests. A file of `ledger/` that no test loads has a coverage of 0 %.

## Names that other tools use

| What | Name |
|---|---|
| Product code | every Python file of the package `ledger/` |
| Tests | `tests/test_*.py` |
| Commands | `python3 -m ledger statement <file>`, `python3 -m ledger reminders <file>` and `python3 -m ledger export <file>` |
| Functions that calculate with no file | `statement(document)`, `reminders(document)` and `export(document)` of the module `ledger.texts`. The program that sends the emails will import them. The module does not exist yet |

Each function of `ledger.texts` takes the JSON object of 1 account as a dict, and returns the text that its command prints, without the last line break. It opens no file.

## Input

1 JSON object for 1 account. `examples/account.json` is an example. Amounts are text with 2 decimals, for example `"120.00"`. Dates are `YYYY-MM-DD`.
