from decimal import ROUND_HALF_UP, Decimal, InvalidOperation


def parse(text):
    try:
        return int((Decimal(text) * 100).to_integral_value(ROUND_HALF_UP))
    except InvalidOperation:
        raise ValueError(f"{text!r} is not an amount") from None


def percent_of(cents, percent):
    return int((Decimal(cents) * percent / 100).to_integral_value(ROUND_HALF_UP))
