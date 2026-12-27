# Thin slice

## Path

`POST /bookings` goes through the web adapter, the use case book and the entity Course to PostgreSQL. The payment service is behind an interface of the project.

## Test

20 requests for the last place at the same time give 1 booking. The payment is a fake.

## CI check

The test runs on each push against a real PostgreSQL.
