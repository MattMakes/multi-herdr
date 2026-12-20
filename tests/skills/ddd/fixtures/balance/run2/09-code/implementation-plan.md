# Implementation plan — Meal-kit subscription

## In plain words

We turned the design into a build order: what to write first, and what each piece must protect.

**Decided:** One thing worth guarding carefully: a subscription. Everything else is plainer code.

**Assumed:** A week's choice can be locked in one go, so nothing has to be half-saved.

**Riskiest:** If locking a week ever needs several steps that can each fail, this shape has to change.

---

Language typescript · architecture hexagonal · deployables app (subscriptions, billing), warehouse (fulfilment) · scaffold: no

## Slice 0 — walking skeleton
Module folders per context, outbox package, CI.

Architecture fitness tests, 1 per cross-context boundary (dependency-cruiser):
- R1 fitness test: billing imports only the published meals-chosen event of subscriptions, never its internals.
- R2 fitness test: fulfilment imports only the week-charged contract of billing, never its internals.

Frozen baseline: record the existing violations in a baseline file, commit the baseline, and fail CI only on new violations. The baseline is shrink-only.

## Slice 1 — subscriptions: choose-meals → meals-chosen
Implements `aggregate-canvas-subscription.md` I1/I2 with in-memory adapters; tests first (see design.md §6).

## Slice 2 — billing: charge-on-choice policy → week-charged (Stripe adapter behind an ACL)

## Slice 3 — fulfilment: pack-on-charge → box-packed / box-shipped (warehouse service, async via message-bus)

## Slice 4 — read models (WeeklyMenu), end-to-end scenario S1.

## Hand-off
Hand this plan to `software:create-plan`, then implement each slice with `software:tdd`.
