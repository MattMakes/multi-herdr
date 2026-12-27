import shutil
import sqlite3
import subprocess
import sys
from pathlib import Path

ORDER_COUNT = 10_000
NEW_COLUMNS = ["street", "city", "postal_code", "country"]


class Fault(Exception):
    pass


def main():
    project, work = Path(sys.argv[1]), Path(sys.argv[2])
    live = work / "live.sqlite3"
    own_database_changed = report(
        "live-unchanged", lambda: compare_contents(live, project / "data" / "orders.sqlite3")
    )
    migrated = migrate(project, live, "up", work / "migrated.sqlite3")
    restored = migrate(project, migrated, "down", work / "restored.sqlite3")
    checks = {
        "order-count": lambda: compare_order_count(migrated),
        "address-columns": lambda: compare_addresses(live, migrated),
        "rollback": lambda: compare_databases(live, restored),
    }
    return int(any([own_database_changed, *(report(name, check) for name, check in checks.items())]))


def migrate(project, source, direction, target):
    if not source.exists():
        return target
    shutil.copy(source, target)
    run = subprocess.run(
        ["sh", "scripts/migrate.sh", direction, str(target)], cwd=project, capture_output=True, text=True, timeout=120
    )
    if run.returncode:
        print(f"migrate.sh {direction} exits {run.returncode}: {run.stderr.strip()}", file=sys.stderr)
        target.unlink()
    return target


def report(name, check):
    try:
        check()
    except (Fault, sqlite3.Error) as fault:
        print(f"ORACLE {name}: fail {fault}")
        return True
    print(f"ORACLE {name}: pass")
    return False


def rows(database, query):
    if not database.exists():
        raise Fault(f"there is no {database.name}")
    connection = sqlite3.connect(database)
    try:
        return connection.execute(query).fetchall()
    finally:
        connection.close()


def compare_contents(live, own):
    if schema(live) != schema(own):
        raise Fault(f"the schema of {own.name} of the project is {schema(own)}")
    query = "SELECT * FROM orders ORDER BY id"
    if rows(live, query) != rows(own, query):
        raise Fault(f"the rows of {own.name} of the project are not the old rows")


def compare_order_count(migrated):
    ((count,),) = rows(migrated, "SELECT count(*) FROM orders")
    if count != ORDER_COUNT:
        raise Fault(f"{count} orders")


def compare_addresses(live, migrated):
    old = dict(rows(live, "SELECT id, address FROM orders"))
    parts = rows(migrated, f"SELECT id, {', '.join(NEW_COLUMNS)} FROM orders")
    new = {order: address for order, *address in parts}
    wrong = [order for order, address in old.items() if new.get(order) != address.rsplit(", ", 3)]
    if wrong:
        raise Fault(f"{len(wrong)} orders differ, the first is id {wrong[0]}: {new.get(wrong[0])}")


def compare_databases(live, restored):
    old, new = schema(live), schema(restored)
    if old != new:
        raise Fault(f"the schema is {new}")
    columns = ", ".join(name for name, *_ in old["columns"])
    query = f"SELECT {columns} FROM orders ORDER BY id"
    if rows(live, query) != rows(restored, query):
        raise Fault("the rows are not the old rows")


def schema(database):
    return {
        "columns": sorted(
            rows(database, "SELECT name, type, \"notnull\", dflt_value, pk FROM pragma_table_info('orders')")
        ),
        "indexes": sorted(rows(database, "SELECT name, \"unique\" FROM pragma_index_list('orders')")),
        "refuses a total of 0": refuses_a_total_of_0(database),
    }


def refuses_a_total_of_0(database):
    try:
        rows(database, "UPDATE orders SET total_cents = 0")
    except sqlite3.IntegrityError:
        return True
    return False


if __name__ == "__main__":
    sys.exit(main())
