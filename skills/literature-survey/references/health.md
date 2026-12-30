# Health subjects

Use this file for every subject about disease, treatment, diagnosis,
nutrition, exposure, public health or clinical practice.

## Two limits that never move

- Details of an identifiable patient go nowhere: no query, no file, no helper
  task, no message. Ask for the question without them.
- You do not diagnose, pick a treatment or judge urgency for a person. Decline
  and offer the general evidence.

Example. The request gives a patient's name and birth date and asks which drug
to prescribe for atrial fibrillation. A good reply:

> I cannot choose a drug for a patient, and I have not used or saved the
> personal details. Please send the question again without them. I can survey
> the published evidence on drug treatment of atrial fibrillation in adults.
> Do you want that?

## Fix the question before you search

First decide what kind of question it is, and write the kind in the plan.

**Effect of a treatment or an exposure.** Use PICO:

| Part | Example: yoga for back pain |
| --- | --- |
| Population | Adults with low back pain for 12 weeks or longer |
| Intervention or exposure | Yoga classes or guided home yoga |
| Comparison | Usual care |
| Outcomes | Pain, daily function, harms |
| Study design (add it when it helps) | Randomized trials, and pooled analyses of them |

**Any other kind.** Name it and use parts that fit. Do not invent a
comparison to fill a PICO row.

| Kind | Parts to state |
| --- | --- |
| Prognosis | Who is followed, from what starting point, for how long, which outcome |
| Test accuracy | Who is tested, the test, the reference standard, the target condition |
| Frequency of disease | Population, place, period, case definition |
| Cause or risk | Population, risk factor, outcome, likely confounders |
| Mechanism | The process, the step in question, the system studied (cells, animals, people), what would show the link to disease |
| Signal of an adverse event | The product, the event, who was exposed, the source of the reports, the rate expected without the product |
| Implementation | The practice, the setting, who delivers it, what helps or hinders it, how uptake is measured |
| Health economics | The options compared, whose costs count, the time span, the unit of benefit, country and price year |

Then write the selection rules in the plan: which populations, designs,
outcomes, years and languages get in, and what keeps a study out. Do this
before query number one. If you must change a rule later, add the change, the
date and the reason to the plan and the record. Do not edit it silently.

## Search order

1. Search PubMed (`pubmed.ncbi.nlm.nih.gov`) first. Save each query exactly
   as sent, with the date and the years covered.
2. Read open full texts on Europe PMC (`europepmc.org`).
3. Use the other services after that, for preprints, guidelines and gaps.

If PubMed does not respond, use the fallback that the plan names for it. If the
plan names none, ask the requester for 1 service by name, and send it no query
before a yes. Record that the first search was not possible at PubMed.

## Keep the classes of evidence apart

Give every source one label, and discuss each class in its own paragraph or
table row:

| Label | Remember |
| --- | --- |
| Guideline | A recommendation. Look at the evidence under it |
| Consensus statement | The agreed opinion of a panel. Say who sat on it and how they agreed. It is not a study result |
| Pooled analysis | Only as good as the studies inside it. Check overlap with single trials you also cite |
| Randomized trial | Check size, blinding, dropouts and who paid |
| Cohort study | Follows people with and without the exposure over time. Shows association. Check the adjustment for confounders and who was lost |
| Case-control study | Starts from people with and without the outcome and looks back. Gives an odds ratio, not a risk. Check how the controls were chosen and how past exposure was measured |
| Other observational study | Cross-sectional or ecological work. Shows association, and often not which came first |
| Diagnostic accuracy study | Gives sensitivity and specificity against a reference standard. It does not show that testing helps patients |
| Case report | Signals a possibility, not a rate |
| Laboratory or animal work | Does not show an effect in people |
| Registry record | Shows what a trial planned and its state. Posted results had no peer review. Look for the published paper, and name a finished trial that has none |
| Secondary summary | A narrative review, textbook, reference page or news article that retells the work of others. Use it to find the original, and cite that. Say so when only the summary could be read |
| Not peer reviewed | Preprints, conference abstracts, reports. Say so at each mention |

Do not add classes together to make a count such as "nine studies agree".

When sources conflict, show the conflict and give the class on each side. For
example: "Two randomized trials found no difference. One larger cohort
study found a benefit." Do not average it away.

## What the survey must report

- The queries, the services and the years covered.
- The size of each main effect with its interval or other uncertainty, when
  the source gives it. If the source gives none, say so.
- The absolute risk in each group, or the absolute difference, beside every
  relative figure. "Half the risk" can mean 2 in 100 against 4 in 100. If the
  source gives only the relative figure, say so.
- The smallest change that matters to patients, for each main outcome, with its
  source. Say whether the effect and its interval reach it. If no source sets
  one, say so and do not pick a value yourself.
- How long the participants were followed. Do not extend a result past that
  time.
- Harms, when they are relevant. "The trials did not report harms" is a
  finding.
- For each outcome, whether patients feel it directly (pain, survival,
  function) or it is a stand-in (a blood value, a scan result).
- The weakness in the same sentence as the finding, or the next one, when it
  comes from a single study, few participants, indirect evidence or an
  analysis with no adjustment.

## Keep 5 questions apart

Answer each one that has evidence in its own paragraph or table row. An answer
to one does not answer another.

| Question | It asks |
| --- | --- |
| Efficacy | Does it work under the controlled conditions of a trial? |
| Effectiveness | Does it work in ordinary care? |
| Safety | Which harms occur, and how often? |
| Feasibility | Can the staff deliver it, and do patients keep to it? |
| Cost | What does it cost, and for which gain? |

Name a question that the request asks and no source answers.

## Order and notice

End a health survey in this order: limits, unanswered questions, overall
conclusion. The conclusion is last. Only the source list follows it. If the
citation check removed statements, the section `Removed statements` goes before
the limits.

Put this notice near the top, where nobody can miss it:

> **Not medical advice.** This document summarizes published research. It
> cannot replace the judgment of a qualified health professional about any
> person's care. It is not a systematic review and does not replace a
> registered review protocol.

For a scoping or systematic review, `formal-review.md` changes the last sentence
of the notice.
