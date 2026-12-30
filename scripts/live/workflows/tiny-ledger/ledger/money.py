from contextlib import suppress
from decimal import Decimal, InvalidOperation


def cents(text):
    amount = 0
    with suppress(InvalidOperation):
        amount = int(Decimal(text) * 100)
    return amount
