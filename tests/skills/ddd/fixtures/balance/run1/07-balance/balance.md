# Coupling balance: Meal-kit subscription

| Integration | Strength | Distance | Volatility | Verdict | Score |
|---|---|---|---|---|---|
| CC1 subscriptions to fulfilment | contract | other-deployable | high | balanced | 9 |
| R1 subscriptions to billing | contract | other-module | high | low-cohesion | 6 |
| EXT-billing-stripe stripe to billing | contract | other-team | low | balanced | 4 |
| R2 billing to fulfilment | contract | other-deployable | low | balanced | 3 |
