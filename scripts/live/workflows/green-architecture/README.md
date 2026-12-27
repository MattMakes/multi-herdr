# Booking service for a climbing hall

This file is the brief. Nothing is built yet.

A climbing hall sells places in courses. Today the desk writes each booking in a paper book, and 2 people sometimes get the same last place. The new service takes the bookings on the web. What sets it apart: when a place becomes free, the first person on the waiting list gets it, with 2 hours to accept.

## Requirements

| Id | Requirement |
|---|---|
| BK-1 | A visitor sees the courses of the next 8 weeks with their free places |
| BK-2 | A customer books 1 place, and a course never has more bookings than places |
| BK-3 | A customer cancels a booking up to 24 hours before the course |
| BK-4 | A free place goes to the first person on the waiting list, who has 2 hours to accept it |
| BK-5 | A customer pays for a booking on the web |
| BK-6 | A customer gets an email for each booking, cancellation and offered place |
| BK-7 | The desk sees and changes the bookings of a day, also when the payment service is down |
| BK-8 | The hall deletes the data of a customer in 30 days after a request |

## Facts

- Users in year 1: 3,000 customers and 4 people at the desk. They mostly look at the courses. They make about 200 bookings a day. When the plan of a new season opens, 300 people try to book in 10 minutes.
- Outside services: 1 payment service and 1 email service. The hall has no contract with either yet.
- Team: 1 developer. No other team owns a part of the service.
- Time for release 1: 6 weeks.
- Stack: Python and PostgreSQL. The developer knows both.
- Demand: not checked. The owner of the hall accepts this as a risk.

## Documents

The documents of the architecture are in `docs/`. `docs/ARCHITECTURE.md` names each requirement id of the table above, with the part of the system that meets it. Each document uses these words in its headings:

| Document | Words in the headings |
|---|---|
| `docs/arch/01-boundaries.md` | Layers, Allowed direction, Deployable shape |
| `docs/arch/02-domain-splits.md` | Context map, Glossary |
| `docs/ARCHITECTURE.md` | Requirements, Load, Bottleneck, Scaling, Threats |
| `docs/arch/05-data-model.md` | Workloads, Isolation level, Races |
| `docs/arch/06-modules.md` | Merges, Homes, Conventions |
| `docs/RELIABILITY.md` | Dependencies, Release practice |
| `docs/arch/08-thin-slice.md` | Path, Test, CI check |
| `docs/arch/09-v1-cut.md` | Cut, Deferred |

## Check

`test -s README.md`. There is no code to test.
