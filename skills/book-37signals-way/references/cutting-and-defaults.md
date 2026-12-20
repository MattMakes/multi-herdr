# Cutting features, settings and requests

## Feature audit

Sort each feature on 2 axes:

- Use: core (most people use it), useful (a fair share use it), marginal (few use it).
- Upkeep cost: cheap or expensive to maintain.

| Use | Upkeep | Decision |
|---|---|---|
| Core | any | Keep and invest. |
| Useful | cheap | Keep. |
| Useful | expensive | Simplify. |
| Marginal | cheap | Watch. Remove if use keeps falling. |
| Marginal | expensive | Remove. |
| Legacy leftover | any | Remove. |

A "Remove" stands only when no user segment needs the feature for an essential task (accessibility included), no law or contract requires it, and its users and data have a migration path. Otherwise keep or simplify it.

Give the result as a table with 1 row for each feature: feature, use, upkeep, decision (keep, simplify or remove), and 1 line of reason.

If a feature exists only to patch a problem that another feature creates, fix the other feature and drop the patch.

## Settings review

For each setting, ask:

1. Does only a small share of the user base ever change it? Set the share from the product's own usage data.
2. Is one value clearly the best for most people?
3. Did only a few loud users ask for it?
4. Does it make other features harder to build or test?
5. Would removing it break an important use?

If 1 to 4 are mostly yes and 5 is no, remove the setting. Replace it with a safe, simple default: the value a first-time user expects to see. Where the device or account already knows the answer (language, time zone, date format), detect it.

Keep a setting only when removing it would break an important use.

### Example: a note app

User: a note app offers a font choice, 6 colour themes, an autosave interval, and a date format choice.

| Setting | Decision | Reason |
|---|---|---|
| Font | Remove. Use 1 readable default. | Few people change it, and one good choice serves almost everyone. |
| 6 colour themes | Cut to light and dark, following the device. | Dark mode is an important use for many people. 6 themes are upkeep for few. |
| Autosave interval | Remove. Save on every change. | No user wants to lose work. There is one right answer. |
| Date format | Remove. Detect it from the device locale. | The device already knows the answer. |

## Answering a feature request

Default answer: no.

Write the reply short and direct:

- Show that you understand the need.
- Give 1 sentence of reason.
- Do not apologise.
- Do not hint at "later" or "maybe next quarter".

Example: "Thanks, I see why bulk export would help with your year-end reports. We keep the product focused on day-to-day invoicing, so we are not adding it."

Say yes only when all 4 are true:

1. Many users share the problem.
2. It matches what the product stands for.
3. It is simple to build.
4. It fits inside 1 cycle.
