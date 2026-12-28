- New workflow `wf-research`: `horch workflow plan wf-research` turns a research
  question into tickets for a plan that you approve, parallel evidence, a draft,
  a claim and citation check, a peer review, the fixes, and a report with a
  provenance record. The comparison of a paper with its code, the reproduction
  of a result and the experiment loop are optional phases. The orchestrator
  saves your request and the intake answers in
  `ai_docs/research/<slug>/request.md` before the first phase starts.
- New teammate `evidence-researcher` answers research questions from papers and
  the web. It carries the new skills `evidence-investigation`,
  `literature-survey`, `long-text-digest`, `plain-explanation`,
  `research-ground-rules` and `source-matrix`.
- New teammate `citation-verifier` checks the claims and citations of a research
  draft, and a paper against its code. It carries the new skills
  `claim-source-check` and `paper-code-check`.
- New teammate `research-writer` writes papers and reports from verified
  evidence. It carries the new skills `research-manuscript`,
  `document-preview`, `research-records` and `session-lookup`.
- New teammate `research-reviewer` peer-reviews a paper or a research report and
  never edits it. It carries the new skill `research-critique`, and can load the
  new skill `research-quality-evals`, which holds 12 questions and the scoring
  rules to measure the citations of a research agent.
- New teammate `experiment-runner` reproduces published results and runs
  measured experiment loops. It carries the new skills
  `experiment-reproduction`, `metric-search-loop`, `training-recipe-finder` and
  `isolated-experiment-runs`.
- The `researcher` teammate can load 5 new skills on demand:
  `scholarly-search`, `paper-reading`, `document-reading`, `model-hub-lookup`
  and `web-evidence-search`.
