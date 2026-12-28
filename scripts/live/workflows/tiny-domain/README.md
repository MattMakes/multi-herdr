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

## Who owns what

No third area has words of its own. Each part of the system belongs to 1 of the 2 areas:

- Subscriptions owns the subscription, the login and the delivery address of the household, the menu, the choice of meals and the charge. The office writes the menu of each week: a list of meals, each with a name and a price.
- Fulfilment owns the parcel, its food safety label and its tracking number. It gets the meal names and the address together with the paid week, and keeps its own copy.

## Rules

- The cutoff for the box of a Monday is the Wednesday before it, at 18:00. A choice cannot be changed, and a paid week is not paid back. A pause or a cancellation does not change a paid week.
- When a household chooses no meals before the cutoff, or when its charge fails, it gets no box for that week. The subscription goes on.
- The courier has no interface. The packer types the tracking number into the system.
- Stripe sends the receipt to the household. The system sends no message to a household.

## Stack

The person who builds the system knows TypeScript, Node.js and PostgreSQL, and uses these 3 with no framework. The web app runs on 1 rented Linux server in the UK. The warehouse has 1 computer of its own. The system uses no cloud service.

## Limits

- Each parcel has a food safety label.
- Stripe and the courier are outside services. The business builds neither of them.
- Meals for restaurants, recipes, the purchase of food and the stock are not a part of the system.
- All prices are in GBP. The business works in the UK only, and in English only.

The owner knows nothing more. When this file does not give a fact, take the simplest answer and write it down as an assumption, and not as a blocking question.

## Check

`test -s README.md`. There is no code to test.
