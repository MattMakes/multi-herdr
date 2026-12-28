# Result files

Write both files to the operator's results folder, never into the run folder.
That way they survive the deletion of the run. Never overwrite an existing file.

- `<run-id>.jsonl`: one JSON object per line, one line per selected question
- `<run-id>.md`: the summary

A rescore adds `-rescore-<date>` to both names. Do not commit either file unless
the operator asks.

## Record

Shown over several lines for reading. In the file, each record is one line.

```json
{
  "run_id": "20300115-0930-standard-modelname",
  "date": "2030-01-15",
  "mode": "standard",
  "model": "modelname",
  "rescored_on": null,
  "question_id": "q12",
  "status": "scored",
  "complete": true,
  "timed_out": false,
  "citations": 5,
  "validity": 0.75,
  "nonexistent": ["arxiv:2012.99999"],
  "unchecked": ["doi:10.1000/example"],
  "title_agreement": 0.6667,
  "title_mismatches": [
    {
      "id": "arxiv:1512.03385",
      "registered_title": "Deep Residual Learning for Image Recognition",
      "first_author": "He",
      "words": "0/6",
      "lines": ["Smith (2021) predicts protein structures, arXiv:1512.03385"]
    }
  ],
  "no_title": [],
  "recall": 0.5,
  "missed": ["CMS Collaboration 2012"],
  "usage": {"seconds": 840, "input_tokens": 91000, "output_tokens": 7200, "cost": null},
  "agent_version": "1.4.0",
  "source_revision": "abc1234",
  "uncommitted_changes": true,
  "work_area": "<runs>/20300115-0930-standard-modelname/q12",
  "notes": []
}
```

- Use `null` for a score that is `n/a` and for any value that you do not know.
  Never write 0 for an unknown value.
- `status` is `scored` or `not-rescorable`. A `not-rescorable` record has `null`
  scores and a note that its folder is gone.
- `agent_version` comes from the research agent's own output. `source_revision`
  and `uncommitted_changes` come from the operator. If the source had
  uncommitted edits, the revision alone does not identify what ran, so say this
  in the summary.
- Before you save, read the file for credentials. Report lines and notes can
  contain one. Replace it with `[removed]`.

## Summary

Start with the date, mode, model, agent version and source revision. Then add
one table row for each question:

```text
| Question | Complete | Citations | Validity | Titles | Recall | Time | Tokens | Cost |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| q12 | yes | 5 | 75% (3/4) | 67% (2/3) | 50% (1/2) | 14 min | 98k | unknown |
```

Show the fraction beside each percentage. Write `timeout` in the Complete column
for a question that was stopped at the limit.

Below the table, list by question: nonexistent identifiers, title mismatches
with their lines, missed papers, unchecked identifiers, and questions that could
not be rescored. If any cost is unknown, add: "The provider settings have no
prices, so a cost of zero would not mean that the run was free."
