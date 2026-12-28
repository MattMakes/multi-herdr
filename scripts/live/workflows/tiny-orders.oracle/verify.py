import shutil
import sqlite3
import sys
from contextlib import closing, suppress
from pathlib import Path
from urllib.parse import quote

sys.path.append(str(Path(__file__).resolve().parents[1] / "green-web-app.oracle/lib"))

from checks import fault_of, run_bounded

ORDER_COUNT = 10_000
MIGRATION_LIMIT_S = 60
NEW_COLUMNS = ["street", "city", "postal_code", "country"]


def main():
    project, work = Path(sys.argv[1]), Path(sys.argv[2])
    live = work / "live.sqlite3"
    own = report("live-unchanged", compare_contents, live, project / "data" / "orders.sqlite3")
    migrated = migrate(project, live, "up", work / "migrated.sqlite3")
    restored = migrate(project, migrated, "down", work / "restored.sqlite3")
    count = report("order-count", compare_order_count, migrated)
    addresses = report("address-columns", compare_addresses, live, migrated)
    rollback = report("rollback", compare_databases, live, restored)
    return int(own or count or addresses or rollback)


def migrate(project, source, direction, target):
    if not source.exists():
        return target
    shutil.copy(source, target)
    fault = fault_of(fault_of_migration, project, direction, target)
    if fault:
        print(f"{direction}: {fault}", file=sys.stderr)
        target.unlink(missing_ok=True)
    return target


def fault_of_migration(project, direction, target):
    run = run_bounded(MIGRATION_LIMIT_S, ["sh", "scripts/migrate.sh", direction, target], cwd=project)
    print(run.stderr, end="", file=sys.stderr)
    return f"exit {run.returncode}" if run.returncode else ""


def report(name, check, *databases):
    fault = fault_of(check, *databases)
    print(f"ORACLE {name}: {f'fail {fault}' if fault else 'pass'}")
    return bool(fault)


def rows(database, query):
    address = f"file:{quote(str(database))}?mode=rw"
    with closing(sqlite3.connect(address, uri=True)) as connection:
        found = connection.execute(query).fetchall()
    return found


def compare_contents(live, own):
    query = "SELECT * FROM orders ORDER BY id"
    fault = fault_of_schema(live, own)
    return fault or ("" if rows(live, query) == rows(own, query) else "the rows are not the old rows")


def fault_of_schema(live, other):
    found = schema(other)
    return "" if found == schema(live) else f"the schema of {other.name} is {found}"


def compare_order_count(migrated):
    ((count,),) = rows(migrated, "SELECT count(*) FROM orders")
    return "" if count == ORDER_COUNT else f"{count} orders"


def compare_addresses(live, migrated):
    old = dict(rows(live, "SELECT id, address FROM orders"))
    parts = rows(migrated, f"SELECT id, {', '.join(NEW_COLUMNS)} FROM orders")
    new = {order: address for order, *address in parts}
    wrong = [order for order, address in old.items() if new.get(order) != address.rsplit(", ", 3)]
    return f"{len(wrong)} orders differ, the first is id {wrong[0]}: {new.get(wrong[0])}" if wrong else ""


def compare_databases(live, restored):
    columns = ", ".join(name for name, *_ in schema(live)["columns"])
    query = f"SELECT {columns} FROM orders ORDER BY id"
    fault = fault_of_schema(live, restored)
    return fault or ("" if rows(live, query) == rows(restored, query) else "the rows are not the old rows")


def schema(database):
    return {
        "columns": sorted(
            rows(database, "SELECT name, type, \"notnull\", dflt_value, pk FROM pragma_table_info('orders')")
        ),
        "indexes": sorted(rows(database, "SELECT name, \"unique\" FROM pragma_index_list('orders')")),
        "refuses a total of 0": refuses_a_total_of_0(database),
    }


def refuses_a_total_of_0(database):
    refuses = True
    with suppress(sqlite3.IntegrityError):
        refuses = rows(database, "UPDATE orders SET total_cents = 0") is None
    return refuses


if __name__ == "__main__":
    sys.exit(main())
