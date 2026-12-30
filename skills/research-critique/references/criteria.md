# Assessment areas

Name the kind of work first. It decides what an area means:

| Kind | Read the areas like this |
|---|---|
| Empirical paper | As written |
| Theory paper | Areas 2, 3 and 7 ask about assumptions, proofs and the closest known bound |
| Technical report | As written. The novelty in area 1 can be small, because a report need not be new |
| Literature review | Areas 2 to 4 ask about the search, the selection, the studies left out, and if another person can repeat it |
| Proposal | There are no results. Areas 2 to 5 ask if the plan can answer the question with its time and means |
| Thesis or chapter | As written. Ask also what the chapter adds to the thesis |
| Short conference text | A missing detail is a question before it is a finding |

Go through all 11 areas. For each, end with a finding, a question, a strength,
"no problem found", "does not apply" with the reason, or `BLOCKED`. An area that
does not apply never counts against the work.

## 1. Problem and novelty

- Is the question narrow enough that a result could answer it? Does the work
  state its scope and what it assumes?
- Who gains from an answer, and does the work show it?
- Does the contribution answer the question that the introduction asks, or a
  different one?
- What exactly is new: the method, the setting, the data or the analysis?
- If the paper says "novel" or "first" and never names the new part, make that a
  finding.

## 2. Experimental soundness

- Does the experiment test the claim, or something near it?
- Is there a reason for each design choice that can change the result, such as
  the sample, the setting or a threshold?
- Could test data have reached training? Look at splits, pretraining corpora,
  duplicates, tuning on the test set and features computed over all data.
- Are results given over several seeds or runs, with a spread? What is the sample
  size?
- Does an ablation separate the contribution of each component?

## 3. Baselines

- Are the strongest recent alternatives included? Name any that is missing.
- Did the baselines get the same tuning budget, data and compute as the proposed
  method?

## 4. Data and replication

- Does the text say how the data were chosen and prepared, how much is missing
  and what was done about it, and which bias the choice can bring?
- Could a competent reader repeat the work from the text? Look for data versions,
  splits, hyperparameters, prompts, hardware, compute, seeds and code.
- If you were allowed to read the code, does it agree with the described method?

## 5. Claims against results

- Trace each claim in the abstract and conclusion to a table, figure or proof.
- Compare the strength of the words with the data. "Always", "every", "proves",
  "causes" and "solves" need matching evidence. Check them against each row, not
  only the average.
- Does the work show the results that found no effect or went against it? Look for
  a planned test, a metric or a dataset that the results never mention.
- When the text says that something was "verified", "validated" or "confirmed" and
  gives no procedure, write a finding that requests the procedure and its result.
- When numbers look unusually clean (identical spreads, round gains, no failures),
  request the raw data or the computation in neutral words. Do not suggest intent.

## 6. Figures and tables

- Do axes, units, scales and captions let the reader see the effect correctly?
- Do numbers agree between the text, the tables and the figures? Recompute simple
  differences, averages and percentages.

## 7. Metrics

- Does the metric measure the goal that the paper states?
- Is a gain on it large enough to matter, given the spread?

## 8. Earlier work and citations

- Is the closest earlier work cited and described correctly?
- Does the text connect the earlier studies and compare them, or only list them 1
  after the other?
- Is each gap that the authors name a real one? Search for a study that fills it,
  when the plan permits the search.
- Do the citations cover the founding work and the recent work of the field?
- Does a claim cite the study that found it, and not a later text that repeats
  it? Can the reader see which citations are reviews and which are preprints?
- Are the authors, title, year and link of each important citation correct?
- Does each important citation say what the sentence attributes to it? A common
  fault is a correlational study cited as proof of a cause. A reference number
  shows only that a source exists. Open the source before you call the claim
  supported.

## 9. Clarity

- Do terms and symbols keep one meaning from start to end?
- Is anything left from an older draft: a plot of a dropped experiment, a table no
  text uses, a result without a described method?
- Can the reader follow the argument in the given order?

## 10. Limits and validity

- Are the stated limits specific, and do they say what they do to the result?
- Test 4 risks. Internal: could something else cause the effect? External: does it
  hold for other people, data or settings? Construct: does the measure stand for
  the concept? Conclusion: do the statistics support the statement?
- Does the text keep speculation apart from what it shows?

## 11. Ethics and interests

- Did the work need consent, an ethics review or a licence for its data, and does
  it say so?
- Who paid for the work, and which conflicts of interest are stated? Write "not
  stated" when the text is silent. A sponsor with an interest is a reason to look
  harder, and no fault by itself.

# Choosing the level

Ask what remains if the fault is real:

1. A main claim no longer stands: Critical.
2. The claim may stand, but the authors must do substantial work to show it, or a
   reader could be misled: Important.
3. The claim stands and the text needs a correction: Minor.

Judge the effect and not the type of fault. An overstated sentence is Critical if
it is the main claim and a table contradicts it, and Important if it is a secondary
claim that needs a new argument. A symbol clash is usually Minor, but it is higher
if a proof fails because of it.

# Weight as evidence

| Weight | Use it when |
|---|---|
| Can support a claim alone | You read the full text, and no Critical or Important finding is open |
| Needs support from another study | An Important finding is open, you read only a part, or a party with an interest in the result paid for it or wrote it |
| Do not use | The work is retracted, or a Critical finding touches the claim |

Give the reason. Weigh the claim that a reader wants to use, not only the whole
work. Look for a retraction in Crossref or OpenAlex when the plan permits the
service. If not, write "retraction not checked". "Alone" describes the quality of the
study: 1 study is still 1 origin.
