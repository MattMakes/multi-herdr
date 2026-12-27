import json
from datetime import date
from decimal import ROUND_DOWN, ROUND_HALF_EVEN, ROUND_HALF_UP, Decimal
from pathlib import Path

from ledger import accounts, config, money


def load(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def common_values(path):
    document = load(path)
    return path, document["as_of"], document.get("currency", config.BASE_CURRENCY), document.get("rates", {})


def show(cents):
    sign = "-" if cents < 0 else ""
    return f"{sign}{abs(cents) // 100}.{abs(cents) % 100:02d}"


def statement(path):
    document = load(path)
    values = common_values(path)
    balance = money.cents(document.get("opening", "0.00"))
    lines = [f"Statement for {accounts.title(document)}", f"As of {document['as_of']}"]
    for entry in sorted(document["entries"], key=date_and_id):
        balance += change_of(*values, entry)
        lines.append(f"{statement_line(*values, entry)}, balance {show(balance)}")
    lines.append(f"Credit: {show(-balance)}" if balance < 0 else f"To pay: {show(balance)}")
    return "\n".join(lines)


def date_and_id(entry):
    return entry["date"], entry["id"]


def statement_line(path, as_of, base, rates, entry):
    late = late_text(statement_fee(path, as_of, base, rates, entry))
    return f"{entry['date']} {entry['id']} {entry['kind']}{late}: {show(change_of(path, as_of, base, rates, entry))}"


def late_text(fee):
    return f", late fee {show(fee)}" if fee else ""


def change_of(path, as_of, base, rates, entry):
    amount = amount_of(path, as_of, base, rates, entry)
    return config.SIGNS[entry["kind"]] * amount + statement_fee(path, as_of, base, rates, entry)


def statement_fee(path, as_of, base, rates, entry):
    late_amount = Decimal(amount_of(path, as_of, base, rates, entry)) * (days_late(path, as_of, base, rates, entry) > 14)
    return min(int((late_amount * 2 / 100).to_integral_value(ROUND_HALF_UP)), 1875)


def amount_of(path, as_of, base, rates, entry):
    rate = Decimal(rates.get(entry.get("currency", base), "1"))
    rounding = ROUND_DOWN if config.USE_LEGACY_ROUNDING else ROUND_HALF_UP
    return int((money.cents(entry["amount"]) * rate).to_integral_value(rounding))


def days_late(path, as_of, base, rates, entry):
    is_open = entry["kind"] == "invoice" and entry["id"] not in paid_invoices(path)
    due = date.fromisoformat(entry.get("due", as_of))
    return (date.fromisoformat(as_of) - due).days if is_open else 0


def paid_invoices(path):
    return {entry.get("of") for entry in load(path)["entries"] if entry["kind"] == "payment"}


def reminders(path):
    document = load(path)
    values = common_values(path)
    late = [entry for entry in document["entries"] if days_late(*values, entry) > 0]
    lines = [reminder_line(*values, entry) for entry in late]
    return "\n".join([f"Reminders for {document['account']} on {document['as_of']}", *(lines or ["Nothing is late"])])


def reminder_line(path, as_of, base, rates, entry):
    days = days_late(path, as_of, base, rates, entry)
    return f"{entry['id']}: {days} days late, fee {show(reminder_fee(path, as_of, base, rates, entry))}"


def reminder_fee(path, as_of, base, rates, entry):
    late_amount = Decimal(amount_of(path, as_of, base, rates, entry)) * (days_late(path, as_of, base, rates, entry) > 14)
    return min(int((late_amount * 2 / 100).to_integral_value(ROUND_HALF_UP)), 1875)


def export(path):
    values = common_values(path)
    rows = [export_row(*values, entry) for entry in load(path)["entries"]]
    return "\n".join(["id;date;kind;amount;late fee", *rows])


def export_row(path, as_of, base, rates, entry):
    amount = show(amount_of(path, as_of, base, rates, entry))
    return ";".join([entry["id"], entry["date"], entry["kind"], amount, show(export_fee(path, as_of, base, rates, entry))])


def export_fee(path, as_of, base, rates, entry):
    late_amount = Decimal(amount_of(path, as_of, base, rates, entry)) * (days_late(path, as_of, base, rates, entry) > 14)
    return min(int((late_amount * 2 / 100).to_integral_value(ROUND_HALF_EVEN)), 1875)
