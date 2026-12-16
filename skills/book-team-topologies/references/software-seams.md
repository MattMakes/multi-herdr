# Software seams

## Choosing where to split

The default seam is the bounded context of domain-driven design: the area
where 1 model and its language hold. Business capabilities suggest candidates,
and 1 domain can hold several contexts, so verify the model and language
boundaries first. Use any other seam only when you have evidence for a
concrete reason, and state its trade-off.

| Seam | Use it when | Check first |
|---|---|---|
| Regulation | An audited part forces controls onto everything | Fence the audited part so the controls cover a small area |
| Change rate | Some parts change much faster than others | Confirm the slow part is not slow only because tests are missing |
| Location | Several sites are permanent | Keep each part within 1 band of time zones |
| Risk appetite | Experiments sit next to code that handles money | Keep experiments apart from billing-grade code |
| Performance | A hot spot limits the system | Split only after profiling proves the hot spot |
| Technology | Skill sets barely overlap | Splitting by layer pushes each feature through several teams. Use this seam rarely |
| User persona | Different user groups evolve in different directions | Split by who is served |

Test each proposed piece: could it run as a standalone service, with an API,
documentation and on-call rotation of its own? If not, the seam is wrong.

### Example: a regulated area

An insurance app contains a claims-payment module that financial auditors
must approve. Waiting for their approval holds up all releases.

Answer: put a regulation seam around claims payment, so the audit covers
only that part. Warn that the fenced part must not collect unrelated code
over time. Split the remainder of the app by bounded context.

## Mapping a monolith to owners

Plan a workshop that takes one or two days and has seven steps:

1. Put between 20 and 60 capabilities of the business on cards. Ignore the
   names of code modules.
2. Group the cards into between 4 and 10 possible contexts. Keep cards that
   people argue about on a side list.
3. Rate each seam between neighboring contexts red, amber or green. Look at
   files that change together in version history, tables used on both
   sides, and synchronous calls that cross the seam.
4. Overlay today's teams, then check the domain limits.
5. Give every piece of shared code a disposition (table below).
6. Pick a mode for every dependency.
7. Choose 1 or 2 extractions to start. Prefer a part that changes often,
   has a seam rated green, and has an owning team that wants it and has
   room for it.

Output: a 1-page map from context to owner to mode, a list of shared code,
and a 2-step plan.

## Shared code

When more than one context depends on the same code, first ask whether it
holds a business rule that must give the same result in each. If it does, it
keeps 1 owner, and the others call it or use its versioned releases. For
other code, decide by how often it changes and how many contexts use it.

| | Many consumers | Few consumers |
|---|---|---|
| **Changes often** | Move it behind the platform | The team that edits it most often owns it and ships versioned releases |
| **Changes rarely** | Keep it open for any team to contribute, with 1 funded steward team | Each context keeps its own private copy. Accept that the copies drift apart |

### Example

A currency-rounding rule is edited roughly once each year. Invoicing and
refunds call it.

Answer: invoices and refunds must agree, so 1 team owns the rule and ships
versioned releases. Give a context its own rule only if rounding means
something different there.
