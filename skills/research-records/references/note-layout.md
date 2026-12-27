# Layout of a session note

Save as `ai_docs/research/<slug>/sessions/YYYY-MM-DD-<topic>.md`. Keep the headings in this order.
If a section has nothing to say, write `None.` under it, so that the reader
knows it was considered.

```markdown
# <Topic>, YYYY-MM-DD

## Work done
<2 to 5 lines>

## Results and decisions
- <result, with its number and unit>
- Decision: <choice>. Reason: <why>. Source: <full URL, for an outside claim>

## Open points
- Question: <what is not known>
- Risk: <what could go wrong, and what it affects>

## Next steps
1. <verb> <object>, <how to tell that it is finished>

## Files
- `<path from the project's top folder>`: <what it holds>
```

## Example

File: `ai_docs/research/river-gauges/sessions/2030-11-18-river-gauge-cleanup.md`

```markdown
# River gauge cleanup, 2030-11-18

## Work done
Removed faulty readings from the 2029 gauge data and fitted the flood model to
what was left. The run on the northern stations was not started.

## Results and decisions
- The cleanup dropped 214 of 8,760 hourly readings (2.4%).
- Decision: treat gaps under 3 hours as linear. Reason: the gauge maker advises
  it (https://gauges.example/manual/gaps.html) and the fit did not change.

## Open points
- Question: why does station 7 read 4 cm high every March?
- Risk: the model has seen no northern data, so its error there is unknown.

## Next steps
1. Run the flood model on the 5 northern stations and record the error of each.
2. Compare the March readings of station 7 with its service log.

## Files
- `data/gauges-2029-clean.csv`: the readings after cleanup
- `results/flood-fit.md`: the fit and its error table
```

## Check before you save

- Does each unfinished task appear under Next steps?
- Does each path under Files exist?
- Does each outside claim have its full URL beside it?
- Is the note free of secrets and personal data?
