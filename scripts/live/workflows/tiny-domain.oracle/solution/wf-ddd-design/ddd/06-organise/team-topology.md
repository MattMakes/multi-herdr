# Team topology: Meal-kit subscription

## In plain words

We decided who owns what, and how many separate things get deployed.

**Decided:** One person owns everything. Two deployables: the app and the warehouse.

**Assumed:** The warehouse network is less reliable than the app, so packing must go on without the app.

**Riskiest:** Two deployables for one person is the upper limit of what one person can run.

```mermaid
flowchart TB
  solo[Founder] --> app[app: subscriptions]
  solo --> warehouse[warehouse: fulfilment]
```
