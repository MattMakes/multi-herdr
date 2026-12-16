# Packaging: features, tiers, free tier, pricing page

The percentages, ratios and conversion rates in this file are unsourced
rules of thumb. Treat them as starting points, not as measured benchmarks.

## Segments first

Sort customers by their needs and their willingness to pay, not by company
size or industry alone. Write a segment table with columns: segment, core need,
must-have features, WTP range, size. Keep to about 4 segments at most. If
there are more, advise a merge.

## Label every feature per segment

Use this rubric, one segment at a time:

| Label | Rule |
| --- | --- |
| Purchase driver | In the top 5 buying reasons for 40% or more of the segment, and it adds WTP |
| Value reducer | 20% or more of the segment objects to paying for it |
| Minor extra | Everything else |

A feature can meet both the driver and the reducer rule. If 2 groups
inside the segment differ in needs, split the segment. Otherwise mark it
mixed and test packaging before you give it 1 label.

Then place each value reducer:

- as an optional add-on, or
- in a tier whose segment does value it, or
- dropped from the product entirely.

Output a feature matrix: rows are features, columns are segments, each
cell holds the label, and a last column holds the tier or add-on.

Example: a feature ranked top 5 by 55% with extra WTP is a driver. A
feature almost nobody ranks is a minor extra. A compulsory paid service
that 30% object to is a value reducer. Make it an optional add-on.

## Tier design

- Default to 3 tiers. Never more than 4. More than 4 proposed: merge.
- Build the centre tier before the others. It serves the core segment.
- The premium tier costs roughly double to four times the centre price.
  It earns that with extra drivers the high-value segment truly wants.
- The entry tier gets a small, capped sample of the headline driver.
- Separate tiers by drivers first. Use quantity limits only as the second
  fence.
- Each price step must be explainable in 1 sentence. If it is not, the
  fence is wrong.
- Plan for a mix near 70% middle, 20% top, 10% entry. A large departure
  from that mix is a signal to investigate, not a target to force.
- No tier drops security, privacy or the means to export data.

## Free tier

A free tier is customer acquisition spend. It needs a conversion target.

- The headline driver is paid only. Free users do not get it.
- Keep sharing and collaboration free when they bring in new users.
- Set the free limit a little under the level where engaged users settle.
- About 2% to 5% paid conversion is healthy for a self-serve product.
  Under about 1% can come from weak activation, a weak paid offer or a
  loose limit. Compare similar cohorts to find the cause before you tighten
  a limit.

Example: a free tier with unlimited capacity and sharing, a paid tier
that only adds cosmetic extras, conversion near 0.6%, engaged users at 5
to 8 units. The paid offer is one likely cause and the missing limit is
another. Keep sharing free. Test paid capacity above a free cap just under
the engaged range, for example 4 units, on a comparable cohort.

## Tier names and the pricing page

- Names tell a buyer which tier fits them, for example by headcount or
  company stage.
- The page has 3 columns, or 4 at most, and highlights 1 of them.
- The premium column is never hidden. It acts as the anchor.
- Each column leads with its drivers.
- The price metric sits next to every price, for example "per seat per
  month".
- Monthly and annual labels are honest about what is billed.
- An FAQ answers every question about limits.
- A badge or decoy is allowed only when its claim is true.
