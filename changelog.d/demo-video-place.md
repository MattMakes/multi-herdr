- The demo step of a workflow keeps its videos out of git. They go to
  `ai_docs/plans/<slug>/demo/` in the main checkout, and only
  `docs/demo/README.md`, with the path and the length of each video, lands on
  the run branch.
- The orchestrator asks about the demo video 1 time, when its gate opens, and
  no longer recommends against the default answer.
