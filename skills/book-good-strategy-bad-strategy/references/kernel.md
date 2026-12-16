# Building the kernel

## Step 1: diagnosis

1. Ask the user for 15 to 30 raw problems. Do not filter or rank yet.
2. Cluster the problems by the cause they share. Each cluster is a candidate challenge.
3. Rate each candidate on 2 axes:
   - **Unlock**: how many of the other problems would ease if this one were solved.
   - **Addressability**: can this organization act on it with the people and money it has?
4. Choose 1 challenge. Add a second only when it plainly comes after the first in time.
5. Write the diagnosis as 1 paragraph in plain words. It names a cause or a structure, not a symptom, and it can be proven wrong by evidence.

Name internal causes (a slow sales process, a team that owns nothing, a product that does too much) when the facts point there. Do not soften them.

### Common patterns

When the facts fit one of these, name it and its consequence:

| Pattern | Sign | Consequence |
|---|---|---|
| Weakest link | One stage is far below par and caps the whole chain (a verified capacity limit) | Fix that stage first, gains elsewhere are wasted |
| Industry shift | Costs or rules are moving for everyone | Position for the end state, see `shifts.md` |
| Internal disorder | Overlapping products, drifting prices, unclear owners | Clean up before you reposition, see `shifts.md` |
| Head-on fight | You attack where the rival is strongest | Move to ground where your edge counts |
| Spread too thin | Many efforts, none past the point where results show | Concentrate on fewer fronts |

## Step 2: guiding policy

1. Write between 3 and 5 possible policies. Each one gives:
   - the approach
   - where effort will pile up
   - the asymmetry, meaning the edge this organization has that a random rival lacks
2. Under each, list at least 3 serious options it rules out. Drop any candidate that rules out nothing.
3. Check that each candidate actually attacks the diagnosed obstacle.
4. The user keeps exactly 1.

If the user asks for 2 policies together (for example "sell upmarket to banks and also be the cheapest tool for hobbyists"), explain that holding 2 policies means nothing was chosen. Show what each one excludes, then ask the user to pick one.

## Step 3: coherent actions

1. Derive actions from the policy alone. Do not relabel the existing roadmap.
2. Keep 3 to 5 actions.
3. For each pair of actions, note: helps, hurts or neutral. Settle every "hurts" pair now by changing or dropping an action.
4. Assign every action a single owner, its staff, a budget, a start date and a test that shows it is done.
5. Write a stop list. It names what ends, and the freed people and money go to the actions.
6. Start the first action no later than 14 days from now.

An action with no owner or no resources is a hope. Flag it and ask for the owner, budget and date.

## Step 4: completeness check

The kernel is final only when every line holds:

- [ ] 1 diagnosis paragraph, falsifiable, that a skeptic would accept
- [ ] a single policy that names its asymmetry and excludes 3 or more options
- [ ] between 3 and 5 funded and staffed actions, each one helping the others
- [ ] a stop list that pays for the actions
- [ ] fits on 1 page and can be explained in 5 minutes
- [ ] a set date or a measured threshold that sends the team back to the diagnosis

If any line fails, call the result a draft and say which line.

## Step 5: stress test before commitment

Treat the kernel as a hypothesis.

- Write down the real alternatives, not straw men.
- Criticize the favourite option with the same force you would use on a competitor's plan.
- Imagine objections from 2 or 3 named critics who suit the case, such as a cost-minded CFO, an important customer or the head of product at the strongest rival. The aim is to expose flaws. Never use them to endorse a choice that is already made.
- Ask what else could explain the same facts.
- Keep the kernel and the stop list in writing.

## Kernel template

```
Diagnosis: <1 paragraph>
Guiding policy: <1 to 2 sentences>
  Asymmetry: <the edge>
  Rules out: 1) ... 2) ... 3) ...
Actions:
  A1 <what> | owner | people | budget | start | done when
  A2 ...
  A3 ...
Stop doing: <items and what they free>
Review trigger: <date or metric>
```

## Worked example (invented)

Input: a 9-person company sells booking software to physiotherapy clinics and hair salons. Revenue has been flat for 5 months. Salon trials almost never convert. Physio clinics often recommend the product to other clinics.

- Diagnosis: Growth stalls because the team splits sales and product work across 2 markets. One market (salons) does not buy, and the other (physio) grows through word of mouth that the company never feeds.
- Policy: Become the default booking tool for independent physio clinics and grow through clinic-to-clinic referral. Asymmetry: existing referral pull and features built for treatment plans. Rules out: salon sales, a general-purpose booking product, paid ads to cold audiences.
- Actions:
  - A1: referral program for current clinics. Owner: founder. 1 person, small budget. Starts next week. Done when 20 referrals are logged.
  - A2: physio-only onboarding. Owner: product lead. 2 people, no extra spend. Starts in 2 weeks. Done when setup takes under 30 minutes.
  - A3: case pages from 5 clinics. Owner: marketing. 1 person, no extra spend. Starts in 3 weeks. Done when 5 pages are live.
- Stop doing: salon trials, salon feature requests, generic ad spend. These free 2 people and the ad budget.
- Review trigger: if referred signups are under 10 per month by month 3, reopen the diagnosis.
