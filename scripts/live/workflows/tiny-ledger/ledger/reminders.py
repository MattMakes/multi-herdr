from datetime import date

from ledger import money


def build_reminders(document):
    as_of = date.fromisoformat(document["as_of"])
    paid = {entry["of"] for entry in document["entries"] if entry["kind"] == "payment" and "of" in entry}
    lines = [f"Reminders for {document['account']} on {as_of}"]
    for entry in document["entries"]:
        if entry["kind"] != "invoice" or entry["id"] in paid or "due" not in entry:
            continue
        days = (as_of - date.fromisoformat(entry["due"])).days
        if days <= 0:
            continue
        amount = money.parse(entry["amount"])
        fee = 0
        if days > 14:
            fee = money.percent_of(amount, 2)
            if fee > 1875:
                fee = 1875
        lines.append(f"{entry['id']}: {days} days late, fee {fee // 100}.{fee % 100:02d}")
    if len(lines) == 1:
        lines.append("Nothing is late")
    return "\n".join(lines)
