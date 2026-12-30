# Subdomains & bounded contexts: Meal-kit subscription

## In plain words

We cut the system into two parts, each one place where a word keeps a single meaning.

**Decided:** Two parts: subscriptions (what you want and pay for) and fulfilment (what gets packed).

**Assumed:** 'Week' means the same thing in both parts.

**Riskiest:** A wrong cut is the most expensive mistake here: it is baked into teams, deployables and every contract after it.

```mermaid
flowchart LR
  subscriptions -->|published-language| fulfilment
```

The context subscriptions holds 2 subdomains, subscriptions and billing. The details are in decompose.json.
