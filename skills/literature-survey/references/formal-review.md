# Scoping and systematic reviews

Use this file when the request names a scoping review, a systematic review or a
meta-analysis, or wants a review that another person can repeat. It adds to the
steps of `SKILL.md` and to `health.md`. Every other survey is narrative and
needs nothing from here.

**In `wf-research`:** the protocol of part 2 is a section of `plan.md`, so the
approval of the plan covers it. With 2 or more researchers, the plan names 1
that does parts 4 and 5 for the records of all of them. That researcher starts
when the other evidence files exist. It writes `screening.md`, and puts the
criteria, the flow table and the extraction table in its own `evidence-<n>.md`. `research-writer` takes them
into the draft as part 8 says.

## 1. Choose the type

| Type | It promises |
| --- | --- |
| `narrative` | An overview for orientation. The usual path |
| `scoping` | A map of concepts, methods and gaps, with a search that can be repeated |
| `systematic` | A protocol fixed before the search, a search that can be repeated, and a reason for each study left out |
| `meta-analysis` | A systematic review that also pools the effects as numbers |

- The request does not name the type, but wants a review that can be repeated:
  take `scoping` to explore, and `systematic` for a publication or a clinical
  claim. Write the choice and the reason in the plan.
- **No pooling.** This skill does not pool effects. For a meta-analysis, stop at
  `systematic`, and tell the requester that a person with statistical tools must
  do the pooling.
- **1 screener.** A strict systematic review has 2 people who screen
  independently. Write "screened by 1 agent" in the report. If the request needs
  2, propose a second screener as a helper, and report on how many records the 2
  agreed.
- **The word "systematic".** Use it for your own review only when the protocol was
  saved before the search and a reader can repeat the search from the report. If
  the work becomes smaller than the protocol, change the type in the report to
  `scoping` or `narrative`.

## 2. Write the protocol

Add this section to the plan before the first search:

```markdown
## Protocol
Saved: <YYYY-MM-DD HH:MM>   Type: <scoping | systematic>
- Question: <the 4 parts of PICO, or system, method, baseline and metric. "none" for a part it does not have>
- Databases: <names>
- Dates: <from> to <to>
- Languages: <...>
- Publication types: <...>
- Let in: I1 <rule>, I2 <rule>
- Keep out: X1 <rule>, X2 <rule>
- Search strings: <database>: `<exact string>`, filters <...>

### Changes
| Date | Change | Reason | Records screened again |
| --- | --- | --- | --- |
```

- Number the rules. The first `X` rule that a record fails is its reason, so that
  a second person gives the same reason.
- Usual rules: wrong population or system, wrong intervention or method, wrong
  comparator or baseline, wrong outcome or metric, no primary research, wrong
  language, outside the dates, no full text.
- After a change of a rule, screen the earlier records again under the new rule.
  Never change a rule without a row in `### Changes`.

## 3. Search and keep the records

1. Log each search as `templates.md` shows, also a search with 0 results.
2. Save every record that you take from a search in `screening.md`, not only the
   good ones:

   ```markdown
   | Id | DOI, PMID or other id | Title | First author | Year | Search | Stage | Reason or "in" | Study |
   | --- | --- | --- | --- | --- | --- | --- | --- | --- |
   ```

   `Search` is the row number in the search log. `Study` links the records that
   belong to 1 study.
3. Take all pages of a result. In `scholarly-search`, `page=` gives the next page
   of an OpenAlex search and `offset=` of a PubMed search. If the total is too
   large to screen, make the string narrower and log it as a new search. A
   scoping review may stop after the first records. State the number and the order.

The total of an index changes with time. The saved ids show what you screened.

## 4. Remove duplicates

1. Match by DOI, then by PMID or arXiv id, then by exact title, then by title
   without case and punctuation together with first author and year.
2. Records with different DOIs can be 1 work. Compare title, first author and
   year for these too. A preprint and its published version become 1 row: keep
   the published version, and add the id of the preprint to it.
3. Papers that report the same data are 1 study. Keep each paper, and give all of
   them the same `Study`.
4. Count the rows that you removed.

## 5. Screen

1. Screen by title, then by abstract, then by full text. In doubt, keep the
   record for the next stage.
2. Give each excluded record 1 stage and 1 reason. "Duplicate" is not a reason,
   because part 4 counts it.
3. Follow the references and the later citations of the included papers 1 time,
   as step 4 of `SKILL.md` says. Log it as a search of its own. Send the new
   records through part 4 and this part.
4. Look up each included paper in Crossref or OpenAlex for a retraction. A
   retracted paper supports no claim, and the report names it.

Fill the flow table. Each line follows from the lines above it, so the numbers
must add up:

| Flow | Count |
| --- | --- |
| Records found, 1 line for each database and 1 for the round through citations | |
| Duplicates and earlier versions removed | |
| Screened by title | found minus removed |
| Excluded by title, 1 line for each reason | |
| Screened by abstract | |
| Excluded by abstract, 1 line for each reason | |
| Screened by full text | |
| Excluded by full text, 1 line for each reason | |
| Papers included | |
| Studies included | papers, with linked papers counted 1 time |

## 6. Extract

Fill 1 table with 1 row for each included study:

| Study | Design | Population or data | Method | Comparator | Outcome | Key finding | Limitations | Quality |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |

- For a technical paper, add dataset, benchmark, metric, baseline, and what is
  missing to reproduce it.
- `Quality` is `high`, `medium` or `low` with the reason, by the trust scale of
  `source-matrix` (`horch skills read source-matrix references/templates.md`).
- Write "not reported" for a value that the paper does not give.
- The number of rows equals the studies in the flow table.

## 7. Write by theme

Group the studies by theme, never 1 paragraph for each paper. Go through the
table 1 time for each of these: strongest evidence, conflicts, weak methods, limits
of the populations or data, age and replication, practical effect, open
questions. Show null and negative results. If all studies agree, say where you
looked for a conflict.

## 8. Report

Use the survey layout of `templates.md`, with these additions:

- **Below the title:** type, dates of the search, databases, and "screened by 1
  agent" or the agreement of 2 screeners.
- **Scope and method:** the 4 parts of the question, the protocol with its
  changes, the rules that let a study in or kept it out, the flow table, and the
  search log.
- **Settled findings:** the extraction table comes first.
- **Limits:** the type that the request wanted, if you did not reach it.
- **Health subject:** replace the last sentence of the notice in `health.md` with
  "1 agent screened the studies, and the protocol is not registered." Correct
  each half that is not true.

Name `screening.md` in the provenance record. It holds the ids of the included
and the excluded records, so that a second run can be compared with this one.
