# Assessment areas

Go through all 9 areas. For each, end with a finding, a question, a strength,
"no problem found" or `BLOCKED`. Skip a question only when it cannot apply to this
kind of work, for example baselines in a pure theory paper.

## 1. Novelty

- What exactly is new: the method, the setting, the data or the analysis?
- If the paper says "novel" or "first" and never names the new part, make that a
  finding.

## 2. Experimental soundness

- Does the experiment test the claim, or something near it?
- Could test data have reached training? Look at splits, pretraining corpora,
  duplicates, tuning on the test set and features computed over all data.
- Are results given over several seeds or runs, with a spread? What is the sample
  size?
- Does an ablation separate the contribution of each component?

## 3. Baselines

- Are the strongest recent alternatives included? Name any that is missing.
- Did the baselines get the same tuning budget, data and compute as the proposed
  method?

## 4. Replication

- Could a competent reader repeat the work from the text? Look for data versions,
  splits, hyperparameters, prompts, hardware, compute, seeds and code.
- If you were allowed to read the code, does it agree with the described method?

## 5. Claims against results

- Trace each claim in the abstract and conclusion to a table, figure or proof.
- Compare the strength of the words with the data. "Always", "every", "proves",
  "causes" and "solves" need matching evidence. Check them against each row, not
  only the average.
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

## 8. Earlier work

- Is the closest earlier work cited and described correctly?
- Does each important citation say what the sentence attributes to it? A common
  fault is a correlational study cited as proof of a cause. A reference number
  shows only that a source exists. Open the source before you call the claim
  supported.

## 9. Clarity

- Do terms and symbols keep one meaning from start to end?
- Is anything left from an older draft: a plot of a dropped experiment, a table no
  text uses, a result without a described method?
- Can the reader follow the argument in the given order?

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
