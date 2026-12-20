# Naming

A good name answers 3 questions: the purpose of the thing, its job, and the
way a caller uses it. If a reader needs a comment to understand a name, change the
name.

## Flag these

| Problem | Example | Better |
|---------|---------|--------|
| Type or scope prefix | `strName`, `m_count`, `IUserRepo` | `name`, `count`, `UserRepo` |
| Misleading name | `accountList` that is a map | `accountsById` |
| Names that differ by one letter or a small detail | `getActiveUser` / `getActiveUsers` doing unrelated work | names that state the real difference |
| Filler words that tell 2 things apart in no way | `ProductData` vs `ProductInfo`, `theOrder` | one clear name per concept |
| Numbered series | `a1`, `a2`, `a3` | `source`, `target`, `buffer` |
| Abbreviations that the domain does not use | `genymdhms` | `generationTimestamp` |
| Two words for one idea | `fetch`, `get`, `retrieve` across 3 repositories | pick one word and use it everywhere |

## Recommend these

- Classes and types: nouns or noun phrases (`Invoice`, `RateLimiter`).
- Functions and methods: verbs or verb phrases (`sendInvoice`, `parseHeader`).
- Booleans: a name that reads as a fact (`isExpired`, `hasChildren`,
  `canRetry`).
- Length that grows with scope: a loop index in 3 lines can be `i`. A value
  that lives across a module needs a full descriptive name.
- Words from the business domain before generic technical words:
  `overdueInvoices` says more than `filteredList`.
- Casing that matches the convention of the language and its linter.

## How to report

For each name, give the location, the current name, the proposed name and the
principle (for example "reveals intent" or "one word per concept").
