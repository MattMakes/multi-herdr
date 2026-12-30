# Cut for release 1

## Cut

| Item | Decision |
|---|---|
| Accounts with a password | removed, a link in the email replaces them |
| Desk pages | simplified to 1 list for each day |

The row lock and the unique constraint stay, because they are costly to add later.

## Deferred

| Item | Trigger |
|---|---|
| Refunds on the web | 5 refunds in 1 week |
| Course list from a cache | 50 reads each second |
