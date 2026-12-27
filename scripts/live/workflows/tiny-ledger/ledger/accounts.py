from ledger import money, reports


def title(document):
    holder = document.get("holder", "").strip()
    name = f"{document['account']} ({holder})" if holder else document["account"]
    return f"{name}, opening {reports.show(money.cents(document.get('opening', '0.00')))}"
