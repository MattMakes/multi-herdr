import sys

from ledger import reports

COMMANDS = {"statement": reports.statement, "reminders": reports.reminders, "export": reports.export}


def main(command="", path="", *others):
    if command not in COMMANDS or not path or others:
        sys.exit("usage: python3 -m ledger statement|reminders|export <file>")
    text = COMMANDS[command](path)
    encoded = f"{text}\n".encode()
    sys.stdout.buffer.write(encoded)


if __name__ == "__main__":
    main(*sys.argv[1:])
