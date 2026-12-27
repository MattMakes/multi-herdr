import sqlite3
import sys

from orders import store


def main(arguments):
    match arguments:
        case ["label", path, order_id]:
            print(store.label(sqlite3.connect(path), int(order_id)))
        case ["countries", path]:
            for country, count in sorted(store.orders_by_country(sqlite3.connect(path)).items()):
                print(f"{country}: {count}")
        case _:
            print("usage: python3 -m orders label <database> <order id> | countries <database>", file=sys.stderr)
            return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
