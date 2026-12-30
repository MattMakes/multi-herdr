import random
import sys
from datetime import date, timedelta
from pathlib import Path

from orders import store

ORDER_COUNT = 10_000
FIRST_NAMES = ["Ada", "Bram", "Chloé", "Dirk", "Elif", "Femke", "Göran", "Hana", "Inés", "Jonas"]
LAST_NAMES = ["Example", "Sample", "Muster", "Voorbeeld", "Ejemplo", "Exempel"]
STREETS = ["Mill Lane", "Kerkstraat", "Rue de la Paix", "Hauptstraße", "Calle Mayor", "Storgatan"]
UNITS = ["", "", "", "Unit 4, ", "Floor 2, Room 7, "]
PLACES = [
    ("York", "England", "YO1 {:d}AB", 1, 9),
    ("Den Haag", "Netherlands", "{:d} AB", 2491, 2599),
    ("Paris", "France", "{:d}", 75001, 75020),
    ("Köln", "Germany", "{:d}", 50667, 51149),
    ("Las Palmas", "Spain", "{:d}", 35001, 35020),
    ("Göteborg", "Sweden", "{:d} 03", 411, 418),
    ("Hong Kong", "Hong Kong", "", 0, 0),
]


def generate(path):
    source = random.Random(20260105)
    Path(path).parent.mkdir(parents=True, exist_ok=True)
    Path(path).unlink(missing_ok=True)
    connection = store.create(path)
    orders = [invented_order(source) for _ in range(ORDER_COUNT)]
    with connection:
        connection.executemany(store.INSERT, orders)
    connection.close()


def invented_order(source):
    customer = f"{source.choice(FIRST_NAMES)} {source.choice(LAST_NAMES)}"
    placed_on = date(2025, 1, 1) + timedelta(days=source.randrange(365))
    status = source.choice(["open", "paid", "sent"])
    return customer, str(placed_on), source.randint(100, 90_000), status, address(source)


def address(source):
    city, country, code, *numbers = source.choice(PLACES)
    return ", ".join([street(source), city, code.format(source.randint(*numbers)), country])


def street(source):
    return f"{source.choice(UNITS)}{source.choice(STREETS)} {source.randint(1, 250)}"


if __name__ == "__main__":
    generate(sys.argv[1])
