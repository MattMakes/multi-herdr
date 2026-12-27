- `eval-results/` keeps the evaluation records of the bundled skills, 1 file
  `ER-<nnn>.md` for each evaluation. The gate and CI fail when the content of a
  skill changes and no record has its new digest.
  `python3 scripts/skill-evals/evals.py trend` shows the scores over time.
