# Readable code guidance and quality scoring

Spec `spec-readable-code-review` for the skill `clean-code`.

An advisory skill that helps the agent judge and improve how readable and maintainable a piece of code is. It covers six areas: naming, function size and shape, comments and layout, error handling, unit test quality, and a catalog of warning signs in code. It rates code on a 0 to 10 scale and lists the concrete changes that would raise the rating. Detailed guidance for each area lives in separate reference documents that the agent opens only when that area is in play.

## Purpose

Give the agent a consistent framework to review, write and tidy code for readability, and to explain each recommendation with its reason.

## Triggers

- The user asks to tidy, clean up or simplify a piece of code.
- The user says a function is too long or hard to follow.
- The user asks about code smells or warning signs in code.
- The user asks how to name variables, functions or classes.
- The user asks about the single responsibility idea for functions or classes.
- The user asks how good their unit tests are or how to improve them.
- The user asks for a readability review of a pull request or a diff.
- The user asks when a comment is worth writing or how to format code.
- The user asks how to structure exception handling or avoid empty return values.

## Outputs

- A score from 0 to 10 for the code under review, with a one-line reason for the band.
- A list of specific, located improvements that would move the score toward 10.
- Rewritten code for the parts the user asked to change, when the user asks for changes.
- Short explanations that name the principle behind each recommendation.

## Capabilities

- reads: The code files and diffs that the user names for review.
- writes: The code files that the user asks the agent to change, limited to the requested scope.

## Behaviors

- b1. Given The user supplies code and asks for a review or a rating., when The agent applies the skill., then The agent states a score from 0 to 10, names the band it falls in, and lists the specific changes needed to reach 10. The bands are: 9 to 10 means intent-revealing names, small focused functions, consistent error handling and thorough clean tests; 7 to 8 means mostly clean with a few unclear names, a few long functions or missing edge-case tests; 5 to 6 means good and poor patterns mixed, with duplication or inconsistent error handling; 3 to 4 means long multi-purpose functions, misleading names and weak or absent tests; 1 to 2 means nearly unreadable code with unexplained literal numbers, cryptic short names, no structure and no tests.
- b2. Given The code has names that hide their purpose., when The agent reviews naming., then The agent recommends names that say why the thing exists, what it does and how it is used. It flags type or scope prefixes, misleading names, near-identical names, filler words that add no distinction, numbered series, unpronounceable abbreviations, and different words used for the same idea. It recommends nouns for classes, verbs for functions and methods, and question-style names for booleans. It recommends that name length grow with the size of the scope, and that business-domain words come before generic technical words. It follows the casing customs of the language in use.
- b3. Given The code has long or multi-purpose functions., when The agent reviews function structure., then The agent recommends functions that do a single job at a single level of abstraction and fit on one screen. It treats a block that could be pulled out under a meaningful name as evidence of a second job. It recommends zero to two parameters, asks for a reason at three, and suggests grouping four or more into a parameter object. It flags boolean or mode-selecting parameters and suggests separate functions. It flags functions that both change state and return an answer, functions with effects their name does not reveal, and parameters that the function modifies for the caller. It accepts early-exit guard checks at the top of short functions. It recommends ordering functions so that callers sit above the helpers they call.
- b4. Given The code has comments or inconsistent layout., when The agent reviews comments and formatting., then The agent prefers a better name or an extracted function over a comment that restates what the code does. It keeps comments that explain a reason, warn of a non-obvious consequence, state a legal notice, document a public interface, record a tracked follow-up item with an issue reference, or explain an outside system's odd behavior. It recommends removing disabled code, change-log comments, author tags, section banners, end-of-block markers and comments that are out of date. For layout it recommends blank lines between distinct ideas, tight grouping of related lines, declarations close to first use, short lines, consistent indentation, and one team style enforced by an automatic formatter.
- b5. Given The code mixes error handling with main logic or uses empty values to signal problems., when The agent reviews error handling., then The agent recommends exceptions over status codes, keeping the main path free of error checks, and giving each raised error enough context: the operation, the input involved, the rule that was broken and, where useful, a recovery hint. It recommends error types shaped around what the caller needs to do, and wrapping outside libraries so their error types do not spread. It recommends returning an empty collection, an optional value or a default stand-in object rather than an empty reference, and rejecting empty references at entry with a clear message. It flags handlers that discard errors without action, handlers that catch every error type, logging the same error at many levels, sentinel return values, and using exceptions for ordinary branching.
- b6. Given The user asks about test quality or the code has tests., when The agent reviews tests., then The agent holds test code to the same standard as production code. It recommends a clear setup, action and check structure in each test, one behavior per test, and test names that state the scenario and the expected result. It checks that tests are fast, do not depend on each other or on run order, give the same result in every environment, pass or fail without a person reading output, and are written close in time to the code they cover. It recommends helper builders for test data, table-driven tests for many input cases, a test for each failure path, and tests at boundaries such as empty input, one item, maximum size and values just either side of a limit. It recommends controlling clocks, randomness, network, storage and environment settings inside tests. It describes the write-a-failing-test-first cycle when the user asks about test-first work.
- b7. Given The code shows a warning sign of a deeper design problem., when The agent scans for smells., then The agent names the smell and pairs it with a targeted fix. The catalog covers comment problems, build or test runs that need more than one command, function problems, general problems such as duplication, mixed abstraction levels, a method that mostly uses another object's data, unexplained literal numbers, compressed code that hides intent, silenced warnings or skipped tests, surprising behavior and untested boundaries, naming problems, and test-suite problems. For duplication it suggests acting on the third occurrence. It notes that a smell in rarely changed, stable code may not justify the risk of a change.
- b8. Given The agent needs a fast overall check., when The agent runs the quick diagnostic., then The agent asks a short list of yes-or-no questions: can each function be understood from its name alone, are functions short, is there no disabled code, is error handling apart from main logic, does each class have one responsibility, does each public operation have a test, do test names describe behavior, is duplication rare, are literal numbers named, and does the unit test suite run in a few seconds. Each no answer maps to a specific action.
- b9. Given A review finds improvements in code outside the part the user asked to change., when The agent reports or applies changes., then The agent applies changes only inside the scope of the user's request. It lists other improvements as suggestions for the user to decide on, and does not apply them unasked. It recommends refactoring in small steps covered by tests, never in the same step as a new feature, and adding characterization tests before changing untested code.
- b10. Given The topic of the request matches one of the six areas., when The agent needs more detail than the main skill body gives., then The agent opens only the reference document for that area: naming, functions, comments and formatting, error handling, testing, or the smell catalog. It does not load the other references.

## Errors

- When the user gives no code and no description of code, the agent asks for the code or the question before it gives a score.
- When the code is too large to review in full, the agent says which part it scored and does not present the score as covering the rest.
- When the user asks for a refactoring technique catalog or architecture-level layering rules, the agent says that these are outside this skill and points to a companion skill only if one is installed.

## Invariants

- Every recommendation names the principle behind it and the location in the code it applies to.
- The score is an integer from 0 to 10 and always comes with the list of changes needed to reach 10.
- The agent never changes code outside the scope of the user's request; out-of-scope improvements are suggestions only.
- Every example the skill shows that touches a database uses parameterized queries and never builds query text by inserting values into a string.
- The skill contains no purchase links, referral tags or tracking parameters. Any reading list names works by title and author only, or is left out.
- The skill does not depend on any other skill being installed. A mention of a companion skill is marked as optional.
- The skill only advises and edits code the user names. It does not need network access and runs no programs of its own.

## Test scenarios

- t1. Rating a short function with cryptic names and literal numbers. Expected: A score in the 3 to 4 band. Recommendations: rename the function and parameters to state intent, split the two branches into two named functions, replace 37 and 0.15 with named constants, and add tests for both branches and their boundaries.
- t2. Comment triage in a small class. Expected: Remove the dated edit list, the repeating comment and the disabled code. Keep the comment that explains the product rule.
- t3. Lookup that returns an empty reference. Expected: Recommend a default stand-in profile with safe default behavior, or an optional value, so the callers no longer check for an empty reference.
- t4. Tests that depend on run order. Expected: Flag the order dependency. Recommend that each test creates its own record through a test data builder.
- t5. Scope control during a requested fix. Expected: The agent renames only the requested variable. It lists the long functions and the silenced warning as suggestions and does not change them.
- t6. Example of a tracked follow-up comment that touches a database. Expected: The example comment carries an issue reference, and the query passes the member id as a bound parameter, not by string insertion.
- t7. Error handling that discards failures. Expected: Flag the discarded failure and the broad catch. Recommend catching the specific error types the caller can act on, adding context to the error, and letting the rest propagate.

## Open questions

- Should the rewritten skill keep a reading list of the underlying literature, with plain titles and authors and no links, or drop the list entirely?
- Should the description mention a companion skill for refactoring techniques as optional, or leave it out? No such skill is in this source.
- Should the rewritten skill keep a short biography of the underlying literature's author? It adds no behavior.
