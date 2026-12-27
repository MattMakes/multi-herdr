import json
import sys

from ledger import reminders, statement

COMMANDS = {"statement": statement.build_statement, "reminders": reminders.build_reminders}


def main(arguments):
    if len(arguments) != 2 or arguments[0] not in COMMANDS:
        print("usage: python3 -m ledger statement|reminders <file>", file=sys.stderr)
        return 2
    with open(arguments[1], encoding="utf-8") as source:
        document = json.load(source)
    print(COMMANDS[arguments[0]](document))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
