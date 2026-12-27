import sqlite3
import sys

from orders import store


def label(path, order_id):
    return store.label(sqlite3.connect(path), int(order_id))


def countries(path):
    counts = store.orders_by_country(sqlite3.connect(path))
    return "\n".join(f"{country}: {count}" for country, count in sorted(counts.items()))


def usage(*_):
    sys.exit("usage: python3 -m orders label <database> <order id> | countries <database>")


COMMANDS = {("label", 2): label, ("countries", 1): countries}


def main(name="", *arguments):
    command = COMMANDS.get((name, len(arguments)), usage)
    print(command(*arguments))


if __name__ == "__main__":
    main(*sys.argv[1:])
