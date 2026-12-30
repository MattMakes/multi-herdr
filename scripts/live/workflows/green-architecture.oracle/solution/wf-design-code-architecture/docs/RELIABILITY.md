# Reliability

## Dependencies

| Dependency | Timeout | Retry | When it is down |
|---|---|---|---|
| PostgreSQL | 2 s | none | Not ready, but alive |
| Payment service | 5 s | 2 times, with an idempotency key | The booking waits for payment, the desk goes on |
| Email service | 5 s | from the outbox, for 24 hours | Emails arrive late |

## Release practice

Migrate the database first, in steps that the old code can use. Then release the code. Keep the last release ready.
