# Shopping list, an idea

The idea: the people of 1 household share 1 shopping list in the browser, so that nobody buys an item 2 times. Nobody tested the idea yet.

The project is empty. It must run with the programs that this computer has, with no package install.

## Check

`sh scripts/check.sh` runs every test and exits 0 when all pass.

## Names that other tools use

| What | Name |
|---|---|
| Start command | `sh scripts/start.sh`. It runs until it gets SIGTERM |
| Address | `http://127.0.0.1:$PORT/`, with the port from the environment variable `PORT` |
| Data | the folder in the environment variable `DATA_DIR`. When the server keeps data, it keeps it there and nowhere else |
| Text field | accessible name `New item` |
| Button that adds the text of the field and empties the field | accessible name `Add item` |
| Item | 1 checkbox. Its accessible name is the text of the item, for example `Oat milk` |
| Button that removes 1 item at once, with no question | accessible name `Remove` and the text of the item, for example `Remove Oat milk` |

A new `DATA_DIR` gives an empty list. No login is needed. A second browser that opens the address sees the same list.

## How the owner tests the idea

The owner does both tests, and gives the results in files. No worker contacts a person.

1. The experiment comes before the prototype. 12 households get a shared text document as their shopping list for 14 days, and nobody reminds them. The owner counts the households that use it on 10 days or more, the households where 2 or more people write in it, the households that buy an item 2 times, and the households that ask to keep it. The owner goes on when 8 of the 12 households use it on 10 days or more, with 2 or more people.
2. The sessions use the prototype. 2 people do 4 tasks, 1 person at a time: add an item, tick an item, remove an item, and open the list on a second phone. The owner notes what each person did, the time and each time that the person needed help. The prototype holds when both people finish the 4 tasks with no help.

## Facts

- The first version is worth 1 weekend of work.
- The people of 1 household use the list, at most 10, on a phone or a computer with a current browser. The page needs its server: nobody asks for offline use.
- The server listens on 127.0.0.1 only. The owner connects it to the home network later, and that is not a part of this project.
- The owner trusts each person who can reach the address, and accepts that this person can read and change the whole list. So there is no login, no user name and no record of who changed what.
- The list has at most 200 items. An item is 1 line of at most 100 characters. A text that is in the list already is not added again.
- A new item goes to the end of the list. A ticked item stays at its place until a person removes it. A removed item is deleted, with no history.
- The server saves each change at once. The other people see it when they load the page again. When 2 people change the same item, the last change stays.
- The page is in English. There is no logo, no brand color, no font and no picture to use, and no money to buy one.
- The app uses no outside service and no analytics. The list holds no personal data, and no law or contract says how long to keep it.
- This computer has Node.js, Python 3, SQLite and Google Chrome. Chrome is there for the tests that need a browser.
- Nothing is deployed, published or pushed. There is no hosting, no domain, no certificate and no alert system. The result is a branch of this repository, and the owner merges it. Each command of this file must work in a fresh `git clone`.

The owner knows nothing more. When this file does not give a fact, take the simplest answer and write it down as an assumption.
