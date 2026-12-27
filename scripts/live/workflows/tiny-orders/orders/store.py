import sqlite3
from collections import Counter
from pathlib import Path

SCHEMA = Path(__file__).with_name("schema.sql")


def create(path):
    connection = sqlite3.connect(path)
    connection.executescript(SCHEMA.read_text(encoding="utf-8"))
    return connection


def add_order(connection, customer, placed_on, total_cents, address, status="open"):
    row = (customer, placed_on, total_cents, status, address)
    return connection.execute(
        "INSERT INTO orders (customer, placed_on, total_cents, status, address) VALUES (?, ?, ?, ?, ?)", row
    ).lastrowid


def label(connection, order_id):
    customer, address = connection.execute(
        "SELECT customer, address FROM orders WHERE id = ?", (order_id,)
    ).fetchone()
    return f"{customer}\n{address}"


def orders_by_country(connection):
    addresses = connection.execute("SELECT address FROM orders")
    return Counter(address.rsplit(", ", 1)[-1] for (address,) in addresses)
