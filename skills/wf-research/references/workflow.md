<!-- horch-workflow: 1 -->

# Workflow: wf-research

`{slug}` is the name of the research folder. The orchestrator replaces it in
each planned file before the first ticket starts.

## Intake

1. What is the question, and which decision will the answer support? [gates: all]
2. What are the limits: years, region, field, types of source, and what is out of scope? [gates: 01, 02, 03]
3. Which slug names the research folder, and must the files stay out of the remote repository? [gates: all]
4. Which indexes and services may the research query, and is there a budget for a paid one? [gates: 01, 02, 03, 05, 06]
5. Which papers, files or earlier research must the work use? [gates: 01, 02, 04]
6. Must a published result be compared with its code, reproduced or improved, and on which machine? [gates: 04, 05, 06]
7. Who reads the report, and how long and in which form must it be? [gates: 07, 11]

## Phases

| Id | Title | Category | Persona | Skills | Artifact | Edits | Check | Blocked by | Gate | Add when |
|---|---|---|---|---|---|---|---|---|---|---|
| 01 | Scope the research question and write the plan | general | `evidence-researcher`, `opus` | `research-ground-rules`, `evidence-investigation`, `research-records` | `ai_docs/research/{slug}/plan.md` | artifact | `f=ai_docs/research/{slug}/plan.md; g="$(git rev-parse --git-common-dir)/../$f"; grep -qs '^## Question' $f "$g" && grep -qs '^## Permitted services' $f "$g"` | | | always |
| 02 | Gather evidence, part 1 | general | `evidence-researcher`, `opus` | `evidence-investigation`, `scholarly-search`, `web-evidence-search` | `ai_docs/research/{slug}/evidence-1.md` | artifact | `f=ai_docs/research/{slug}/evidence-1.md; test -s $f -o -s "$(git rev-parse --git-common-dir)/../$f"` | 01 | operator: Do you approve ai_docs/research/{slug}/plan.md, with its permitted services, its number of researchers, and the place, time and cost of each experiment? | always |
| 03 | Gather evidence, part 2 | general | `evidence-researcher`, `opus` | `evidence-investigation`, `scholarly-search`, `web-evidence-search` | `ai_docs/research/{slug}/evidence-2.md` | artifact | `f=ai_docs/research/{slug}/evidence-2.md; test -s $f -o -s "$(git rev-parse --git-common-dir)/../$f"` | 01 | operator: Do you approve ai_docs/research/{slug}/plan.md, with its permitted services, its number of researchers, and the place, time and cost of each experiment? | the question is broad and the plan names 2 or more researchers |
| 04 | Compare the paper with its code | general | `citation-verifier`, `opus` | `paper-code-check` | `ai_docs/research/{slug}/paper-code.md` | artifact | `f=ai_docs/research/{slug}/paper-code.md; test -s $f -o -s "$(git rev-parse --git-common-dir)/../$f"` | 01 | operator: Do you approve ai_docs/research/{slug}/plan.md, with its permitted services, its number of researchers, and the place, time and cost of each experiment? | the answer depends on a paper that has released code |
| 05 | Reproduce a published result | general | `experiment-runner`, `opus` | `experiment-reproduction`, `isolated-experiment-runs` | `ai_docs/research/{slug}/reproduction.md` | artifact | `f=ai_docs/research/{slug}/reproduction.md; test -s $f -o -s "$(git rev-parse --git-common-dir)/../$f"` | 01 | operator: Do you approve ai_docs/research/{slug}/plan.md, with its permitted services, its number of researchers, and the place, time and cost of each experiment? | the answer depends on a published result that must be tested |
| 06 | Run the experiment loop | general | `experiment-runner`, `opus` | `metric-search-loop`, `training-recipe-finder`, `isolated-experiment-runs` | `ai_docs/research/{slug}/experiment.md` | artifact | `f=ai_docs/research/{slug}/experiment.md; test -s $f -o -s "$(git rev-parse --git-common-dir)/../$f"` | 01 | operator: Do you approve ai_docs/research/{slug}/plan.md, with its permitted services, its number of researchers, and the place, time and cost of each experiment? | the question asks for a better measured score |
| 07 | Synthesize the evidence and write the draft | general | `research-writer`, `opus` | `research-manuscript` | `ai_docs/research/{slug}/draft.md` | artifact | `f=ai_docs/research/{slug}/draft.md; test -s $f -o -s "$(git rev-parse --git-common-dir)/../$f"` | 02, 03, 04, 05, 06 | | always |
| 08 | Verify each claim and citation | general | `citation-verifier`, `opus` | `claim-source-check` | `ai_docs/research/{slug}/cited.md`, `ai_docs/research/{slug}/claims.md` | artifact | `d=ai_docs/research/{slug}; g="$(git rev-parse --git-common-dir)/../$d"; test -s $d/claims.md -o -s "$g/claims.md" && grep -qs '^## Sources' $d/cited.md "$g/cited.md"` | 07 | | always |
| 09 | Peer review of the cited draft | general | `research-reviewer`, `opus` | `research-critique` | `ai_docs/research/{slug}/review-plan.md`, `ai_docs/research/{slug}/review-evidence.md`, `ai_docs/research/{slug}/review.md` | artifact | `f=ai_docs/research/{slug}/review.md; test -s $f -o -s "$(git rev-parse --git-common-dir)/../$f"` | 08 | | always |
| 10 | Fix the findings | general | `research-writer`, `opus` | `research-manuscript` | `ai_docs/research/{slug}/revised.md`, `ai_docs/research/{slug}/fixes.md` | artifact | `d=ai_docs/research/{slug}; g="$(git rev-parse --git-common-dir)/../$d"; test -s $d/revised.md -o -s "$g/revised.md" && test -s $d/fixes.md -o -s "$g/fixes.md"` | 09 | | always |
| 11 | Check the fixes and deliver the report with its provenance record | general | `citation-verifier`, `opus` | `claim-source-check`, `research-ground-rules` | `ai_docs/research/{slug}/report.md`, `ai_docs/research/{slug}/provenance.md` | artifact | `d=ai_docs/research/{slug}; g="$(git rev-parse --git-common-dir)/../$d"; grep -qs '^## Sources' $d/report.md "$g/report.md" && grep -qs '^## Sources used' $d/provenance.md "$g/provenance.md" && grep -qs '^## Sources rejected' $d/provenance.md "$g/provenance.md" && grep -qs '^## Checks' $d/provenance.md "$g/provenance.md"` | 10 | | always |

## Phase briefs

### 01: Scope the research question and write the plan
- Purpose: Turn the request into subquestions that evidence can settle, and write the plan that the operator approves.
- Rule: Use the plan layout of `research-ground-rules`. Look in `ai_docs/research/` for earlier work first. Name the evidence that would settle each subquestion, the method (survey, comparison, digest, web search), the researcher, the outline of the report, every index and service with its fallback, and each experiment with its place, time limit and cost limit. Give the number of researchers, 1 for a narrow question and 2 or more for a broad one, with subquestions that do not overlap. Gather no evidence in this phase.
- Done when: `ai_docs/research/{slug}/plan.md` holds the question, the subquestions, the permitted services, the outline, the tasks and the delivery checks, and your DONE line names the number of researchers and the optional phases that the plan needs.

### 02: Gather evidence, part 1
- Purpose: Answer the subquestions that the plan gives to researcher 1.
- Rule: Write each finding to the evidence file as soon as you have its source, and before you open the next source. Load `literature-survey` for a survey of scholarly work, `source-matrix` for a comparison, `paper-reading` for a paper, `document-reading` for a file and `model-hub-lookup` for a model or a dataset, when the plan names that method. Query only the permitted services. Do not write a report.
- Done when: `ai_docs/research/{slug}/evidence-1.md` has, for each of your subquestions, the findings with source id, title, date, link, status label and the exact passage or number, then the sources rejected with the reason, the queries, and what you could not find.

### 03: Gather evidence, part 2
- Purpose: Answer the subquestions that the plan gives to researcher 2, at the same time as part 1.
- Rule: Follow the rule of part 1 for your own subquestions and your own evidence file. Do not repeat the subquestions of another researcher. Tell the orchestrator when you find a source that another part needs.
- Done when: `ai_docs/research/{slug}/evidence-2.md` has, for each of your subquestions, the findings with source id, title, date, link, status label and the exact passage or number, then the sources rejected with the reason, the queries, and what you could not find.

### 04: Compare the paper with its code
- Purpose: Find where the released code agrees with the paper, differs from it, or is missing.
- Rule: Read the code and do not run it. Give the exact location in the paper and in the code for each result.
- Done when: `ai_docs/research/{slug}/paper-code.md` has 1 row for each claim that the plan names, with its result, both locations and the material that you could not read.

### 05: Reproduce a published result
- Purpose: Find out if the published result that the plan names holds.
- Rule: Use the place, time limit and cost limit that the plan names. Fix the pass criteria before the first run and do not change them later. A result that fails is a result to report. Keep the scripts and the unedited output in `ai_docs/research/{slug}/experiments/`.
- Done when: `ai_docs/research/{slug}/reproduction.md` gives a verdict for each claim with its criteria, the raw output that supports it, the differences from the published setup, and the state of each paid resource.

### 06: Run the experiment loop
- Purpose: Improve the measured score that the plan names, through a limited number of logged trials.
- Rule: Use the place, time limit, cost limit and scoring method that the plan names. Log every trial, also a failed one, and undo each change that does not help. Load `training-recipe-finder` only when the plan needs a training setup.
- Done when: `ai_docs/research/{slug}/experiment.md` gives the first and the best score, the variation between repeated runs, the cause of the stop, and the path of the trial log.

### 07: Synthesize the evidence and write the draft
- Purpose: Join the evidence files into 1 draft that answers the question of the plan.
- Rule: Use only the evidence files and the results of phases 04 to 06. Follow the outline of the plan. Put the source id after each claim. Show conflicts and holes. Add no source, and do not do the citation pass: phase 08 does it.
- Done when: `ai_docs/research/{slug}/draft.md` answers each subquestion or says that the evidence does not settle it, and each factual claim has a source id from an evidence file.

### 08: Verify each claim and citation
- Purpose: Open the source of each claim, and give the draft numbered citations.
- Rule: Accept a source only when it contains the claim itself. Soften or remove a claim that no source supports, and record it. Do not edit `draft.md`. Mark a check that you could not do as blocked.
- Done when: `ai_docs/research/{slug}/cited.md` is the full draft with a `## Sources` list, and `ai_docs/research/{slug}/claims.md` has 1 row for each claim and for each link with its result.

### 09: Peer review of the cited draft
- Purpose: Judge method, evidence and conclusions of `cited.md` as a critical reader would.
- Rule: Record the evidence before you judge. Grade each finding Critical, Important or Minor, with its location and a repair. Do not edit the draft. Read to the end, also after a Critical finding.
- Done when: `ai_docs/research/{slug}/review.md` lists each finding with its level, location and repair, and the blocked checks.

### 10: Fix the findings
- Purpose: Answer each finding of the review in a new version of the draft.
- Rule: Start from `cited.md` and keep its numbered citations. Fix each Critical finding or remove the claim. Fix each Important finding or list it under open questions. Add no claim that the evidence files do not hold: name the missing evidence in `fixes.md` instead.
- Done when: `ai_docs/research/{slug}/revised.md` is the full text, and `ai_docs/research/{slug}/fixes.md` has 1 row for each finding with what changed, or why nothing changed.

### 11: Check the fixes and deliver the report with its provenance record
- Purpose: Confirm the fixes, then write the report and the record of how it was made.
- Rule: Compare each row of `fixes.md` with the text of `revised.md`. Check again each claim and citation that changed. Deliver no open Critical finding. Count the sources from the evidence files and `claims.md`, not from memory. List failed and blocked checks too.
- Done when: `ai_docs/research/{slug}/report.md` holds the checked text, `ai_docs/research/{slug}/provenance.md` lists the sources used, the sources rejected and the checks that ran, and every file that the plan promised exists.
