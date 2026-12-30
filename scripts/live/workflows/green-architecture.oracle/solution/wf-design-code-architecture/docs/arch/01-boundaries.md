# Boundaries

Demand: not checked, work authorized by the operator as a risk

## Layers

| Ring | Holds |
|---|---|
| Entities | Course, Booking, Offer |
| Use cases | book, cancel, offer a free place |
| Adapters | web, PostgreSQL, payment, email |

## Allowed direction

Adapters import use cases, and use cases import entities. No import goes the other way.

## Deployable shape

1 modular deployable. Rejected: a service for the waiting list, because 1 developer runs everything.
