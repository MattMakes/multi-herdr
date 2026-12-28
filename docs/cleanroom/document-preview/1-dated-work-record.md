# Dated record of a working session

Spec `spec-dated-work-record` for the skill `session-log`.

The skill turns the current working session into one Markdown note that a later reader can use to pick up the work. The skill carries its own complete instructions and depends on no host command.

## Purpose

Keep a lasting, dated account of a session: the work, its main results, what is unsettled and what comes next.

## Triggers

- The user wants progress recorded.
- The user wants notes of this session kept.
- The user wants an account of the work that was carried out.
- The user wants a new entry in a research diary.

## Outputs

- One Markdown file with a date in its name, stored in a folder for session records under the notes folder of the project.

## Capabilities

- reads: Project files that the session produced or used
- writes: The session record folder under the project's notes folder

## Behaviors

- b1. Given A session in which work took place, when The user asks for a record of it, then The agent writes one Markdown note about that session, using the instructions in the skill itself.
- b2. Given The agent composes the note, when It describes the work, then The note gives a short account of the tasks carried out during the session.
- b3. Given The session led to results or choices, when The agent selects what to report, then The note puts forward the most significant results and choices, not every minor detail.
- b4. Given Some matters are not settled, when The agent writes the forward-looking part, then The note covers unanswered questions, risks that remain, and follow-up actions specific enough to start on.
- b5. Given The session produced significant files in the project, such as notes, results, experiment records or papers, when The agent writes the note, then The note points to each of those files by its location in the project.
- b6. Given The note relies on a statement that comes from an outside source, when That statement matters to the results or choices, then The note gives the full web address of the source next to the statement.
- b7. Given The note is ready, when The agent saves it, then The file goes into the session record folder under the project's notes folder, and its name contains the session date. The agent creates the folder if it is absent.

## Errors

- If the target folder cannot be created or written, the agent reports the failure and does not claim that the note was saved.

## Invariants

- The skill works in any host without a slash command, an extension or a separate prompt file.
- There is one storage location for all session records, and every part of the skill names the same one.
- The skill writes only the session record and the folder that holds it.
- The skill never creates or changes a file that a host loads as standing instructions for an agent.
- The skill offers no project setup and no browser for project files.

## Test scenarios

- t1. A session with results and unfinished work Expected: One Markdown file whose name contains 2031-03-04 is in the session record folder. It covers the comparison, the choice, the missing memory test and a follow-up action for that test.
- t2. A session that produced a file Expected: The note names the file that holds the table and gives its location in the project.
- t3. An outside statement supports a choice Expected: The note states the recommendation and shows the complete address of that page next to it.
- t4. The storage folder is absent Expected: The agent creates the needed folders and saves the note there. No other new file appears in the project.
- t5. The project has no standing agent instructions Expected: The note is saved, and the project still has no agent instruction file.

## Open questions

- Records could go directly into the general notes folder or into a dedicated folder inside it. This spec selects the dedicated folder. The builder chooses the folder names and uses them everywhere.
- The exact date format and the rest of the file name are not decided.
- It is not decided what happens when a record for the same date exists. A distinct name that keeps the earlier record is the safe choice.
- It is not decided how to treat secrets or private data that appeared in the session. Leaving them out of the note is the safe choice.
- The write failure case under errors is a proposal.
