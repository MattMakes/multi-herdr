---
name: research-records
description: Write a dated Markdown note about the current session under notes/sessions/, with the work done, the main results and decisions, open points and next steps. Use when asked to log progress, keep notes of this session, write up what was done today, or add a research diary entry.
---

# Research records

Write one note about the current session, so that a later reader can continue
the work from the note alone.

Work alone. If you need a decision, message the orchestrator, who asks the
user. End your turn and wait for the answer.

## Write a session note

Every note goes in `notes/sessions/`, counted from the project's top folder.
Use no other place, even when the project keeps other notes elsewhere.

1. **Collect the facts.** Use this conversation and the project files it made
   or used. Do not fill a gap from memory. If you did not see an outcome, call
   it unknown.
2. **Write the note** with the layout in
   [references/note-layout.md](references/note-layout.md):
   - **Work done**: a few lines on the tasks.
   - **Results and decisions**: only those that matter to a later reader, each
     with its reason. Drop routine steps and small details.
   - **Open points**: questions with no answer yet and risks that still stand.
   - **Next steps**: each names an action and its object, so that someone can
     start from the note alone. Every piece of unfinished work gets one.
   - **Files**: each important file from the session, with its path from the
     project's top folder. Check that the file exists before you list it.
3. **Cite outside claims.** When a result or decision rests on an outside
   source, put the complete URL right beside the claim. If you do not have the
   URL, say that it is missing. Never guess one.
4. **Leave out secrets.** No passwords, tokens, keys or personal data. Say
   that a credential was needed, not what it was.
5. **Name the file** `YYYY-MM-DD-<topic>.md`. The date is the day of the
   session. The topic is 2 to 5 lowercase words joined by hyphens. If that name
   is taken, add `-2`, then `-3`. Never overwrite an earlier note.
6. **Save it.** Create `notes/sessions/` when it is missing. Then read the file
   back and report its path.

If the folder or the file cannot be written, report the path and the error. Say
that no note was saved, and put the text of the note in your reply.

## Limits

Change nothing else in the project. In particular, do not create or edit files
that a host loads as agent instructions, such as `AGENTS.md` or `CLAUDE.md`.
This skill does not set up projects and does not browse project files. If asked
for either, say that it is not available here.

## What this skill touches

- **Reads**: the project files that the session made or used, to describe them
  correctly and to confirm their paths.
- **Writes**: `notes/sessions/` in the project, to store the notes.
- **Programs**: none.
- **Hosts**: none. Nothing here uses the network.
