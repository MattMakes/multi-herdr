# Rule catalog

There are 60 rules. An ID is 1 group letter plus a number, such as `S9`.

- `[EN]`: the rule is for English text. On a page in another language, skip
  it and name it on the Language line.
- `(convention)`: the rule is a house inference. The public guide does not
  state it. Keep this label in each citation.

Each rule has 1 set severity. A rule is Blocking when it catches:

- a claim that is wrong, or that no one is able to confirm
- a step that the reader is not able to complete
- information the reader needs that appears only in a picture, or a picture
  with no alt text

## R: reader and page type (6)

| ID | Name | Severity | Rule |
|----|------|----------|------|
| R1 | Reader and outcome | High | The opening paragraph says who the page is for and what they are able to do once they finish it. |
| R2 | One type per page | High | The page is 1 of the 5 types in `doc-types.md`. Split a mixed page into separate pages, each with 1 task, linked to each other. |
| R3 | Scope boundary | Medium | The opening says what the page leaves out and links to the page that covers it. (convention) |
| R4 | Prerequisites first | High | Requirements have their own section, placed ahead of step 1. |
| R5 | Verified facts | Blocking | Every flag, parameter, command, default value and behavior agrees with the source, the help text, the tests or the user. In a draft, a claim nobody confirmed has `TODO(verify)` beside it. The marker does not clear the finding: each unverified claim, and each false claim that a source contradicts, stays a Blocking finding until it is confirmed or corrected. |
| R6 | Closing check | Medium | A page with steps finishes with a test the reader performs, what that test shows on success, and links onward. (convention) |

## V: voice (10)

| ID | Name | Severity | Rule |
|----|------|----------|------|
| V1 | Second person | Medium | Talk to the reader as "you". The writer is never "we" or "I". |
| V2 | Active voice | Medium | Say who or what does the action. |
| V3 | Present tense | Low | Present tense for behavior. Future tense only for a result that comes after a stated wait or condition. |
| V4 | No please | Low | Cut "please", unless the sentence asks the reader to wait or asks for consent. |
| V5 | No difficulty words | Medium | Cut "simply", "easily", "just", "quickly" and words like them. |
| V6 | No hype | Medium | Cut superlatives and claims that nobody can prove. |
| V7 | No human intent | Low | Software does not want, think, know or decide. Describe what it does. |
| V8 | No time-bound words | Medium | Delete words that age badly, for example "soon", "new", "now" and "currently". Anchoring a claim to a release ("from 2.0 onward") is acceptable. |
| V9 | No future features | High | Never describe a feature that has not shipped. |
| V10 | Contractions [EN] | Low | Use common contractions the same way throughout. Avoid rare ones and ones built on a noun. |

## W: words and sentences (8)

| ID | Name | Severity | Rule |
|----|------|----------|------|
| W1 | Condition first | Medium | State the goal or condition, then the instruction: "To X, do Y." |
| W2 | One idea per sentence | Low | Break a sentence with 2 ideas into 2 sentences. |
| W3 | Abbreviations | Low | Write the full form the first time an abbreviation appears. Well-known ones such as API and URL need no full form. |
| W4 | Latin abbreviations [EN] | Low | Write plain words in place of e.g., i.e., etc., via and vs. |
| W5 | can, may, might [EN] | Low | "can" means able, "may" means allowed, "might" means possible. |
| W6 | Jargon | Medium | Define or link every term that this reader might not know. |
| W7 | Inclusive, global language | Medium | Use inclusive terms. When a term comes in a pair, replace both members. Avoid idioms and examples that only one culture understands. |
| W8 | Preferred terms [EN] | Low | Use the terms in `word-list.md`. |

## S: structure and formatting (12)

| ID | Name | Severity | Rule |
|----|------|----------|------|
| S1 | Sentence case | Medium | Headings get a capital letter on their opening word and on proper nouns, nowhere else. |
| S2 | Heading form | Medium | Start a task heading with a plain command verb ("Install the agent"). Title a concept with a noun phrase. Headings take no -ing verb and no final period. |
| S3 | Heading levels | Medium | 1 top-level heading. Levels go down one at a time. |
| S4 | List lead-in | Low | A whole sentence, closed by a colon, comes before every list. |
| S5 | Parallel lists | Low | All items of a list have the same grammatical form. Use numbers only when the order matters. |
| S6 | Tables | Medium | A header row, an introductory sentence, and every cell filled and unmerged. |
| S7 | Notices | Low | Use notices rarely and never one after another. Note: extra information. Caution: a risk to the reader's work. Warning: a risk to data, security or people. |
| S8 | Cross-references | Low | Write "see". Do not write "above" or "below". |
| S9 | Link text | Medium | The words of a link say where it goes. Never "click here" or "this link". |
| S10 | Images | Blocking | Every image has alt text that gives its purpose. Information the reader needs never lives in an image alone. |
| S11 | Numbers and dates [EN] | Low | Numerals for 10 and up and for every measurement. Dates in a form that cannot be misread, such as "January 5, 2026" or ISO form. |
| S12 | Spelling and serial comma [EN] | Low | US spelling. In a list of 3 or more, a comma comes before the final item. |

## P: procedures and code (11)

| ID | Name | Severity | Rule |
|----|------|----------|------|
| P1 | Completable steps | Blocking | A reader who meets the prerequisites can complete every step from what the page gives. |
| P2 | Numbered imperatives | High | Number the steps. Each holds 1 action and begins with an imperative verb. |
| P3 | Place and result | Medium | Each step says where the reader acts and what appears afterward. |
| P4 | Step forms | Low | A procedure of only 1 step is a bulleted item. Nested steps are lettered (a, b), and the level under that uses roman numerals. |
| P5 | Optional steps | Low | An optional step opens with "Optional:". |
| P6 | UI elements | Low | Put UI labels in bold, spelled as the screen shows them. Pick the verb for the device: click, tap or select. |
| P7 | Code font | Low | Code font for values, flags, parameters, commands, file paths and filenames. Product names are plain text. |
| P8 | Sample framing | Medium | Every code sample follows an intro sentence closed by a colon, has a language tag, and keeps each line to 80 characters or fewer. |
| P9 | Sample safety and realism | High | Use realistic names. A remote script piped into a shell is a security finding. |
| P10 | Expected output | Medium | A second block after the sample shows what the reader sees. |
| P11 | Placeholders | Medium | `UPPER_SNAKE_CASE`, with no owner prefix such as `YOUR_` or `MY_`, and a list after the sample that explains each one. |

## A: API docs and CLI help (7)

Patterns and examples: `api-and-help.md`.

| ID | Name | Severity | Rule |
|----|------|----------|------|
| A1 | Complete coverage | High | Each element that the language treats as public has an entry. A docstring only where the project requires public API docs. |
| A2 | Summary verb | Medium | The summary starts with the verb for the element's category, and never repeats the element's name. |
| A3 | Parameter wording | Medium | A parameter that is not a boolean opens with the article "The" or "A". Each boolean follows 1 of the 2 boolean patterns. |
| A4 | Units, ranges, defaults | High | Every value gives its unit, the range it allows and its default. |
| A5 | Returns and errors | High | Each return value, the result when nothing matches, and each error type. |
| A6 | Deprecation notice | High | Sentence 1 names what replaces the element and the version that removes it. |
| A7 | Help text order | Medium | Usage, 1-line summary, description, positional inputs, flags with value names and defaults, examples, exit codes. |

## N: changelogs and migration (6)

Detail: `changelog-and-migration.md`.

| ID | Name | Severity | Rule |
|----|------|----------|------|
| N1 | Changelog layout | Medium | Keep a Changelog layout: Unreleased at the top, the latest release next, ISO dates, compare links at the bottom. |
| N2 | Category order | Low | Added first, after it Changed, next Deprecated and Removed, then Fixed, ending with Security. Omit any empty category. |
| N3 | Entry content | Medium | Put the changed item in code font, say what it means for the reader and what they must do, and close with a link to the issue or pull request. Rewrite commit messages. Drop changes that no user can see. |
| N4 | Breaking changes | High | Breaking entries lead their version, all with the same marker, each with a migration action or a guide link. If current callers now receive other output, the change breaks them, even with no interface change. |
| N5 | Deprecation agreement | High | A deprecation entry gives the replacement, when it goes away (version or date) and how the two differ. The changelog, the reference and any runtime warning say the same thing. |
| N6 | Migration guide shape | High | The parts and order in `changelog-and-migration.md`. |
