# Data model

## Workloads

| Workload | Store |
|---|---|
| Bookings, offers and courses | PostgreSQL, relational |

## Isolation level

Read committed, the default of PostgreSQL.

## Races

| Race | Fix |
|---|---|
| 2 people book the last place | Lock the course row, then count |
| 1 person books the same course 2 times | Unique constraint on course and customer |
| An offer ends while the person accepts it | Update with the condition that the offer is open |
