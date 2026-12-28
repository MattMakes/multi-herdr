# Running the questions

## Folder layout

Create one run folder, outside every source repository, so that the research
agent does not pick up project instruction files from a parent folder.

```text
<runs>/<run-id>/
  run.json          run ID, date, mode, model, question IDs
  q01/
    work/           current folder of the research agent, empty at launch
    settings/       settings and session records for this question only
    logs/           captured output
  q02/
    ...
```

Build the run ID from the date, time, mode and model, for example
`20300115-0930-standard-modelname`. If that folder exists, choose another ID.
Never reuse a run folder. Do not store the launch command in `run.json`,
because it can contain private values.

## Credentials

The operator configures the model provider, its address and its credential
before the run, outside this skill. Your part:

- Do not ask for the value of a credential, and do not open files that hold one.
- Advise the operator to expose it to the research agent process alone, and not
  to the whole shell session or to you.
- In an example, write `<PROVIDER_CREDENTIAL>` and never a realistic value.
- Read a log line before you quote it. Replace any secret with `[removed]`.

## Launch one question

1. Create `work/`, `settings/` and `logs/`. List `work/` and `settings/` to
   confirm that both are empty. Add to `settings/` only what the operator says
   the agent needs.
2. Start the operator's command with `work/` as its current folder and
   `settings/` as its settings folder. Pass the model and the `question` text
   from `questions.txt`, unchanged. Do not pass the expected papers.
3. Record the start time and the process ID.

### Check the isolation

Launch the first question alone. Hold the others until all of these are true:

- New session or settings files appear under this question's `settings/`.
- The operator's normal settings folder gets no new session from this process.
  Do not open that folder. Message the orchestrator to get the operator's
  confirmation.
- The agent's startup output names no settings, memory or instruction file from
  outside the question folder.

If a check fails or you cannot decide it, stop the process that you started and
message the orchestrator. Do not continue on the assumption that isolation
works. Repeat the first check for every later question.

After that, keep at most the agreed number of questions in progress.

## Modes

**standard**: send the question one time. Send nothing more. Wait until
the final report is saved or the time limit is reached.

**plan-first**: send the question one time. When the agent shows its plan and
waits, reply once with:

```text
The plan is accepted. Carry it out and write the final report.
```

Send that reply only if the isolation checks passed and the operator was told
about automatic acceptance before launch. Do not judge or change the plan. If
the agent pauses again, send nothing and let the time limit end the run.

## Time limit

At the limit, stop the process you started for that question, together with its
own child processes. Set `timed_out` to true, keep everything on disk, and go
on with the remaining questions. If a report was saved before the limit, score
it. A crash is handled the same way, with `timed_out` false and a short note.

## Usage

Record for each question:

- **Seconds**: from launch to exit or stop.
- **Tokens and cost**: the total of the main session plus every helper session
  that it started.

To avoid double counting, list the session IDs under `settings/` and add each
ID once. If the main session's total already includes its helpers, use that
total and add nothing. If one session has several cumulative records, use the
last record only.

When the provider settings carry no prices, a reported cost of 0 is not a free
run. Store the cost as `null` and show it as `unknown`. When usage records are
missing, store `null` for the tokens too.
