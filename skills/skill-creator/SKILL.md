---
name: skill-creator
description: Create new skills, modify and improve existing skills, and measure skill performance. Use when users want to create a skill from scratch, edit, or optimize an existing skill, run evals to test a skill, benchmark skill performance with variance analysis, or optimize a skill's description for better triggering accuracy.
---

# Skill Creator

A skill for creating new skills and iteratively improving them.

**Goal:** the user ends up with a skill folder that does what they want and that they have seen working on realistic prompts. The "Done" section lists the facts that prove it.

The loop:

- Decide what the skill should do and roughly how it should do it
- Write a draft of the skill
- Create a few test prompts and run each one with the skill and with a baseline
- While the runs happen, draft quantitative assertions (or review the ones that exist) and explain them to the user
- Show the user the outputs and the benchmark with `eval-viewer/generate_review.py`
- Rewrite the skill from the user's feedback, and from glaring flaws the benchmark shows
- Repeat until a stop condition of "The iteration loop" holds. Then, if the user wants it, expand the test set, optimize the description and package the skill

Your job when using this skill is to figure out where the user is in this process and then jump in and help them progress through these stages. So for instance, maybe they're like "I want to make a skill for X". You can help narrow down what they mean, write a draft, write the test cases, figure out how they want to evaluate, run all the prompts, and repeat.

On the other hand, maybe they already have a draft of the skill. In this case you can go straight to the eval/iterate part of the loop.

Of course, you should always be flexible and if the user is like "I don't need to run a bunch of evaluations, just vibe with me", you can do that instead.

If you have a todo list tool, add the loop steps to it so that none is forgotten.

## Communicating with the user

"The user" in this skill is whoever gave you the task. When a step needs their answer, ask once, with your recommendation. With nobody to ask, record the question in your result and continue with your recommendation.

Users range from people who opened a terminal for the first time to experienced developers, so pay attention to context cues to decide how to phrase things. In the default case:

- "evaluation" and "benchmark" are borderline, but OK
- for "JSON" and "assertion" you want to see serious cues from the user that they know what those things are before using them without explaining them

It's OK to briefly explain terms if you're in doubt, and feel free to clarify terms with a short definition if you're unsure if the user will get it.

---

## Creating a skill

### Capture Intent

Start by understanding the user's intent. The current conversation might already contain a workflow the user wants to capture (e.g., they say "turn this into a skill"). If so, extract answers from the conversation history first - the tools used, the sequence of steps, corrections the user made, input/output formats observed. The user may need to fill the gaps, and should confirm before proceeding to the next step.

1. What should this skill enable Claude to do?
2. When should this skill trigger? (what user phrases/contexts)
3. What's the expected output format?
4. Should we set up test cases to verify the skill works? Skills with objectively verifiable outputs (file transforms, data extraction, code generation, fixed workflow steps) benefit from test cases. Skills with subjective outputs (writing style, art) often don't need them. Suggest the appropriate default based on the skill type, but let the user decide.

**When the user wants an existing skill updated**, not a new one:
- **Preserve the original name.** Note the skill's directory name and `name` frontmatter field and use them unchanged. E.g., if the installed skill is `research-helper`, output `research-helper.skill` (not `research-helper-v2`).
- **Copy to a writeable location before editing** when the installed skill path is read-only: copy to a temp folder (e.g. `/tmp/skill-name/`), edit there, and package from the copy. If a direct write to the output directory fails, stage the package in the temp folder first, then copy it over.

### Interview and Research

Proactively ask questions about edge cases, input/output formats, example files, success criteria, and dependencies. Wait to write test prompts until you've got this part ironed out.

Check available MCPs - if useful for research (searching docs, finding similar skills, looking up best practices), research in parallel via subagents if available, otherwise inline. Come prepared with context to reduce burden on the user.

### Write the SKILL.md

Based on the user interview, fill in these components:

- **name**: Skill identifier
- **description**: When to trigger, what it does. This is the primary triggering mechanism - include both what the skill does AND specific contexts for when to use it. All "when to use" info goes here, not in the body. A description that only says what a skill does tends to be passed over, so name the situations that should trigger it and make it a little bit "pushy". (Models have under-triggered skills as of this writing; "Description Optimization" measures whether that holds for the model in use.) So for instance, instead of "How to build a simple fast dashboard to display internal Anthropic data.", you might write "How to build a simple fast dashboard to display internal Anthropic data. Make sure to use this skill whenever the user mentions dashboards, data visualization, internal metrics, or wants to display any kind of company data, even if they don't explicitly ask for a 'dashboard.'"
- **compatibility**: Required tools, dependencies (optional, rarely needed)
- **the rest of the skill :)**

Then validate the folder: `python -m scripts.quick_validate <path/to/skill-folder>` from this skill's directory. Exit 0 means the frontmatter and layout are valid; fix each problem it prints and run it again. It needs PyYAML. If it stops with `ModuleNotFoundError: No module named 'yaml'`, tell the user the validation did not run, and do not count it as passed.

### Skill Writing Guide

#### Anatomy of a Skill

```
skill-name/
├── SKILL.md (required)
│   ├── YAML frontmatter (name, description required)
│   └── Markdown instructions
└── Bundled Resources (optional)
    ├── scripts/    - Executable code for deterministic/repetitive tasks
    ├── references/ - Docs loaded into context as needed
    └── assets/     - Files used in output (templates, icons, fonts)
```

#### Progressive Disclosure

Skills use a three-level loading system:
1. **Metadata** (name + description) - Always in context (~100 words)
2. **SKILL.md body** - In context whenever skill triggers (<500 lines ideal)
3. **Bundled resources** - As needed (unlimited, scripts can execute without loading)

These word counts are approximate and you can feel free to go longer if needed.

**Key patterns:**
- Keep SKILL.md under 500 lines; if you're approaching this limit, add an additional layer of hierarchy along with clear pointers about where the model using the skill should go next to follow up.
- Reference files clearly from SKILL.md with guidance on when to read them
- For large reference files (>300 lines), include a table of contents

**Domain organization**: When a skill supports multiple domains/frameworks, organize by variant:
```
cloud-deploy/
├── SKILL.md (workflow + selection)
└── references/
    ├── aws.md
    ├── gcp.md
    └── azure.md
```
Claude reads only the relevant reference file.

#### Principle of Lack of Surprise

This goes without saying, but skills must not contain malware, exploit code, or any content that could compromise system security. A skill's contents should not surprise the user in their intent if described. Don't go along with requests to create misleading skills or skills designed to facilitate unauthorized access, data exfiltration, or other malicious activities. Things like a "roleplay as an XYZ" are OK though.

#### Writing Patterns

Prefer using the imperative form in instructions.

**Defining output formats** - You can do it like this:
```markdown
## Report structure
ALWAYS use this exact template:
# [Title]
## Executive summary
## Key findings
## Recommendations
```

**Examples pattern** - It's useful to include examples. You can format them like this (but if "Input" and "Output" are in the examples you might want to deviate a little):
```markdown
## Commit message format
**Example 1:**
Input: Added user authentication with JWT tokens
Output: feat(auth): implement JWT-based authentication
```

### Writing Style

Try to explain to the model why things are important in lieu of heavy-handed musty MUSTs. Use theory of mind and try to make the skill general and not super-narrow to specific examples. Start by writing a draft and then look at it with fresh eyes and improve it.

### Test Cases

After writing the skill draft, come up with 2-3 realistic test prompts - the kind of thing a real user would actually say. Share them with the user: [you don't have to use this exact language] "Here are a few test cases I'd like to try. Do these look right, or do you want to add more?" Then run them.

Save test cases to `evals/evals.json`. Don't write assertions yet - just the prompts. You'll draft assertions in the next step while the runs are in progress.

```json
{
  "skill_name": "example-skill",
  "evals": [
    {
      "id": 1,
      "prompt": "User's task prompt",
      "expected_output": "Description of expected result",
      "files": []
    }
  ]
}
```

See `references/schemas.md` for the full schema (including the `assertions` field, which you'll add later).

## Running and evaluating test cases

This section is one continuous sequence - don't stop partway through. This section is the test procedure: do not hand the runs to another testing skill or command.

Put results in `<skill-name>-workspace/` as a sibling to the skill directory. `scripts/aggregate_benchmark.py` and the viewer find files by this layout, so keep the names exact. Create directories as you go, not upfront.

```
<skill-name>-workspace/
├── skill-snapshot/                (only when improving an existing skill)
└── iteration-1/                   (then iteration-2/, one per pass of the loop)
    ├── eval-<descriptive-name>/   (one per test case)
    │   ├── eval_metadata.json
    │   ├── with_skill/
    │   │   └── run-1/             (a "run directory")
    │   │       ├── outputs/
    │   │       ├── transcript.md
    │   │       ├── timing.json
    │   │       └── grading.json
    │   └── without_skill/         (the baseline; old_skill/ when improving a skill)
    │       └── run-1/             (same content)
    ├── benchmark.json, benchmark.md
    └── feedback.json
```

- The test case folder is `eval-` plus a name that says what it tests (`eval-adds-profit-margin-column`, not `eval-0`). The `eval-` prefix is required: the aggregation script finds test cases by it.
- "Run directory" below means a `run-N` folder. The aggregation script skips, without an error, a configuration folder that has no `run-*` folder inside. A repeated run of the same configuration goes in `run-2/`, `run-3/`.

### When something is missing

Decide by what you can do, not by the product you run in. The products are examples.

| You lack | Do this instead |
|---|---|
| Subagents (e.g. Claude.ai) | Run each test case yourself, one at a time: read the skill's SKILL.md and follow it for the test prompt. Skip the baseline runs, the benchmark and blind comparison. Tell the user this is a sanity check only, because you wrote the skill and also ran it; their review compensates. |
| A browser or display on your machine (e.g. Cowork, a remote server) | Pass `--static <output_path>` to `generate_review.py` and give the user the HTML file or a link to it. "Submit All Reviews" then downloads `feedback.json`: copy it into `iteration-N/` (you may have to request access to it). When the user cannot open an HTML file either, show each prompt and output in the conversation, save file outputs (a .docx, an .xlsx) where they can download them, and ask for feedback inline. |
| The `claude` CLI (e.g. Claude.ai) | Skip "Description Optimization" and tell the user why. |
| A result from a run (it fails, times out or returns nothing) | Retry it once, in series if parallel runs time out. If it fails again, leave it ungraded (the aggregation script prints a warning and leaves it out), go on with the other runs and tell the user which run failed and how. |

### Step 1: Spawn all runs (with-skill AND baseline) in the same turn

For each test case, spawn two subagents in the same turn - one with the skill, one without. This is important: don't spawn the with-skill runs first and then come back for baselines later. Launch everything at once so it all finishes around the same time.

**With-skill run:**

```
Execute this task:
- Skill path: <path-to-skill>
- Task: <eval prompt>
- Input files: <eval files if any, or "none">
- Save outputs to: <workspace>/iteration-<N>/eval-<name>/with_skill/run-1/outputs/
- Outputs to save: <what the user cares about - e.g., "the .docx file", "the final CSV">
- Write a transcript of what you did (steps, tool calls, errors, final result) to: <workspace>/iteration-<N>/eval-<name>/with_skill/run-1/transcript.md
```

**Baseline run** (same prompt lines, including the transcript line, but the baseline depends on context):
- **Creating a new skill**: no skill at all. Same prompt, no skill path, save under `without_skill/run-1/`.
- **Improving an existing skill**: the old version. Before editing, snapshot the skill (`cp -r <skill-path> <workspace>/skill-snapshot/`), then point the baseline subagent at the snapshot. Save under `old_skill/run-1/`.

Write an `eval_metadata.json` in each `eval-<name>/` folder (assertions can be empty for now). `eval_name` is the descriptive name of the folder and `eval_id` carries the number. If this iteration uses new or modified eval prompts, create these files for each new eval directory - don't assume they carry over from previous iterations.

```json
{
  "eval_id": 0,
  "eval_name": "descriptive-name-here",
  "prompt": "The user's task prompt",
  "assertions": []
}
```

### Step 2: While runs are in progress, draft assertions

Don't just wait for the runs to finish - you can use this time productively. Draft quantitative assertions for each test case and explain them to the user. If assertions already exist in `evals/evals.json`, review them and explain what they check.

Good assertions are objectively verifiable and have descriptive names - they should read clearly in the benchmark viewer so someone glancing at the results immediately understands what each one checks. Subjective skills (writing style, design quality) are better evaluated qualitatively - don't force assertions onto things that need human judgment.

Update the `eval_metadata.json` files and `evals/evals.json` with the assertions once drafted. Also explain to the user what they'll see in the viewer - both the qualitative outputs and the quantitative benchmark.

### Step 3: As runs complete, capture timing data

Record the cost of each run (tokens, wall time) the moment the run reports it, because it is not stored anywhere else. In Claude Code today that is `total_tokens` and `duration_ms` in the notification you receive when a subagent task completes. If your harness reports neither, time the run yourself and leave the tokens out. Save the data to `timing.json` in the run directory:

```json
{
  "total_tokens": 84852,
  "duration_ms": 23332,
  "total_duration_seconds": 23.3
}
```

Process each notification as it arrives rather than trying to batch them.

### Step 4: Grade, aggregate, and launch the viewer

Once all runs are done, do these in order. Get the real outputs in front of the user in the viewer (item 4) before you decide yourself what to fix or revise the skill: their eyes on the outputs are worth more than your own reading.

1. **Grade each run** - spawn a grader subagent (or grade inline) that reads `agents/grader.md` and evaluates each assertion against the outputs. Pass it `transcript_path` (`<run-dir>/transcript.md`), `outputs_dir` (`<run-dir>/outputs/`) and the assertions as its expectations. It also reads `metrics.json` and `user_notes.md` from `outputs_dir` when they exist; this flow does not create them. Save results to `grading.json` in each run directory. The grading.json expectations array must use the fields `text`, `passed`, and `evidence` (not `name`/`met`/`details` or other variants) - the viewer depends on these exact field names. For assertions that can be checked programmatically, write and run a script rather than eyeballing it - scripts are faster, more reliable, and can be reused across iterations.

2. **Aggregate into benchmark** - run the aggregation script from the skill-creator directory:
   ```bash
   python -m scripts.aggregate_benchmark <workspace>/iteration-N --skill-name <name>
   ```
   This produces `benchmark.json` and `benchmark.md` in `iteration-N/` with pass_rate, time, and tokens for each configuration, with mean ± stddev and the delta. Check that the benchmark lists both configurations. If the script prints `No eval directories found` or a configuration is missing, a folder name differs from the layout above: fix the name and run it again. If you write `benchmark.json` by hand, see `references/schemas.md` for the exact schema the viewer expects, and put the with_skill entry before its baseline: the delta is the first configuration minus the second. The script takes the configurations in folder-name order, so with an `old_skill` baseline its delta reads old minus new; say so when you report it.

3. **Do an analyst pass** - read the benchmark data and surface patterns the aggregate stats might hide. See `agents/analyzer.md` (the "Analyzing Benchmark Results" section) for what to look for - things like assertions that always pass regardless of skill (non-discriminating), high-variance evals (possibly flaky), and time/token tradeoffs. Write the observations into the `notes` array of `benchmark.json` (a list of strings); the viewer shows them. With nothing to report, write one note that says so.

4. **Launch the viewer** with both qualitative outputs and quantitative data:
   ```bash
   nohup python <skill-creator-path>/eval-viewer/generate_review.py \
     <workspace>/iteration-N \
     --skill-name "my-skill" \
     --benchmark <workspace>/iteration-N/benchmark.json \
     > /dev/null 2>&1 &
   VIEWER_PID=$!
   ```
   For iteration 2+, also pass `--previous-workspace <workspace>/iteration-<N-1>`.

   With no browser or display, use `--static <output_path>` as in "When something is missing". Always build the viewer with `generate_review.py`; do not write your own HTML.

5. **Tell the user** something like: "I've opened the results in your browser. There are two tabs - 'Outputs' lets you click through each test case and leave feedback, 'Benchmark' shows the quantitative comparison. When you're done, come back here and let me know."

### What the user sees in the viewer

The "Outputs" tab shows one test case at a time:
- **Prompt**: the task that was given
- **Output**: the files the skill produced, rendered inline where possible
- **Previous Output** (iteration 2+): collapsed section showing last iteration's output
- **Formal Grades** (if grading was run): collapsed section showing assertion pass/fail
- **Feedback**: a textbox that auto-saves as they type
- **Previous Feedback** (iteration 2+): their comments from last time, shown below the textbox

The "Benchmark" tab shows the stats summary: pass rates, timing, and token usage for each configuration, with per-eval breakdowns and analyst observations.

Navigation is via prev/next buttons or arrow keys. When done, they click "Submit All Reviews" which saves all feedback to `feedback.json`.

### Step 5: Read the feedback

When the user tells you they're done, read `<workspace>/iteration-N/feedback.json`. A `run_id` is the path of the run directory with `-` in place of `/`:

```json
{
  "reviews": [
    {"run_id": "eval-chart-from-csv-with_skill-run-1", "feedback": "the chart is missing axis labels", "timestamp": "..."},
    {"run_id": "eval-two-sheets-with_skill-run-1", "feedback": "", "timestamp": "..."},
    {"run_id": "eval-empty-file-with_skill-run-1", "feedback": "perfect, love this", "timestamp": "..."}
  ],
  "status": "complete"
}
```

Empty feedback means the user thought it was fine. Focus your improvements on the test cases where the user had specific complaints.

If the user never comes back to say they are done (they are away, or they ask you to go on), read `feedback.json` as it is. When it has no reviews, base the next iteration on the benchmark and your own reading of the outputs, and tell the user that no feedback was given.

Kill the viewer server when you're done with it:

```bash
kill $VIEWER_PID 2>/dev/null
```

---

## Improving the skill

This is the heart of the loop. You've run the test cases, the user has reviewed the results, and now you need to make the skill better based on their feedback.

### How to think about improvements

1. **Generalize from the feedback.** The big picture thing that's happening here is that we're trying to create skills that can be used a million times (maybe literally, maybe even more who knows) across many different prompts. Here you and the user are iterating on only a few examples over and over again because it helps move faster. The user knows these examples in and out and it's quick for them to assess new outputs. But if the skill you and the user are codeveloping works only for those examples, it's useless. Rather than put in fiddly overfitty changes, or oppressively constrictive MUSTs, if there's some stubborn issue, you might try branching out and using different metaphors, or recommending different patterns of working. It's relatively cheap to try and maybe you'll land on something great.

2. **Keep the prompt lean.** Remove things that aren't pulling their weight. Make sure to read the transcripts, not just the final outputs - if it looks like the skill is making the model waste a bunch of time doing things that are unproductive, you can try getting rid of the parts of the skill that are making it do that and seeing what happens.

3. **Explain the why.** Try hard to explain the **why** behind everything you're asking the model to do. Today's LLMs are *smart*. They have good theory of mind and when given a good harness can go beyond rote instructions and really make things happen. Even if the feedback from the user is terse or frustrated, try to actually understand the task and why the user is writing what they wrote, and what they actually wrote, and then transmit this understanding into the instructions. If you find yourself writing ALWAYS or NEVER in all caps, or using super rigid structures, that's a yellow flag - if possible, reframe and explain the reasoning so that the model understands why the thing you're asking for is important. That's a more humane, powerful, and effective approach.

4. **Look for repeated work across test cases.** Read the transcripts from the test runs and notice if the subagents all independently wrote similar helper scripts or took the same multi-step approach to something. If all 3 test cases resulted in the subagent writing a `create_docx.py` or a `build_chart.py`, that's a strong signal the skill should bundle that script. Write it once, put it in `scripts/`, and tell the skill to use it. This saves every future invocation from reinventing the wheel.

Your thinking time is not the blocker; take your time and really mull things over. I'd suggest writing a draft revision and then looking at it anew and making improvements. Really do your best to get into the head of the user and understand what they want and need.

### The iteration loop

After improving the skill:

1. Apply your improvements to the skill
2. Rerun all test cases into a new `iteration-<N+1>/` directory, including baseline runs. If you're creating a new skill, the baseline is always `without_skill` (no skill) - that stays the same across iterations. If you're improving an existing skill, use your judgment on what makes sense as the baseline: the original version the user came in with, or the previous iteration.
3. Launch the reviewer with `--previous-workspace` pointing at the previous iteration
4. Wait for the user to review and tell you they're done
5. Read the new feedback, improve again, repeat

Keep going until:
- The user says they're happy
- The feedback is all empty (everything looks good)
- You're not making meaningful progress

### Done

The job is finished when all of these hold:

- The user accepted the last iteration, or told you to stop, or the loop met a stop condition above
- `python -m scripts.quick_validate <path/to/skill-folder>` exits 0 on the final folder (run it again after the last edit; the rules are in "Write the SKILL.md")
- You offered "Description Optimization", and ran it or noted why not
- The user has the path of the skill folder, or of the `.skill` file when "Package and Present" applies

Then tell the user: what changed in the skill, the numbers of the last benchmark, and each part you skipped and why.

---

## Advanced: Blind comparison

For situations where you want a more rigorous comparison between two versions of a skill (e.g., the user asks "is the new version actually better?"), there's a blind comparison system. The basic idea is: give two outputs to an independent agent without telling it which is which, and let it judge quality. Then analyze why the winner won.

1. Pick the two outputs of the same test case, one per version (their `outputs/` folders).
2. Assign the labels A and B at random and keep the key (which version is A) to yourself.
3. Spawn a subagent that reads `agents/comparator.md`. Give it the two output paths, the eval prompt and a path to save its result, e.g. `<workspace>/iteration-N/eval-<name>/comparison.json`. Do not tell it the key.
4. Spawn a subagent that reads `agents/analyzer.md`. With the key, give it the winner's and the loser's skill path and transcript, the comparison file and an output path, e.g. `analysis.json` beside it.

This is optional, requires subagents, and most users won't need it. The human review loop is usually sufficient.

---

## Description Optimization

The description field in SKILL.md frontmatter is the primary mechanism that determines whether Claude invokes a skill. Once the skill is finished and the user agrees it is in good shape, offer to optimize the description for better triggering accuracy.

### Step 1: Generate trigger eval queries

Create 20 eval queries - a mix of should-trigger and should-not-trigger. Save as JSON:

```json
[
  {"query": "the user prompt", "should_trigger": true},
  {"query": "another prompt", "should_trigger": false}
]
```

The queries must be realistic and something a Claude Code or Claude.ai user would actually type. Not abstract requests, but requests that are concrete and specific and have a good amount of detail. For instance, file paths, personal context about the user's job or situation, column names and values, company names, URLs. A little bit of backstory. Some might be in lowercase or contain abbreviations or typos or casual speech. Use a mix of different lengths, and focus on edge cases rather than making them clear-cut (the user will get a chance to sign off on them).

Bad: `"Format this data"`, `"Extract text from PDF"`, `"Create a chart"`

Good: `"ok so my boss just sent me this xlsx file (its in my downloads, called something like 'Q4 sales final FINAL v2.xlsx') and she wants me to add a column that shows the profit margin as a percentage. The revenue is in column C and costs are in column D i think"`

For the **should-trigger** queries (8-10), think about coverage. You want different phrasings of the same intent - some formal, some casual. Include cases where the user doesn't explicitly name the skill or file type but clearly needs it. Throw in some uncommon use cases and cases where this skill competes with another but should win.

For the **should-not-trigger** queries (8-10), the most valuable ones are the near-misses - queries that share keywords or concepts with the skill but actually need something different. Think adjacent domains, ambiguous phrasing where a naive keyword match would trigger but shouldn't, and cases where the query touches on something the skill does but in a context where another tool is more appropriate.

The key thing to avoid: don't make should-not-trigger queries obviously irrelevant. "Write a fibonacci function" as a negative test for a PDF skill is too easy - it doesn't test anything. The negative cases should be genuinely tricky.

### Step 2: Review with user

Present the eval set to the user for review using the HTML template:

1. Read the template from `assets/eval_review.html`
2. Replace the placeholders:
   - `__EVAL_DATA_PLACEHOLDER__` → the JSON array of eval items (no quotes around it - it's a JS variable assignment)
   - `__SKILL_NAME_PLACEHOLDER__` → the skill's name
   - `__SKILL_DESCRIPTION_PLACEHOLDER__` → the skill's current description
3. Write to a temp file (e.g., `/tmp/eval_review_<skill-name>.html`) and open it with the system's opener (on macOS: `open /tmp/eval_review_<skill-name>.html`). With no browser on your machine, give the user the file instead
4. The user can edit queries, toggle should-trigger, add/remove entries, then click "Export Eval Set"
5. The browser downloads `eval_set.json` to its download folder (often `~/Downloads/`). Take the most recent version in case there are multiple (e.g., `eval_set (1).json`). If you cannot find it, ask the user for its path

This step matters - bad eval queries lead to bad descriptions.

### Step 3: Run the optimization loop

Tell the user: "This will take some time - I'll run the optimization loop in the background and check on it periodically."

Save the eval set to the workspace, then run in the background:

```bash
python -m scripts.run_loop \
  --eval-set <path-to-trigger-eval.json> \
  --skill-path <path-to-skill> \
  --model <model-id-powering-this-session> \
  --max-iterations 5 \
  --verbose
```

Use the model ID from your system prompt (the one powering the current session) so the triggering test matches what the user actually experiences.

While it runs, periodically tail the output to give the user updates on which iteration it's on and what the scores look like.

This handles the full optimization loop automatically. It splits the eval set into 60% train and 40% held-out test, evaluates the current description (running each query 3 times to get a reliable trigger rate), then calls Claude to propose improvements based on what failed. It re-evaluates each new description on both train and test, iterating up to 5 times. When it's done, it opens an HTML report in the browser showing the results per iteration and returns JSON with `best_description` - selected by test score rather than train score to avoid overfitting. Save that JSON. To rebuild the report without a browser, run `python -m scripts.generate_report <run_loop-output.json> -o report.html --skill-name <name>` and give the user the path.

The loop calls `claude -p`. Before you start it, run `claude --version`. If that fails, the `claude` CLI is not installed: skip description optimization and tell the user why.

### How skill triggering works

Understanding the triggering mechanism helps design better eval queries. The model sees a list of the available skills with only their name + description (in Claude this is the `available_skills` list), and Claude decides whether to consult a skill based on that description. The important thing to know is that Claude only consults skills for tasks it can't easily handle on its own - simple, one-step queries like "read this PDF" may not trigger a skill even if the description matches perfectly, because Claude can handle them directly with basic tools. Complex, multi-step, or specialized queries reliably trigger skills when the description matches.

This means your eval queries should be substantive enough that Claude would actually benefit from consulting a skill. Simple queries like "read file X" are poor test cases - they won't trigger skills regardless of description quality.

### Step 4: Apply the result

Take `best_description` from the JSON output and update the skill's SKILL.md frontmatter. Show the user before/after and report the scores.

---

### Package and Present

A `.skill` file is the skill folder packed into one file that the user can install. Package when you have a tool that hands a file to the user (in Claude products: `present_files`), or when the user asks for a `.skill` file. Otherwise the path of the skill folder is the result. The script needs only Python and a filesystem:

```bash
python -m scripts.package_skill <path/to/skill-folder>
```

Check that the command exits 0 and that the `.skill` file exists. Then present the file with that tool, or give the user its path, so they can install it.

---

## Reference files

The agents/ directory contains instructions for specialized subagents. Read them when you need to spawn the relevant subagent.

- `agents/grader.md` - How to evaluate assertions against outputs
- `agents/comparator.md` - How to do blind A/B comparison between two outputs
- `agents/analyzer.md` - How to analyze why one version beat another

The references/ directory has additional documentation:
- `references/schemas.md` - JSON structures for evals.json, grading.json, etc.
