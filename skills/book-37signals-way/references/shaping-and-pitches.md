# Shaping, appetite and pitches

## Answering "how long will it take?"

Give no estimate. Ask back instead: what amount of time does solving this deserve?

Offer exactly 2 appetites:

- Small batch: 1 to 2 weeks, 1 or 2 people.
- Big batch: 1 full 6-week cycle, 2 or 3 people.

Then explain that the appetite is a limit on the solution. With 1 to 2 weeks, the team builds the simplest version that solves the core case. With 6 weeks, it can handle more cases, but it still cuts anything that does not fit.

If the work seems to need 3 or 4 weeks, or 10 weeks, do not invent a new size. It needs more shaping: narrow it until it fits a small batch, or split it until each part fits 1 cycle.

Set the appetite at what the problem is worth. Never set it low to push a team to hurry.

### Example: recurring invoices

User: asks for an estimate to add recurring invoices to a billing app.

Reply shape:

1. Ask what recurring invoices are worth to the business right now.
2. Small batch (1 to 2 weeks): 1 fixed schedule, for example monthly on the same date, copying the last invoice. No edits to future invoices.
3. Big batch (6 weeks): several schedules, an end date, edits to upcoming invoices, and a notice to the customer before each charge.
4. The chosen appetite decides which of those the team builds. The date stays. Scope gives.

## From raw idea to shaped work

Go through these steps in this order:

1. Appetite. Settle what the problem is worth in time.
2. Narrow. Pick 1 concrete situation where a real user hits the problem.
3. Rough solution. Sketch the main elements and how they connect. Use a breadboard or a fat-marker sketch (below).
4. Rabbit holes. List each risk that could make the scope explode. For each, decide how the team avoids it.
5. No-gos. Write down what this version will not do.
6. Pitch. Put all 5 parts into a written pitch.

Shaped work has 3 properties:

- Rough: it leaves design detail to the team.
- Solved: the main approach is already settled.
- Bounded: it says clearly where the work stops.

## The pitch

| Part | Content |
|---|---|
| Problem | A short story of 1 real user and what goes wrong for them. |
| Appetite | Small batch or big batch, and why it is worth that. |
| Solution | The rough elements, as a breadboard or a fat-marker sketch. |
| Rabbit holes | Each scope risk and how the team avoids it. |
| No-gos | Specific things this version does not do. |

Readiness checks:

- While any rabbit hole stays unresolved, the pitch cannot go to the betting table. Tell the user that.
- If the pitch needs more than 3 people, it is too big. Split it into independent pitches that each fit 1 cycle.
- A no-go like "keep it simple" is too vague. Ask for no-gos that a team member can test the current work against, for example "no recurring appointments".

## Breadboards

Write a flow in text only. No layout, no colour, no images.

- Each place (screen, dialog, menu) is a heading.
- Under each place, list the things a user can click or fill in: buttons, fields, links.
- Use an arrow from each control to the place it leads to.

Format:

```
Place name
  - control or field -> Next place
```

When the problem is mostly about visual arrangement, a breadboard does not help. Recommend a fat-marker sketch: thick grey blocks, drawn so crudely that nobody can add detail, with almost no words.

## Example pitch: drag to reschedule

Problem: A receptionist at a clinic gets a call. A patient must move a Thursday 10:00 visit to Friday. Today the receptionist cancels the visit, makes a new one and types the notes again. It takes 2 minutes and the notes often get lost.

Appetite: Big batch, 6 weeks, 1 designer and 2 programmers. Rescheduling happens dozens of times a day in each clinic.

Solution (breadboard):

```
Week calendar
  - drag an appointment to a new slot -> Confirm move
  - click an appointment -> Appointment detail

Confirm move
  - old time and new time shown
  - Move button -> Week calendar (appointment in new slot)
  - Cancel button -> Week calendar (no change)

Appointment detail
  - Reschedule button -> Week calendar (appointment highlighted to drag)
```

Rabbit holes:

- Clash with an occupied slot. Handling: the slot refuses the drop and shows it is taken. No double-booking logic in this version.
- Moving to a different practitioner. Handling: drag works only inside 1 practitioner's column.
- Patient reminders already sent. Handling: the move sends 1 new reminder using the existing reminder feature, with no new message types.

No-gos:

- No repeating appointments.
- No drag between practitioners.
- No undo history beyond the confirm step.
- No mobile drag. Phones keep the current edit form.
