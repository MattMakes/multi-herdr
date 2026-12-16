# The design checklist

Use this list for every rating. Answer each question with pass or fail for the
material in front of you. There is no half credit: if you hesitate, the
question fails, and the fix you give says what would make it pass.

| # | Question | It passes when |
|---|----------|----------------|
| Q1 | Purpose | You can state what each module is for in a single sentence, with no "and also". |
| Q2 | Depth | Each interface is smaller and simpler than the work it hides. |
| Q3 | Change isolation | The inside of a module could be rewritten without any caller having to change. |
| Q4 | Visible contract | A caller can tell what each public interface promises (results, limits, errors, side effects) from its names, types and tests, or from the API docs where the project requires them. |
| Q5 | Structural review | Review notes and discussion talk about module boundaries and decisions, not only style and naming. |
| Q6 | One decision per module | Each design decision (a format, a protocol, a policy) lives in exactly one module. |
| Q7 | Visible boundaries | A reader can tell what each module offers without opening its implementation. |
| Q8 | Proportionate effort | The amount of structure fits the size and life span of the task. Neither shortcuts piled up nor layers built for imagined needs. |

For Q5, look at the review notes, the pull request text or the design notes
the requester shows you. If there are none, ask, or mark Q5 failed and say why.

## Scoring

1. Count the questions that pass.
2. Multiply the count by 1.25. 8 passes gives 10.
3. Round half up to a whole number. Examples: 3 passes is 3.75, which gives 4.
   2 passes is 2.5, which gives 3. 5 passes is 6.25, which gives 6.
4. Report the whole number, the band, and every failed question with its fix.

## Bands

| Rating | Band | What it usually looks like |
|--------|------|----------------------------|
| 9 to 10 | Strong | Deep modules, each decision kept inside one module, contracts visible at the interfaces. |
| 6 to 8 | Sound | Mostly good, with 1 or 2 weak places to fix. |
| 3 to 5 | Weak | Many thin classes, a split by the order of execution, or interfaces whose promise a caller must guess. |
| 0 to 2 | Poor | Shortcuts throughout and no recorded reasons for any of them. |

## Worked rating: thin payroll classes

Material: a payroll package with `TimesheetValidator` (checks a timesheet),
`TimesheetStore` (persists it), and `TimesheetService.submit()`, which calls
the validator and then the store and does nothing else.

- Q1 pass: each class has a one-line purpose.
- Q2 fail: `TimesheetService` exposes as much as it hides. Fix: fold the three
  classes into one `Timesheets` module with a single `save(timesheet)` that
  validates and persists.
- Q3 pass: storage could change behind `TimesheetStore`.
- Q4 fail: nothing shows what `submit` guarantees on invalid input. Fix:
  return a named error such as `InvalidTimesheet`, and add a test that shows
  an invalid sheet is rejected and nothing is stored.
- Q5 fail: no review notes discuss the split. Fix: record in an ADR why the
  module boundary is where it is.
- Q6 fail: both the validator and the store know which fields are required.
  Fix: let the merged module own the field rules.
- Q7 pass: the class names and signatures show what each offers.
- Q8 fail: three classes for one save step is more structure than the task
  needs. Fix: the merge from Q2.

3 passes give 3.75, rated 4, band Weak. Also report that
`TimesheetService.submit()` is a pass-through method (see
`depth-and-leakage.md`).

## No material

A rating request with neither code nor a description gets a question back:
request the module, the interface or the change. In a fleet, the question goes
to the orchestrator. Hold the number until it arrives.
