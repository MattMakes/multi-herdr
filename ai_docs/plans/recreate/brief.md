# Brief: recreate (working slug)

## Idea

The operator's words (2026-12-06): "analyze how rea works, with the intent that we will add capabilities using our cleanroom/harvest tool, but expanding the capabilities of our cleanroom/harvest tooling. We want to not 'use rea' but reimplement it here in this project such that we could point this new teammate with rea-based skills at a git repo project or app and recreate it."

Inputs (CONTAMINATED side, gitignored; a clean writer does not read them):

- `ai_docs/research/rea/01-capability-map.md`: 115 capability families of REA; 50 for the first wave; the minimum set and the holes H1 to H10.
- `ai_docs/research/rea/digest/d01.md` to `d45.md`: the capability catalogs with the behavior rules.
- `ai_docs/research/rea/own-cleanroom-tool.md`: the clean-room tool as it is, with the gaps G1 to G9 (clean of REA).
- `ai_docs/plans/rea-analysis/decisions.md`: the analysis record.

## Decisions

1. May a contaminated-side stage run a source program or a built app to record its behavior? - Yes, in a sandbox. Several workers do this at the same time. Each worker has its own app run, so that the runs stay distinct. (operator)
2. Is a browser allowed? - Yes: Chrome that is already on the operator's machine, as an exception to D1 of `docs/specs/external-imports.md`. 1 instance, 1 tab per worker. No other browser tool. The fleet builds its own client for the Chrome DevTools protocol. (operator)
3. Which target kinds, in which order? - (1) a git repository with source, (2) a web app with its JavaScript bundle, (3) a terminal program. (operator)
4. Does the tool keep the skill harvest? - Yes. The safe clean-room harvest of a skill repository stays as it works today. (operator)
5. Does the fleet use REA or a part of it? - No. The fleet builds its own version by clean-room rewrite. No third-party program runs, except Chrome. (operator)
6. What does the first version cover? - A git repository with source and a web app. The terminal program comes later. The minimum is: point the tool at a git repository, and get a new internal tool that does something similar. (operator)
7. What does the tool compare? - It reads the capabilities of an outside app and of an internal app, and it reports the difference. The operator uses the difference to grow the internal app when the outside project grows. The internal app never depends on the outside project. (operator)
8. How is "similar" measured? - By capability, not by exact output. The tool lists each capability of the outside app with a behavior rule and a test. The internal app passes when it has the capability and its test passes. Its output, names and layout can differ. (operator)

9. Who selects the capabilities to build? - The operator. The tool lists the capabilities of the outside app and stops at a gate. The operator marks each capability as build, later or never. The fleet builds only the ones marked build. (operator)
10. Does the tool use a third-party parser library? - No. Decision 5 and the supply-chain goal forbid it. The tool builds its own coarse import graph for each language from its own tokenizer. A full module graph comes later, also built here. (orchestrator)
11. Does the web path include a stand-in backend? - Yes. The tool builds a stand-in backend from the recorded traffic, so that a scenario runs again without the outside server. (orchestrator)
12. Who writes the scenarios? - A new contaminated-side role, the observer. It runs the outside app, records its behavior and drafts 1 scenario for each capability. (orchestrator)
13. Is the larger tool still `skill-intake`? - No. It is a second skill on the same library. The skill harvest stays as it is. (orchestrator)
14. Which roles does the new skill use? - The roles of `skill-intake` (auditor, analyst, sanitizer, writer, reviewer) and the observer. Each unit has its own record. (orchestrator)
15. What is a unit? - 1 capability. Units build in the order of their dependencies. (orchestrator)
16. What happens when 1 unit fails GATE 2? - Only that unit stops. The other units continue, and the report names the failed unit. (orchestrator)
17. Does GATE 2 check for copied text? - Yes. The tool compares the text of each rebuilt unit with the source, with its own measure. A unit above the limit fails. (orchestrator)
18. What is the licence policy? - The tool records the licence of the source at GATE 1. The operator decides at GATE 1 to continue or to stop. The rebuild is always a clean-room rewrite. (orchestrator)
19. What happens to assets (images, fonts, sound, product text)? - The tool does not copy them. It lists each asset the internal app needs, and the operator supplies it. (orchestrator)
20. Which language does the internal app use? - The operator names it at GATE 1. The default is the language of the source. (orchestrator)
21. Where does the internal app go? - To a new folder with its own git repository, at a path the operator names. It does not go into this project. (orchestrator)
22. How does the capability comparison work? - 1 command reads 2 capability lists and reports 3 groups: only outside, only inside, in both. The operator runs it again when the outside project has a new commit. (orchestrator)
23. Does a bundler or other outside build tool make test fixtures? - No. Fixtures are written by hand. (orchestrator)
24. What is the working name? - Slug `recreate`. The spec writer proposes the names of the skill and the teammate from the naming rules of the roster. (orchestrator)

## Out of scope

- A terminal program without source - deferred by the operator.
- Native binaries, managed code, Android, firmware and desktop GUI apps - they need a decompiler or a container runtime, which the operator's rule forbids.
- Electron apps, a semantic graph, a full module graph - later.
- Exact-output equality with the outside app - rejected in decision 8.
- The MCP server, the client setup, the release tooling and the provider plumbing of REA - they serve REA itself.

## Modules expected to change

- The intake library (`intakelib`) - gains the unit record, the capability list, the dependency order and the per-unit gates. The skill harvest must behave as before.
- The recreate skill - new. It holds the pipeline for a git repository and for a web app.
- The observer teammate - new. Contaminated side.
- The recreate teammate - new. It directs the pipeline, as `skill-importer` does for a harvest.
- The sandboxed runner - new. It runs the source or the built app, 1 run directory for each worker.
- The Chrome client - new. An own DevTools-protocol client: 1 Chrome instance, 1 tab for each worker.
- The capability comparison - new.
- The copied-text check - new.
- `docs/specs/external-imports.md` - gains the rules for application code.

## Test expectations

- The skill harvest gives the same result as before, at the seam of the existing Python tests in `tests/skills/`.
- A fixture repository goes through the whole pipeline: capability list, GATE 1 selection, units, GATE 2, internal app. No clean-side worker input contains source text.
- A failed unit does not stop the other units.
- The copied-text check fails a unit that holds copied source text and passes a rewrite.
- The capability comparison reports the 3 groups for 2 fixture lists.
- 2 workers use 2 tabs of 1 Chrome instance and get separate recordings.
- The stand-in backend replays a recorded scenario with the network off.
- No third-party program runs in a test, except Chrome in the tests of the Chrome client.

## New terms

- capability - 1 thing the app does for its user, with a behavior rule and a test.
- capability list - all capabilities the tool found in 1 app.
- capability comparison - the report of the difference between 2 capability lists.
- outside app - the third-party repository or web app the tool reads.
- internal app - the clean-room rebuild that the operator owns.
- observer - the contaminated-side role that runs the outside app and drafts scenarios.
- scenario - a recorded series of inputs and the results they give.
- stand-in backend - a local server that answers from recorded traffic.
- unit - 1 capability as a piece of work with its own record.

## ADR candidates

- Similarity is measured by capability, not by exact output.
- No third-party parser; the tool builds its own coarse import graph.
- Chrome is the only third-party program, with 1 instance and 1 tab for each worker.
- The application rebuild is a second skill on the intake library, not a larger `skill-intake`.

## Inputs for the spec writer

- May read: `ai_docs/research/rea/own-cleanroom-tool.md`, `docs/specs/external-imports.md`, `skills/skill-intake`.
- Contaminated, read only for the list of capability families and holes: `ai_docs/research/rea/01-capability-map.md`. Do not copy REA names, text or structure into the spec.
- Must not read: `/Users/mascott/projects/rea`, `ai_docs/research/rea/deep/`, `ai_docs/research/rea/digest/`.

Write the spec to docs/specs/recreate.md.
