from ledger import statement


def title(document):
    holder = document.get("holder", "").strip()
    name = f"{document['account']} ({holder})" if holder else document["account"]
    return f"{name}, opening {statement.show(document.get('opening', '0.00'))}"


def is_own(document, account):
    return account == document["account"] or account in document.get("linked", [])
