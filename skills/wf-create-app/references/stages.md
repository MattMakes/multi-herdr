# Stage notes

These notes are the whole method of the journey. Tell the requester that you
work from them. Each stage lists its method, the choices that belong to the
requester, and the sections it fills. Section owners are in `documents.md`.

A number in these notes that names no source is an unsourced working default,
for example the 5 test users, the peak factor of 2 to 5 and the design effort
share. Present it as a starting point, never as a fact.

## Core stages

### Stage 1: Assumption test (gate while the idea has no behavioral evidence)

Method:

- Start from what the team must learn, then design backward to the test.
- List the risky beliefs. Rank them by how badly the product fails if each is
  wrong. Ease of testing does not affect the rank.
- For the top belief, choose the cheapest experiment that could show it false.
- Write the pass threshold down before the experiment starts.
- Count only behavior as evidence: money put down, sign-ups that are used,
  repeat visits. What people say they would do does not count.

Requester choices:

- which belief to test first;
- the experiment style: a demand probe (for example a landing page with a
  sign-up), a service delivered by hand to a few users, or a front that looks
  automated while a person does the work behind it;
- the threshold that means "go on" versus "change direction".

Fills: `PRODUCT.md` Vision and First-release scope. `EXPERIMENTS.md` one
experiment card and the Idea backlog (score each idea for impact, confidence
and ease).

Experiment card fields: belief, experiment, metric, threshold (fixed in
advance), decision rule, dates, verdict.

### Stage 2: Prototype test of the core flow

Method: plan a five-day workshop.

1. Day 1: map the problem and pick the target moment of the flow.
2. Day 2: each person sketches solutions alone.
3. Day 3: choose one sketch and storyboard it.
4. Day 4: build a facade that looks real but has no working back end.
5. Day 5: watch five real users try the core task with no help.

Draft the session script and a note grid with one row per user and one column
per task, each cell marked success, fail or partial. The user sessions are a
human step: save the approved script, set `awaiting-evidence`, end your turn.

Requester choice when the notes come back: the flow holds, the flow needs
rework, or the journey returns to stage 1.

Fills: `DESIGN.md` Direction. `EXPERIMENTS.md` a sprint card that records the
verdict.

### Stage 3: Dependency boundaries (gate)

Method:

- Arrange layers so every source dependency aims at the business rules.
- Business rules import no web framework, database driver or UI library.
- A use case declares the storage interface it needs. Outer code supplies the
  implementation.
- Pass test: the business rules run in a plain test with neither a database, a
  server nor a framework present.

Requester choices: the places where change really happens, and whether a small
app may merge some layers.

Fills: `ARCHITECTURE.md` System context, Layers and dependency direction, and a
table of rule violations (location, rule broken, fix, owner, priority).

### Stage 4: Domain model

Method:

- Agree a vocabulary with the business side and name code after it.
- Split the model where one word carries different meanings in different
  areas. Each area is its own context.
- Keep each consistency cluster small, with one root object that enforces its
  rules.

Requester choice: which area is the core that sets the product apart, and
which areas are generic and can be bought or reused.

Fills: `ARCHITECTURE.md` Domain contexts (a context map) and Vocabulary, a
table with the columns Term, Meaning, Name in code.

### Stage 5: Clean code and unit tests

Method:

- Review the core module: short functions that each do one thing, names that
  say what they mean, no boolean flag that switches a function's mode, and
  functions that either change state or return data but not both.
- Write unit tests whose names state the behavior under test. Every one is
  fast, stands alone, gives the same result on every run and reports pass or fail
  with no human reading.

Requester choices: the quality bar a commit must meet, and which cases get
tests first.

Fills: `TESTING.md` Strategy and Protected modules (module, tests, gaps).

### Stage 6: Lasting habits

Method:

- Build one thin slice that crosses every layer end to end and keep it as
  production code. It shows integration trouble early.
- Wrap each third-party service in an interface that the project owns.
- Remove duplication only where the same knowledge is written twice. Similar
  looking code that encodes different decisions stays apart.
- Fix each small hack now or open a ticket for it now.

Requester choices: which slice to build, the policy for hacks, and which
services are wrapped right away.

Fills: `TESTING.md` Merge checks. `TECH-DEBT.md` Budget and policy, and
Conventions.

### Stage 7: Capacity estimate

Method:

- Actions per second = DAU x actions_per_user_per_day / 86400.
- Average load in requests per second = actions per second x requests per
  action. Count the requests of each action type in the prototype, or
  measure them.
- Peak load: 2 to 5 times the average.
- Data stored = daily record count x bytes per record x days kept.
- Do this arithmetic yourself. The requester can repeat it by hand with the
  helper command `capacity`.
- List the scaling steps not needed yet, in the order teams usually adopt
  them: a bigger machine, read replicas, a cache, partitioning.
- Add a cache or a queue only when a number from this stage calls for it.

Worked example: 4320 DAU x 20 actions = 86400 actions a day, so 1 action per
second. At 8 requests per action that is 8 requests per second on average and
16 to 40 at peak. With 1 record of 2 KB per action kept 365 days, storage is
86400 x 2000 B x 365, about 63 GB a year.

Fills: `ARCHITECTURE.md` Storage choices, and one Decision log row for each
deferred scaling step (date, decision, reason, revisit when).

If the plan skipped this stage because load is small, the progress file still
holds the estimate.

### Stage 8: Apple platform feel (only when a native Apple client ships)

Method: review the key screens of each platform that ships. On every
platform:

- system colors that follow dark mode;
- system text styles that follow the user's text size;
- each control carries its own accessibility label.

On iPhone and iPad:

- content kept inside the safe areas;
- tap targets of 44 by 44 points or more (Apple Human Interface Guidelines);
- the platform's tab bar and navigation stack, not a side drawer.

On Mac:

- every command sits in the menu bar, with the standard keyboard shortcuts;
- windows resize and keep their size and place;
- the toolbar and sidebar follow the platform layout, and every control
  works from the keyboard.

Requester choices: which screens are in scope, and approval of each place that
departs from the platform conventions.

Fills: `DESIGN.md` Component decisions (a table) and Usability findings, each
rated 0 (no problem) to 4 (must fix before release).

### Stage 9: Release rhythm with a fixed time box

Method:

- Write a brief pitch for the coming feature: the problem, the time budget, a
  rough sketch of the flow, the known risks and what is out of scope.
- Hold the time fixed and cut scope to fit it.
- Stop work that is not finished when the time runs out. It does not roll over
  by default.
- Where users would ask for a setting, choose a good default.

Requester choices: the time budget and which parts are cut.

Fills: `PRODUCT.md` Outcome roadmap. `STRATEGY.md` Not doing.

### Stage 10: Complexity review

Method:

- Score each module by how much work it hides compared with how much its
  interface exposes. Deep modules are good. Shallow ones are suspects.
- Flag classes that are thin wrappers, methods that just hand a call on, and
  the same knowledge known on both sides of a boundary.
- Suggest merges that make modules deeper.
- Advise giving design roughly a tenth to a fifth more effort on top of the
  build itself.

Requester choice: which merges to make.

Fills: `TECH-DEBT.md` Design smells. `ARCHITECTURE.md` Decision log rows.

## Optional stages

Offer each one when its trigger becomes true. Run it like any core stage. Unless noted, it fills `CUSTOMER.md`.

| Optional stage | Trigger | What to do |
|---|---|---|
| Job the product does | The user's goal is vague | Write the job as "when <situation>, I want <motivation>, so I can <outcome>", and list what the user hires today instead |
| Interview technique | Beliefs need talks with customers | Draft questions about past behavior and real recent events. No leading questions and no pitch. Only the human runs the talks |
| Hypothesis-led interface work | The team prefers this to long specs | Write each interface change as a hypothesis with a metric, build the smallest version and measure it. Fills `DESIGN.md` |
| Usability heuristic pass | First usable build exists | Walk the build against common heuristics (status visible, user control, consistency, error prevention, recognition over recall). Rate findings 0 to 4 in `DESIGN.md` |
| Habit-loop analysis | Product depends on repeat use | Map trigger, action, reward and investment for the main loop and list the weak link. Fills `PRODUCT.md` |
| Everyday-object usability | Test users get confused | Check that controls show what they do, give feedback, and map clearly to their effect. Fills `DESIGN.md` |
| Weekly ongoing discovery | After launch | Set a weekly customer touch point and an opportunity tree that links outcomes to ideas. Fills `EXPERIMENTS.md` |
| Vision for a new team | Team is still forming | Write a short vision and the principles that guide trade-offs. Fills `PRODUCT.md` Vision |
