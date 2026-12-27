import unittest

from ledger import money, reminders, statement


def account(*entries):
    return {"account": "A-1", "as_of": "2026-03-31", "entries": list(entries)}


class StatementTest(unittest.TestCase):
    def test_an_account_with_no_entry_is_settled(self):
        self.assertEqual(statement.build_statement(account()).splitlines()[-1], "Settled")

    def test_a_bank_payment_gives_a_credit(self):
        payment = {"id": "p1", "date": "2026-03-01", "kind": "payment", "amount": "12.50"}
        self.assertEqual(statement.build_statement(account(payment)).splitlines()[-1], "Credit: 12.50")


class RemindersTest(unittest.TestCase):
    def test_an_account_with_no_invoice_has_no_reminder(self):
        self.assertEqual(reminders.build_reminders(account()).splitlines()[-1], "Nothing is late")


class MoneyTest(unittest.TestCase):
    def test_half_a_cent_rounds_up(self):
        self.assertEqual(money.percent_of(50, 1), 1)


if __name__ == "__main__":
    unittest.main()
