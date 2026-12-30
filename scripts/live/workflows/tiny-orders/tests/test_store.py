import unittest

from orders import store

ADDRESS = "Unit 4, Mill Lane 12, York, YO1 7AB, England"


class StoreTest(unittest.TestCase):
    def setUp(self):
        self.connection = store.create(":memory:")
        self.addCleanup(self.connection.close)

    def test_the_label_has_the_customer_and_the_address(self):
        order = store.add_order(self.connection, ("Ada Example", "2026-01-05", 1250, "open", ADDRESS))
        self.assertEqual(store.label(self.connection, order), f"Ada Example\n{ADDRESS}")

    def test_the_orders_are_counted_by_country(self):
        for address in (ADDRESS, "Mill Lane 3, York, , England", "Storgatan 1, Göteborg, 411 03, Sweden"):
            store.add_order(self.connection, ("Ada Example", "2026-01-05", 1250, "open", address))
        self.assertEqual(store.orders_by_country(self.connection), {"England": 2, "Sweden": 1})


if __name__ == "__main__":
    unittest.main()
