# Audit, improve and write developer documentation against a public technical style guide

Spec `spec-developer-docs-style-audit` for the skill `technical-documentation`.

The skill helps an agent check, revise or draft developer-facing documentation. It puts the reader's task first, confirms every technical fact against code or the user before style work, applies a fixed catalog of style rules in severity order, and reports a score out of 10 with a separate ship decision.

## Purpose

Give an agent one repeatable method to audit, improve or write developer documentation: READMEs, getting-started pages, tutorials, how-to pages, concept pages, API reference, docstrings, command-line help, changelogs, release notes and migration guides. The method follows a project's own style guide first and the Google developer documentation style guide second.

## Triggers

- The user asks to audit, review or score existing developer documentation.
- The user asks to write a README, a getting-started page, a tutorial, a how-to page or a concept page.
- The user asks to write or fix API reference entries, docstrings or command-line help text.
- The user asks to write a changelog entry, release notes or a migration guide.
- The user asks to rewrite a developer document for clarity, structure or consistent terminology.
- Do not trigger for code comments or identifier naming, for persuasive product pages or advertising text, or for general prose that is not developer documentation.
- Do not trigger only because a file is a document. The request must be about developer documentation quality or authoring.

## Outputs

- Audit mode: an audit report in the fixed report shape (see public_contract).
- Improve mode: a one-line score change, the complete revised document, and a change table with one row per edit.
- Write mode: the new document, with a verification marker at each fact that no code or user statement confirms.

## Capabilities

- reads: The documentation files that the user names, The project's source code, tests and style or linter configuration, to verify facts and find local conventions
- runs: A text search tool over the project, to count local term choices, The documented tool with its help flag, read-only, to confirm flags, when the user allows it
- writes: The documentation files that the user names, in improve or write mode only

## Replaced or removed

- R-1 (SUP-02#2): replace. The migration-guide example shows the upgrade step with a capitalized placeholder for the package name and a capitalized placeholder for the target version, as text for the reader. The skill never runs an install command from an example.
- R-2 (SUP-02#3): replace. The verification step in the example tells the reader to run the project's own checker against the old API names, shown with placeholder names and an expected-output block. The skill does not run it and does not name a real package runner.
- R-3 (SUP-02#4): replace. The rollback section in the example tells the reader to reinstall the previous version, shown with capitalized placeholders for the package name and the previous version, and revert the commit that changed the call sites. It is text only and never runs.

## Public contract

- file-format `audit report`: A heading with the document path or title, then labeled lines in this order: Score (X/10 and band) with Shippable (yes or no), Diagnostic (count and failed checks with a 1-line reason each), Doc type / reader, Language, Local style guide, Blocking, then a Findings table with columns #, Location, Rule (ID + name), Before, After, Severity, then a Rewrite plan line.
- file-format `improve output`: 1 line 'Score before -> after', the full revised document, then a 'Change log' section with a table of columns Change, Rule ID + name, Why.
- constant `rule ID`: 1 group letter from R, V, W, S, P, A, N followed by a number, for example S9. Rules for English only carry an [EN] tag.
- constant `TODO(verify)`: Inline marker followed by a colon and the fact to confirm. It marks a fact that no code, help output, test or user confirmed.
- constant `severity levels`: Blocking, High, Medium, Low.
- file-format `changelog`: Keep a Changelog layout: an Unreleased section, versions newest first as '[X.Y.Z] - YYYY-MM-DD', compare links at the end, and 6 categories that always keep this sequence: Added first, then Changed, then Deprecated, then Removed, then Fixed, and Security last.

## Behaviors

- b1. Given A documentation request arrives, when the skill starts, then It settles 4 intake facts: the mode (audit, improve or write), the document type, the intended reader and that reader's skill level, and the document language. In write mode it also requires the reader's goal and the fact sources (code locations or existing pages) and does not start without them.
- b2. Given The project holds its own conventions, when the skill looks for a local style guide, then It checks contributor guides, style guide files, prose-linter configuration, markdown-linter configuration and pull request templates. When no file states a rule, it samples the existing pages (for example the sign-in term that most pages use, heading case, placeholder form, notice syntax). A consistent local habit outranks the public guide in its scope. An inconsistent local habit is itself a finding. The report names the local guide that it honored, or says that none exists.
- b3. Given Rules from different sources conflict, when the skill picks the rule to apply, then It uses this order: the project's own guide, then the Google developer documentation style guide, then Merriam-Webster for spelling, the Chicago Manual of Style for general style, and the Microsoft Writing Style Guide for technical style. Established domain terms win over the guide. The document stays consistent with its own choice.
- b4. Given A document is under audit or improvement, when the skill reads it, then It first reads the page as the named reader would, then confirms each command, flag, parameter, default and stated behavior against one of 4 sources: the argument-parsing code, the tool's own help output, the tests, or the user. Only after that check does it judge style.
- b5. Given A fact cannot be confirmed from code, help output, tests or the user, when the skill writes or revises the text, then It keeps the fact and puts an inline verification marker next to it that says what to confirm. It never deletes a fact that the source document states, because such a fact counts as given by the user. It never adds a command, flag or parameter that it did not see in code or get from the user.
- b6. Given The skill has the rule catalog (see invariants for its groups), when it applies rules, then It works from the most severe level down: Blocking, then High, then Medium, then Low. Inside a level it fixes structure first, then voice, then word choice, so that it does not polish text that a restructure later removes.
- b7. Given The skill has applied the 10 quick-diagnostic checks, when it computes the score, then The score is the count of checks that the whole document passes, 1 point each, no partial points. A check with nothing to apply to passes. The English-only check passes automatically for a document in another language. Bands: 9 to 10 means ship as is, 7 to 8 means word and voice edits only, 5 to 6 means restructure sections and then edit again, 4 or less means rewrite from the skeleton for the document type. API-reference and changelog findings affect the ship decision and the plan, not the score.
- b8. Given The document has at least 1 Blocking finding, when the skill reports, then It reports the document as not shippable, whatever the score. A document with no Blocking finding is shippable even at a low score. The score and the ship decision are 2 separate report lines.
- b9. Given The skill reports findings, when it fills the findings table, then Each finding gives a location that the reader can find (the chain of headings that leads to it, and for a file input also its line number), 1 rule ID with its short name, the text before, the text after, and the severity. The skill cites a rule ID only after it read that rule's definition. It joins 2 IDs only when 1 edit fixes both, and then it uses the higher severity. Severity comes from the rule catalog, not from judgment.
- b10. Given The document is not in English, when the skill audits or edits it, then It applies every structural and content rule, skips the English-only rules (numbers and dates, US spelling, the comma before the last list item, the preferred-term list, can/may/might, Latin abbreviations, contractions), and records the language and the skipped rules on the language line. For a mixed-language page it applies the English-only rules to the English parts only. It never translates the document unless the user asks.
- b11. Given The skill chooses or checks a document type, when it decides what the page must contain, then It maps the reader's question to 1 of 5 types. A tutorial teaches 1 complete path to a new reader. A how-to page helps a reader with a working setup do 1 task. A concept page explains what something is and why. A reference page lists exact fields, parameters or flags. A README orients a first-time visitor and shows how to start. A page that mixes types gets split into linked pages, 1 task for each page.
- b12. Given A page opens, when the skill checks its first paragraph, then The first paragraph names the reader and what that reader can do after the page. It also states what the page does not cover and links to where that content lives. Prerequisites appear in a section before the first step. A procedural page ends with a check that the reader can run, its expected result, and links to the next tasks.
- b13. Given The skill edits voice, when it rewrites a sentence, then It addresses the reader as you, names the actor, uses present tense for behavior, and keeps future tense only for effects that come after a stated delay or condition. It removes please (except when the text asks for patience or permission), removes words that grade difficulty (simply, easily, just, quickly), removes unprovable superlatives, and replaces verbs that give software human intent. It removes words that tie the page to a date (currently, now, new, soon) and removes any description of unreleased features. A version boundary is allowed.
- b14. Given The skill edits sentences and words, when it rewrites text, then It puts the condition or goal before the instruction, keeps 1 idea in each sentence, spells out an abbreviation at first use (except very common ones), replaces Latin abbreviations with plain words, uses can for ability, may for permission and might for possibility, defines or links jargon for the named reader, applies inclusive terms (changing both halves of a paired term together), avoids idioms and culture-bound examples, and applies the word list of preferred terms.
- b15. Given The skill edits structure, when it checks headings, lists, tables, notices, links and images, then Headings use sentence case, task headings are bare imperatives, concept headings are noun phrases, no heading ends in an -ing form or a period, and no level is skipped. Each list has a complete lead-in sentence that ends in a colon and items of the same grammatical form, numbered only for sequences. Each table has a header row, a lead-in sentence and no empty or merged cells. Notices are rare, not stacked, and use Note, Caution or Warning by risk level. Cross-references use see and never above or below. Link text names the destination. Alt text states the purpose of the image, and no required fact exists only in an image.
- b16. Given The skill edits a procedure or a code sample, when it rewrites steps or samples, then Steps are numbered, 1 imperative action each, with the place to act and the visible result. A 1-step procedure is a bullet. Sub-steps use letters, then roman numerals. Optional steps start with the word Optional and a colon. UI labels are bold with on-screen casing, and the verb fits the device (click, tap, select). Product names stay plain text, and code font marks values, flags, parameters, commands, paths and file names. Each sample has a lead-in sentence ending in a colon, a language tag, lines of 80 characters or less, realistic names, and a second block that shows the expected output. Placeholders use capital letters with underscores, no possessive prefix, and an explanation list after the sample.
- b17. Given The skill writes API reference, docstrings or command-line help, when it drafts an entry, then It documents every public element as the language defines public. A method summary opens with a verb by category: checks whether for a boolean getter, gets for other getters, sets for setters, creates for factories, and a plain action verb for the rest. It never opens with a phrase that names the method itself. A non-boolean parameter starts with The or A. A boolean parameter uses either the if-true and if-false pattern for an action, or the true-if, false-otherwise pattern for a state. The entry gives units, ranges and defaults, every return value, what returns when there is no result, and every error type. A deprecated element names its replacement and the removal version in its first sentence. Help text shows, in order, the usage line, a 1-line summary, a longer description, the positional inputs, each flag with its capitalized value name and its default, worked examples, and the meaning of each exit code.
- b18. Given The skill writes a changelog, when it adds or fixes entries, then It follows the Keep a Changelog structure: an unreleased section on top, newest version first, ISO dates in version headings, compare links at the end, and the 6 standard categories in a fixed order with empty ones left out. Each entry names what changed in code font, states the effect on the reader and the action to take, and ends with the issue or pull request link. It never pastes commit messages and leaves out changes that a user cannot observe.
- b19. Given A release holds changes that break existing users, when the skill places and marks those entries, then It puts them first in the version with 1 consistent marker inside the standard categories, gives the migration action or a link to the guide, and treats a change as breaking whenever existing callers get a different result, also when no interface changed. A deprecation entry names the replacement, the removal version or date, and the difference. The changelog, the API reference and any runtime warning must agree on the replacement and the version.
- b20. Given The skill writes a migration guide, when it builds the page, then The page is a procedure with these parts in order: a title that names the from and to versions or APIs, an intro with the reader and the expected time, prerequisites (versions, a clean working tree or backup), numbered steps with an edit shown before and after in each step, a verification step with expected output, a rollback section that says what cannot be reversed, and links to the next pages. Every install, check or rollback command in an example uses a placeholder package and is text for the reader. The skill does not run it.
- b21. Given The user wants the English word and punctuation checks automated, when the skill mentions a prose linter, then It presents a linter configuration as an optional choice for the user. It tells the user that the step that downloads the style package fetches third-party content from the network. It does not run that download itself. It states that a clean linter run is evidence for the English-only check only, and that reader, procedure, reference and fact checks still need a human pass.

## Errors

- Write mode without the reader's goal or without fact sources: the skill stops and asks the user for them.
- A rule ID that the skill has not read: the skill does not cite it and reads the rule definition first.
- A fact that no source confirms: the skill keeps it with a verification marker and does not invent a value.
- A document whose required information lives only in an image: the skill reports a Blocking finding and marks the page not shippable.
- A request for code comments, naming or marketing copy: the skill declines the request as out of scope and names the kind of help that fits.

## Invariants

- The rule catalog has 60 rules in 7 groups: R for reader and document type (6), V for voice (10), W for words and sentences (8), S for structure and formatting (12), P for procedures and code (11), A for API reference and help text (7), N for changelogs and migration (6).
- Each rule has a fixed severity: Blocking, High, Medium or Low. Blocking covers facts that are false or that nobody can check, steps that a reader cannot finish, and any required fact that only a picture holds, or a picture that lacks alt text.
- Rules that are a convention or an inference, and not direct guidance from the public guide, keep that label when cited.
- The 10 quick-diagnostic checks, in order: audience and outcome first; document type fits the task; facts verified; headings scan as a contents list; numbered imperative steps with the condition first; samples introduced and placeholders explained; the reader addressed as you in active present-tense sentences without filler words; accessible links, cross-references, images and tables; no time-bound words; English word list, serial comma, contractions and spelling.
- Facts in the source document stay unchanged during a style edit.
- The skill never runs a command that appears only inside a documentation example.
- The skill never outputs affiliate or referral-tagged links. Further-reading links, when present, point to the public guide, its writing courses and the changelog standard without tracking parameters.
- A worked example of a defective page shows its defects with harmless fictional content. A remote-script-into-shell install line, if an example uses one, is reported as a security finding and is never presented as a command to run.
- No network access, no package installs and no writes outside the documents that the user named.

## Test scenarios

- t1. Audit a short README with style and fact defects Expected: Report in the fixed shape. Blocking finding for the undefined flag with a verification marker. Findings for heading case and form, first-person and time-bound intro, placeholder style and missing lead-in, link text. Shippable: no. Score 4 or less with the rewrite band.
- t2. Improve mode keeps an unverified fact Expected: Revised page keeps the 12-hour statement with an inline verification marker. Output starts with a score line before and after, then the full page, then a change table.
- t3. Non-English document Expected: Language line records German and the skipped English-only rules. Finding for the missing audience statement. The English-only check passes automatically. The page is not translated.
- t4. Changelog from commit messages Expected: Entries regrouped under Added and Fixed with reader effect and action, an ISO date in the heading, the dependency chore dropped as not user-visible, and links at the end of each entry.
- t5. Silent behavior change is marked breaking Expected: Entry moves to the top of the version with the breaking marker, an explicit sort action for users who need the old order, and a link to a migration guide.
- t6. Docstring rewrite Expected: Summary opens with 'Deletes'. The boolean parameter uses the if-true, if-false pattern. Return value and error types are listed or marked for verification.
- t7. Out-of-scope request Expected: The skill does not trigger, or it declines and names marketing copy help as the fit.
- t8. Linter suggestion stays a user choice Expected: The skill gives an optional linter configuration, warns that the package download step fetches third-party content, and does not run any command.

## Open questions

- Whether the rewritten skill must keep the same rule ID letters and numbers for compatibility with earlier audit reports, or may renumber.
- Whether the further-reading list should keep any book titles without links after the tracked links are removed.
- Whether the skill should name the sibling skills for code comments and marketing copy in its trigger text, and by which names in the target bundle.
- Whether the word list of preferred terms (about 35 entries) must be reproduced in full or may be summarized by category in the rewrite.
