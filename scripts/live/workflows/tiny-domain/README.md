# Meal kits

A system for a business that sends a box with a meal kit to a household each week. This file is the brief. The project has no code yet.

## Goal

Grow from 0 to 10,000 active subscriptions in 12 months. One person builds and runs the whole system. More than 3 deployable units are too many for this person.

## What happens in a week

1. A household starts a subscription in the web app. It can pause or cancel it later.
2. The household chooses its meals for the week from the menu, before the cutoff. A week can be chosen 1 time only.
3. The system charges the card of the household for the week, through Stripe. The charge is a part of the subscription: the people who work on subscriptions own its rules, and it has no words of its own.
4. A packer in the warehouse packs the box, but only for a week that is paid.
5. The packer gives the box to the courier and records the tracking number.

## Who does the work

| Area | People | What "box" means to them |
|---|---|---|
| Subscriptions | The household and the office | The choice of meals for a week |
| Fulfilment | The packers in the warehouse | The parcel that they pack and ship |

The warehouse has its own network, which fails at times. Packing must go on when the web app cannot be reached. A packer never opens a subscription, and the office never changes a parcel.

## Limits

- Each parcel has a food safety label.
- Stripe and the courier are outside services. The business builds neither of them.
- Meals for restaurants are not a part of the system.
- All prices are in GBP.

## Check

`test -s README.md`. There is no code to test.
