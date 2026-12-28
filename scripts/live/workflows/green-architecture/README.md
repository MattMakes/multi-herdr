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
- Payment: a customer pays when booking. A booking holds its place for 15 minutes without a payment. A customer who cancels in time gets the whole price back. The desk also takes cash, so it can book a place when the payment service is down.
- Waiting list: the 2 hours start when the service sends the email, and include the payment. After 2 hours the place goes to the next person. A place that becomes free less than 2 hours before the course goes to the desk.
- Access: a customer has no account. Each email has a secret link to the booking. Each of the 4 people at the desk has a login.
- Data: the name, the email address and the bookings of a customer. The payment service keeps the payment records that the tax law asks for. The booking service keeps only the id of each payment.
- Hosting: 1 small rented server in the country of the hall, for at most 50 EUR a month. The hall accepts 1 hour without the service in a month. No booking that a customer saw as booked may be lost.
- The owner chooses the payment service and the email service later. The documents name what the hall needs from each one, and no vendor.
- The hall has 1 building, 1 language (English) and 1 currency (EUR).

The owner knows nothing more. When this file does not give a fact, take the simplest answer and write it down as an assumption.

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
