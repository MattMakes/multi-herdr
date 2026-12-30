# Add a feature in a Rust workspace

This workflow adds or changes 1 feature in a Cargo workspace or a single crate. `horch workflow show wf-rust-feature` prints the questions, the phases, the teammates and the outputs.

## When to use it

- The repository has a `Cargo.toml`, and the feature is Rust code.
- You can say what a caller of the crate, or a user of the command, sees after the change.
- 1 design file and 1 pull request can hold the whole feature.

Use another workflow in these cases:

- The present behaviour is wrong: `wf-bug-fix`.
- The behaviour stays the same: `wf-refactor`.
- The only goal is speed: `wf-performance-fix`.
- Only the tests are weak: `wf-trust-the-tests`.
- The feature needs a web page, a data migration or many separate tickets: `wf-new-feature`.

## What you get

- The feature, with typed errors and with tests that failed before it existed.
- `docs/rust/01-design.md`: the numbered acceptance criteria, the types, the errors and the crate of each item.
- `docs/rust/08-mutants.md`: a command and its output for each criterion, and the result of a mutation run on the changed files.
- A report for each extra pass that your answers switch on: async code, unsafe code, untrusted input and speed.
- 1 run pull request. The workflow does not merge, release or publish a crate.

The workflow changes no web page, so it has no demo video.

## Before you start

- **Request.** Say what goes in and what comes out. Add 1 example of a good input, 1 example of a bad input, and the error that you expect. Phase 01 makes the acceptance criteria from this text, and asks you when something is absent.
- **Repository.** The project is a git repository with 1 or more commits.
- **Check command.** For a Cargo workspace, horch uses `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings`. Both must pass now. To use another command, pass `--check '<command>'` to `horch workflow plan`.
- **Toolchain.** The host needs `cargo` and `cargo-mutants`. `horch workflow check wf-rust-feature --tools` looks for both. Miri, for unsafe code, and `cargo fuzz`, for untrusted input, are optional and need a nightly toolchain. No worker installs them. Without them, the report says what did not run.
- **Access.** No account and no secret. The mutation run executes changed code many times, so your tests must write only to temporary folders. Keep real credentials out of the environment.
- **Cost.** The estimate for a small parser feature with untrusted input is 9 sessions and 33 USD at list price. A second review round adds about 15 USD, because the fix gets a full code review. The estimate comes from the price of earlier sessions, not from a run of this workflow.

To start, run this command with your request and your answers:

```
horch workflow plan wf-rust-feature --request '<the feature>' --answer untrusted_input=yes --out ai_docs/plans/my-feature/
```

Replace `my-feature` with a short name for the run. For a long request, write it to a file and pass `--request @<file>`. The command writes `MAP.md` and the tickets, and starts nothing. Then tell the orchestrator to queue `ai_docs/plans/my-feature/MAP.md`. To see the plan and write nothing, add `--dry-run`. You can also give the orchestrator your request and the id of this workflow, and it does these steps for you.

Without `--scope`, the scope is the whole repository. That costs no time here, because the phases run 1 after the other. Use `--scope` only to keep the code phases and the docs step inside some paths, with 1 `--scope` for each path:

- Name the files, for example `crates/parser/src/lib.rs` and `crates/parser/tests/quoted.rs`, and also the user docs and the changelog.
- Add `Cargo.toml` and `Cargo.lock` when a dependency changes.
- Do not name a whole crate or its whole `src/` folder, for example `crates/parser/`. That passes the dry run, but horch then refuses to write the tickets.

## The phases

1. **Settle the interface (01).** Types, errors and crate boundaries are expensive to change after callers use them. The acceptance criteria are in the same file, because each later phase reads them.
2. **Write the tests before the code (02).** Another teammate than the builder writes the tests from the criteria. The new tests fail at this point, so each one has an `#[ignore]` mark with its reason. The marks keep the check of the repository green between the 2 phases. A test of a new function also needs the function to exist, so this phase adds its signature with an empty body. It also changes a present signature when the design does, and lists each such line for phase 03.
3. **Build the feature (03).** The builder removes the marks and makes the tests pass. The expected values do not change.
4. **Look for the faults that compile (04, 05).** Normal tests seldom find a cancelled future or a broken promise of unsafe code. Each pass runs only when your answer asks for it. The unsafe pass comes second, so that it proves the code that the async pass changed.
5. **Attack the input, then measure (06, 07).** Generated inputs come after the async and unsafe passes, so they test the corrected code. The benchmark comes last of the code phases, because each earlier correction can change the speed.
6. **Judge the result (08).** The last phase first proves each criterion. Then it puts small faults into the changed files and looks for a test that fails. The first part shows that the feature is the right one. The second part shows that its tests can find a fault.

## Questions and gates

Answer the 4 questions before the run starts. The default of each one is `no`.

- `async_code`: say `yes` when the feature adds or changes a future, a task, a channel or a timeout. Phase 04 then runs.
- `unsafe_code`: say `yes` also when the feature changes safe code that an `unsafe` block relies on. Phase 05 then runs.
- `untrusted_input`: say `yes` for each file, message or argument that another person or program can write. Phase 06 then runs. When you are not sure, say `yes`.
- `hot_path`: say `yes` when the code has a speed or memory target. Give the target as a number with its input, for example "a 10 MB file in 200 ms". Phase 01 asks you when the number is absent. Phase 07 then runs.

There is no gate. The design is 1 file, and the run pull request shows it with the code. To stop a wrong design early, read `docs/rust/01-design.md` when phase 01 is done, and tell the orchestrator what to change. The orchestrator can still ask you a question, for example about a new dependency.

## When it goes wrong

- **An answer was wrong.** Phase 01 compares the design with your answers, asks you about a difference, and does not finish before your reply. Tell the orchestrator the right answer. It cancels the tasks of the old plan that are not done, plans the workflow again with that answer into a new folder, and queues the new map. Phase 01 runs again and writes its file again.
- **horch reports that `cargo-mutants` is absent.** Install it with `cargo install --locked cargo-mutants`, then start the run. Phase 08 cannot finish without it.
- **The repository check is red before phase 01.** Correct that first, with `wf-bug-fix`. The workflow cannot tell an old failure from a new one, and a mutation run needs green tests.
- **A test of phase 02 is wrong.** The builder does not change it, and asks the orchestrator. Compare the test with its criterion. Correct the criterion in `docs/rust/01-design.md` first, then the test.
- **Phase 06 finds a fault.** It writes a test with the smallest input, marks it with `#[ignore]`, and changes no product code. Phase 08 then asks for changes, and a fix task corrects the fault and removes the mark. You do nothing.
- **Phase 06 finds a fault that is older than the feature.** The worker does not commit it, because horch pushes the run branch on each landing and other people can then read about a hole in released code. The orchestrator asks you. Correct the fault in its own run, with `wf-bug-fix`.
- **The mutation run is too slow.** Tell the orchestrator which files matter most. The report must name each changed file that the run left out.
- **The final review asks for changes.** horch queues a fix and a new review. The workflow permits 2 reviews. The second one repeats the hand-made faults of the first. A new one that the tests miss is a plain item, and what a fix broke is an open line. When the second one still has open findings, horch asks "Continue?" before the docs step. Read the open lines in `docs/rust/08-mutants.md` first. A yes accepts them: the run goes on, and horch queues no more fix. To close them, do not say yes. Tell the orchestrator to queue a fix and a new review, and answer after that review.
- **You want the feature out after the merge.** Revert the run pull request.

## Next workflow

- `wf-release-readiness`: before you publish a crate or release a version with the feature.
- `wf-performance-fix`: when phase 07 shows a loss that needs its own work.
- `wf-trust-the-tests`: when the mutation run found weak tests outside the feature.
- `wf-bug-fix`: for an old fault that a phase found outside the feature.
- `wf-refactor`: when the design had to work around the present structure.
