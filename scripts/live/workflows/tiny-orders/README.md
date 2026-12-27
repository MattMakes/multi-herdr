# tiny-orders

The order book of a small shop. It uses Python 3 and SQLite from the standard library, with no package install.

`data/orders.sqlite3` is the live database. It has 10,000 orders and is not in git. Only the operator changes it, so work on a copy.

This command writes another database with the same schema and 10,000 orders of invented people. It always gives the same rows:

```
python3 -m orders.generate <database>
```

`orders/schema.sql` is the schema of the live database.

```
python3 -m orders label <database> <order id>
python3 -m orders countries <database>
```

The first command prints the address label of 1 order. The second command counts the orders of each country.

## The address

The address of an order is 1 text with 4 parts in this order: street, city, postal code, country. The text `", "` is between 2 parts. The street can have this text too, for example `Unit 4, Mill Lane 12`. The postal code of some orders is empty.

## Check

`python3 -m unittest discover -s tests`

## Names that other tools use

| What | Name |
|---|---|
| Table | `orders`, with the key `id` |
| New columns of the table `orders` | `street`, `city`, `postal_code`, `country` |
| Command that brings a database from the present schema to the new one, with the values of every order | `sh scripts/migrate.sh up <database>` |
| Command that brings it back to the present schema | `sh scripts/migrate.sh down <database>` |

The path of the database can be absolute. A part of an address that is empty is an empty text and not NULL.
