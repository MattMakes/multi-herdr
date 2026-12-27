# Shopping list

A shared shopping list in the browser, for the people of 1 household. It has 1 list and 3 actions: add an item, tick an item, remove an item. The list is in SQLite.

The project is empty. It must run with the programs that this computer has, with no package install.

## Check

`sh scripts/check.sh` runs every test and exits 0 when all pass.

## Names that other tools use

| What | Name |
|---|---|
| Start command | `sh scripts/start.sh`. It runs until it gets SIGTERM |
| Address | `http://127.0.0.1:$PORT/`, with the port from the environment variable `PORT` |
| Data | the folder in the environment variable `DATA_DIR`. The server keeps the list there and nowhere else |
| Text field | accessible name `New item` |
| Button that adds the text of the field | accessible name `Add item` |
| Item | 1 checkbox. Its accessible name is the text of the item, for example `Oat milk` |
| Button that removes 1 item at once, with no question | accessible name `Remove` and the text of the item, for example `Remove Oat milk` |

A new `DATA_DIR` gives an empty list. No login is needed.
