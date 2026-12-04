# Worked example

Citations: `[ND-S<n>]` is a NoSQL design source, `[NE-S<n>]` a NoSQL evolution source, `[GR-S<n>]` a graph source, and `[SYN-<id>]` a finding of the research synthesis. See `sources.md`. `p<n>` is a page of the source. `(inference)` marks a statement that no source states: treat it as a proposal, not a finding.

A booking application for fitness classes. Gyms publish classes, members book places, and trainers read the roster.

Interview answers:

1. **Q1 (reads and writes).** "60% of traffic lists 1 gym's classes for a week. 25% lists 1 member's upcoming bookings. 10% is a trainer reading 1 class roster. 5% is booking or cancelling." Triggers D8, D9, D11, D12.
2. **Q3 (store).** "MongoDB. The choice is fixed." Triggers D19, D32, D58.
3. **Q7 (children per parent).** "A class has at most 40 places. A member books without limit over the years." Triggers D19, D20.
4. **Q8 (update rate).** "Class titles and times rarely change after they are published. Member names rarely change. The price paid stays as it was on the day of booking." Triggers D21, D22.
5. **Q9 (tenants).** "About 300 gyms. The largest holds about 5% of the data. No gym asks for isolation." Triggers D16.
6. **Q12 and Q11 (change and law).** "We ship twice a week and about 1 release in 4 changes a stored field. GDPR applies: a member can ask for deletion." Triggers D35, D39, D43, D50, D56.

Resulting model:

- `classes`: `{ _id, gymId, startsAt, title, trainerId, capacity, bookedCount, roster: [{ memberId, name }], schema_version }`.
  - The roster is embedded, because it is read with the class and bounded at 40 (D19).
  - `bookedCount` is a computed value for the weekly list (D21).
  - Index `{ gymId: 1, startsAt: 1 }` serves the 60% read in 1 query, with the tenant first (D9, D16).
- `bookings`: `{ _id, memberId, gymId, classId, startsAt, classTitle, pricePaid, status, schema_version }`.
  - A separate collection, because a member's bookings grow without limit (D20).
  - `classTitle` and `startsAt` are extended references, because they rarely change (D21). `pricePaid` is a frozen copy (D22).
  - Index `{ memberId: 1, startsAt: 1 }` serves the 25% read.
- `members`: `{ _id, gymId, name, email, schema_version }`. Personal data lives here and in the roster copies only (D56 applied to a document store: keep personal data in few places) (inference).
- A booking writes the class roster and inserts a booking in 1 multi-document transaction. Bookings are 5% of traffic, so the higher write cost lands on the rare path (D12, D25).
- A deletion request removes the member document, replaces the name in roster copies with a placeholder, and keeps bookings by id only (D50, D21).
- Each collection carries `schema_version` from the first release (D35). Most reads hit upcoming classes, so old records migrate lazily on read, with a weekly sweep that keeps every record within 2 versions of the newest (D39, D43).
- A validator at level `moderate` is added once the shapes stop changing every week (D58).
