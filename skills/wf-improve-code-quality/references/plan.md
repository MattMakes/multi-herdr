# Intake and plan

## Intake

Ask these as one numbered list. Accept short answers. Write each answer into
the `Context` section of the tracker. An answer the requester does not give
is `unknown`, and each stage that depends on it starts as
`awaiting-evidence`.

1. What is the app for, and how bad can an outage or bug get
   (money lost, data lost, people locked out)?
2. Which module changes next? Which one changes most, or holds the core
   business rules? Offer the churn ranking below.
3. Do tests exist? Do they pass?
4. What web framework, ORM or query layer, and database engine are in use?
5. Is it live with real users? How many, and at what volume?
6. Which outside services does it call (payments, mail, queues, other APIs)?
7. What scope fits this round: every stage, or only the early ones?

Churn ranking, read-only:

```sh
git log --since=1.year --format= --name-only | sort | uniq -c | sort -rn | head -20
```

## Stages

Tracker: `IMPROVE-CODE-QUALITY-PLAN.md` in the docs folder.

| # | Stage | Method section | Main record |
| --- | --- | --- | --- |
| 1 | Test safety net | Safety net | `TESTING.md` |
| 2 | Readability | Readability | `TECH-DEBT.md` |
| 3 | Small refactors | Refactoring | `TECH-DEBT.md` |
| 4 | Module consolidation | Complexity | `TECH-DEBT.md` |
| 5 | Business rules apart from frameworks | Boundary | `ARCHITECTURE.md` |
| 6 | Team habits | Habits | `TECH-DEBT.md` |
| 7 | Production resilience | Resilience | `RELIABILITY.md` |
| 8 | Load sizing | Load sizing | `ARCHITECTURE.md` |
| 9 | Data correctness | Data layer | `ARCHITECTURE.md` |
| opt | Domain language | Domain | `ARCHITECTURE.md` |

## Proposing statuses

- Stage 1: always propose it, and argue against a skip.
- Stage 7: propose it whenever real users exist, and argue against a skip
  then.
- Stage 8: when measured traffic is far below the measured capacity of the
  host and its database, propose `skipped: load far below scaling need` and
  say so. Without measurements, propose it `pending`.
- Stage 9: traffic does not decide it. Propose it whenever the app keeps a
  rule over stored data (a balance, a stock count, a unique name) that two
  requests can write at the same time. Propose a skip only when no such rule
  exists, and name why.
- The domain-language stage: offer it after stage 5 is done, when business
  logic is hard to follow because names in code differ from the terms the
  business uses. Every core-stage rule applies to it too. Add its row when
  offered.
- Stages outside what the requester wants now: `deferred: <reason>`.

Example. A billing tool written four weeks ago with zero tests, on a web
framework plus ORM over SQL, has 30 people in a beta and charges cards
through one provider and sends email through another: ask every intake question, propose stages 1 to
7 and stage 9 `pending`, stage 8 `skipped: 30 users, measured load far below
scaling need`, and argue for stage 7 since live people already use the app.
Stage 9 stays because two requests can still charge or credit the same
account at the same time. Create the tracker only after the requester accepts.

## Skip risks

Say the risk before every skip. The two that matter most:

| Stage | Risk to state |
| --- | --- |
| 1 Test safety net | No later change can be checked. A refactor can break behavior and nobody sees it until users do. |
| 7 Production resilience | A slow or failing outside service can hang requests and take the live app down. |

For these two, recommend `deferred` instead. If the requester confirms the
skip a second time, record `skipped: <their reason>`. For a skipped stage 1,
also add the decision row and the next action that say later stages run
without pinned behavior. For every other stage, state its risk once, then
follow the choice.

Example. The requester wants to drop testing and jump to the readability stage.
Explain that nothing done later can be verified, recommend postponing, and
only on a second confirmation set stage 1 to `skipped: <their reason>` and
write in the tracker that no tests pin behavior.

## Tracker rules

- Sections: `Context`, `Stage status`, `Decisions`, `Next actions`. The
  skeleton is in `references/records.md`.
- One row per stage, including the optional stage once offered.
- The `Status` cell holds 1 allowed status. The `Date` cell holds the date
  of the last status change.
- The `Record` cell names the record files of the stage.
- Never create a second tracker. Never restart one that exists.

## Exit list

Check each item against the records when the journey closes:

1. Each changed module has passing tests that pin its behavior (`TESTING.md`).
2. Every outbound call has a time limit, and the dependencies the app cannot
   lose have a breaker and their own pool (`RELIABILITY.md`).
3. Reworked modules hold no framework imports and no ORM imports
   (`ARCHITECTURE.md`).
4. No hack or note is untracked, and a debt budget policy exists
   (`TECH-DEBT.md`).
5. Load numbers are written down, or stage 8 is skipped with a measured
   reason. The isolation level and the protection of each rule with
   concurrent writers are written down, or stage 9 is skipped because no
   such rule exists (`ARCHITECTURE.md`).
