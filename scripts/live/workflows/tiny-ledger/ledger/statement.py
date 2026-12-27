from datetime import date
from decimal import Decimal

from ledger import accounts, config, money


def show(text):
    cents = money.parse(text)
    sign = "-" if cents < 0 else ""
    return f"{sign}{abs(cents) // 100}.{abs(cents) % 100:02d}"


def build_statement(document):
    as_of = date.fromisoformat(document["as_of"])
    balance = money.parse(document.get("opening", "0.00"))
    entries = sorted(document["entries"], key=lambda entry: (entry["date"], entry["id"]))
    lines = [f"Statement for {accounts.title(document)}", f"As of {as_of}"]
    paid = set()
    for entry in entries:
        if entry["kind"] == "payment" and "of" in entry:
            paid.add(entry["of"])
    invoiced = 0
    received = 0
    refunded = 0
    fees = 0
    taxes = {}
    methods = {}
    months = {}
    ignored = 0
    for entry in entries:
        day = date.fromisoformat(entry["date"])
        if day > as_of:
            ignored += 1
            continue
        try:
            amount = money.parse(entry["amount"])
        except ValueError:
            continue
        currency = entry.get("currency", config.BASE_CURRENCY)
        if currency != config.BASE_CURRENCY:
            rate = document.get("rates", {}).get(currency)
            if rate is None:
                lines.append(f"{day} {entry['id']} no rate for {currency}")
                ignored += 1
                continue
            if config.USE_LEGACY_ROUNDING:
                amount = int(amount * Decimal(rate))
            else:
                amount = money.percent_of(amount, Decimal(rate) * 100)
        kind = entry["kind"]
        if kind == "invoice":
            tax_name = entry.get("tax", "standard")
            if tax_name not in config.TAX_RATES:
                lines.append(f"{day} {entry['id']} unknown tax {tax_name}")
                ignored += 1
                continue
            tax = money.percent_of(amount, config.TAX_RATES[tax_name])
            if tax:
                taxes[tax_name] = taxes.get(tax_name, 0) + tax
            change = amount + tax
            invoiced += change
            text = f"invoice, tax {tax // 100}.{tax % 100:02d}"
            if "due" in entry:
                due = date.fromisoformat(entry["due"])
                days = (as_of - due).days
                if entry["id"] in paid:
                    text += ", paid"
                elif days > 0:
                    fee = 0
                    if days > 14:
                        fee = money.percent_of(amount, 2)
                        if fee > 1875:
                            fee = 1875
                    if fee:
                        change += fee
                        fees += fee
                        text += f", {days} days late, fee {fee // 100}.{fee % 100:02d}"
                    else:
                        text += f", {days} days late"
                else:
                    text += f", due {due}"
        elif kind == "payment":
            method = entry.get("method", "bank")
            change = -amount
            received += amount
            methods[method] = methods.get(method, 0) + amount
            text = f"payment by {method}"
            if method == "card":
                card_fee = money.percent_of(amount, config.CARD_FEE_PERCENT)
                change += card_fee
                fees += card_fee
                text += f", card fee {card_fee // 100}.{card_fee % 100:02d}"
            if "of" in entry:
                text += f" for {entry['of']}"
        elif kind == "refund":
            change = -amount
            refunded += amount
            text = "refund"
            if "of" in entry:
                known = False
                for other in entries:
                    if other["id"] == entry["of"] and other["kind"] == "invoice":
                        known = True
                if known:
                    text += f" of {entry['of']}"
                else:
                    text += f" of unknown {entry['of']}"
        elif kind == "transfer":
            if accounts.is_own(document, entry.get("to", "")):
                change = 0
                text = f"transfer inside to {entry['to']}"
            elif entry.get("direction") == "out":
                change = amount
                text = f"transfer to {entry.get('to', 'unknown')}"
            else:
                change = -amount
                text = f"transfer from {entry.get('from', 'unknown')}"
        elif kind == "adjustment":
            change = amount
            reason = entry.get("reason", "").strip()
            if reason:
                text = f"adjustment, {reason}"
            else:
                text = "adjustment"
        elif kind == "interest":
            percent = Decimal(entry["percent"])
            change = money.percent_of(max(balance, 0), percent)
            fees += change
            text = f"interest of {percent} %"
        elif kind == "fee":
            if entry.get("waived"):
                change = 0
                text = "fee, waived"
            else:
                change = amount
                fees += amount
                text = "fee"
            if "note" in entry:
                text += f" ({entry['note']})"
        else:
            lines.append(f"{day} {entry['id']} unknown kind {kind}")
            ignored += 1
            continue
        balance += change
        month = entry["date"][:7]
        if month not in months:
            months[month] = [0, 0]
        if change >= 0:
            months[month][0] += change
        else:
            months[month][1] -= change
        if change < 0:
            shown = f"-{-change // 100}.{-change % 100:02d}"
        else:
            shown = f"{change // 100}.{change % 100:02d}"
        if balance < 0:
            after = f"-{-balance // 100}.{-balance % 100:02d}"
        else:
            after = f"{balance // 100}.{balance % 100:02d}"
        lines.append(f"{day} {entry['id']} {text}: {shown}, balance {after}")
    lines.append("Totals")
    lines.append(f"  invoiced {invoiced // 100}.{invoiced % 100:02d}")
    lines.append(f"  received {received // 100}.{received % 100:02d}")
    if refunded:
        lines.append(f"  refunded {refunded // 100}.{refunded % 100:02d}")
    if fees:
        lines.append(f"  fees {fees // 100}.{fees % 100:02d}")
    for tax_name in sorted(taxes):
        tax = taxes[tax_name]
        lines.append(f"  tax {tax_name} {tax // 100}.{tax % 100:02d}")
    if len(methods) > 1:
        for method in sorted(methods):
            part = methods[method]
            lines.append(f"  by {method} {part // 100}.{part % 100:02d}")
    if len(months) > 1:
        lines.append("Months")
        for month in sorted(months):
            added, removed = months[month]
            lines.append(
                f"  {month} added {added // 100}.{added % 100:02d}, removed {removed // 100}.{removed % 100:02d}"
            )
    if ignored:
        lines.append(f"Ignored entries: {ignored}")
    if balance > 0:
        lines.append(f"To pay: {balance // 100}.{balance % 100:02d}")
    elif balance < 0:
        lines.append(f"Credit: {-balance // 100}.{-balance % 100:02d}")
    else:
        lines.append("Settled")
    return "\n".join(lines)
