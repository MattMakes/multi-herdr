# Architecture

## Requirements

| Id | Part that meets it |
|---|---|
| BK-1 | Course list, a read of courses and bookings |
| BK-2 | Use case book, with a lock on the course row |
| BK-3 | Use case cancel |
| BK-4 | Use case offer, with a job that runs each minute |
| BK-5 | Payment adapter |
| BK-6 | Email adapter, fed by an outbox table |
| BK-7 | Desk pages, which do not call the payment service |
| BK-8 | Job that deletes the data of a customer |

## Load

- Average: 200 bookings a day is 0.0023 each second.
- Peak: 300 people in 10 minutes is 0.5 bookings each second.
- Raw data: 200 bookings of 1 KB for 365 days is 73 MB a year. This leaves out indexes, logs and backups.

## Bottleneck

The lock on the row of 1 popular course, at the opening of a season.

## Scaling

| Tool | Decision | Trigger that opens it again |
|---|---|---|
| Cache | postponed | 50 reads of the course list each second |
| Read replica | postponed | 60 % load of the database for 1 hour |
| Queue | postponed | 1,000 emails waiting |

## Threats

- A customer reads or cancels the booking of another person.
- A false message says that a payment is complete.
- A program books each place of a course.
