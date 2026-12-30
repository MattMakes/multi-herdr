- `wf-remove-technical-debt` keeps your tests green on each version of the
  language that must keep working. Name these versions in the answer `stack`.
  Phase 01 lists them in `docs/TESTING.md`, each phase that changes code runs the
  tests on all of them, and the final review does it again. Before, the new tests
  could pass only on the version that the workers used.
