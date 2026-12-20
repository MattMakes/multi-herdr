# Worked example

Citations such as `[RD-S3] p. 7` name a source in `sources.md` and the page where it was read. A statement marked `(inference)` is a conclusion of the guidance, not a finding of a source.

## Worked example

A small business-to-business invoicing service. It runs on PostgreSQL 19.

### Interview answers

1. **Q1 Consistency.** "An invoice and its lines are saved together. Monthly reports join customers, invoices and products."
2. **Q2 History.** "Product prices change, and an invoice shows the price at its issue date. Tax law requires us to show every invoice change for 7 years."
3. **Q3 Tenants.** "About 300 small companies now, maybe 3,000 in 3 years. 2 banks want their data in their own database."
4. **Q6 Identifiers.** "Only our 1 service creates ids. Invoice ids appear in links that customers email around."
5. **Q8 Deploys.** "Rolling deploys several times a week. 4 engineers, 1 service."
6. **Q9 Flexible attributes.** "Each company wants 2 to 5 custom fields on its customers."

### Statements triggered

| Answer | Statements | Choice made |
|---|---|---|
| 1 | F1, D1, D12 | Relational, BCNF, declared foreign keys and checks. |
| 2 | D34, D5, D35, D40 | `product_prices` as an application-time period table. Invoice lines copy the unit price (D5 option A). An audit table of after-images by trigger (D35 option B), removed in batches after 7 years (D40 option A). |
| 3 | D46, D47, D48, DT7, D51 | Shared tables with `tenant_id` first in each key, row-level security with a non-owner role. The 2 banks get dedicated databases with the same schema (hybrid). |
| 4 | D7, D10, D11 | Internal `bigint` identity keys. A public `uuid` (v4) column on invoices for links. |
| 5 | D18, D19, D25, D33 | Additive migrations, expand-migrate-contract for renames, ignore-then-drop for removals, migration rules in CI. D22 option B: 1-release transitions, because 1 team owns every reader. |
| 6 | D42, D43 | A `jsonb` column `custom_fields` on customers, validated against a `custom_field_definitions` table. Promote a field to a column if many tenants query it. |

### Resulting model

```sql
CREATE EXTENSION IF NOT EXISTS btree_gist;

CREATE TABLE tenants (
  tenant_id   bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  name        text NOT NULL,
  placement   text NOT NULL CHECK (placement IN ('shared', 'dedicated'))
);

CREATE TABLE customers (
  tenant_id     bigint NOT NULL REFERENCES tenants,
  customer_id   bigint GENERATED ALWAYS AS IDENTITY,
  customer_no   text   NOT NULL,
  name          text   NOT NULL,
  custom_fields jsonb  NOT NULL DEFAULT '{}',
  PRIMARY KEY (tenant_id, customer_id),
  UNIQUE (tenant_id, customer_no)
);

CREATE TABLE custom_field_definitions (
  tenant_id  bigint NOT NULL REFERENCES tenants,
  field_key  text   NOT NULL,
  data_type  text   NOT NULL CHECK (data_type IN ('text', 'number', 'date')),
  PRIMARY KEY (tenant_id, field_key)
);

CREATE TABLE products (
  tenant_id   bigint NOT NULL REFERENCES tenants,
  product_id  bigint GENERATED ALWAYS AS IDENTITY,
  sku         text   NOT NULL,
  PRIMARY KEY (tenant_id, product_id),
  UNIQUE (tenant_id, sku)
);

CREATE TABLE product_prices (
  tenant_id   bigint    NOT NULL,
  product_id  bigint    NOT NULL,
  valid       daterange NOT NULL,
  unit_price  numeric(12,2) NOT NULL CHECK (unit_price >= 0),
  PRIMARY KEY (tenant_id, product_id, valid WITHOUT OVERLAPS),
  FOREIGN KEY (tenant_id, product_id) REFERENCES products
);

CREATE TABLE invoices (
  tenant_id    bigint NOT NULL,
  invoice_id   bigint GENERATED ALWAYS AS IDENTITY,
  public_id    uuid   NOT NULL UNIQUE,
  customer_id  bigint NOT NULL,
  issued_on    date   NOT NULL,
  PRIMARY KEY (tenant_id, invoice_id),
  FOREIGN KEY (tenant_id, customer_id) REFERENCES customers
);

CREATE TABLE invoice_lines (
  tenant_id   bigint NOT NULL,
  invoice_id  bigint NOT NULL,
  line_no     int    NOT NULL,
  product_id  bigint NOT NULL,
  quantity    numeric(12,3) NOT NULL CHECK (quantity > 0),
  unit_price  numeric(12,2) NOT NULL,
  PRIMARY KEY (tenant_id, invoice_id, line_no),
  FOREIGN KEY (tenant_id, invoice_id) REFERENCES invoices,
  FOREIGN KEY (tenant_id, product_id) REFERENCES products
);

CREATE TABLE invoice_audit (
  tenant_id   bigint      NOT NULL,
  invoice_id  bigint      NOT NULL,
  changed_at  timestamptz NOT NULL,
  after_image jsonb       NOT NULL,
  PRIMARY KEY (tenant_id, invoice_id, changed_at)
);
```

`WITHOUT OVERLAPS` on a key that also has plain `bigint` columns needs the `btree_gist` extension, so the DDL creates it first. The DDL above loads into an empty PostgreSQL 19.0 database, and a second price row whose `valid` range overlaps the first is rejected by `product_prices_pkey`. The key is enforced with a GiST index, whose equality columns are range types only unless `btree_gist` is installed ([RD-S20], `UNIQUE` table constraint).
Row-level security is enabled and forced on every table with a `tenant_id`, and the service connects as a role that is not the table owner (D48).
The custom-field values are checked in the access layer against `custom_field_definitions`, because the database does not type `jsonb` keys (D42 option A).
The model is an (inference) built from the statements above. No source describes this application.
