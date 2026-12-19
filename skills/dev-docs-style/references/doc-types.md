# Page types, openings and skeletons

## Pick the type from the reader's question

| Reader's question | Type | What the page does |
|-------------------|------|--------------------|
| "I am new. Show me one way through." | Tutorial | Walks a newcomer along one full path from nothing to a working result. |
| "My setup works. How do I do X?" | How-to | Gets a reader who already has a working setup through one task. |
| "What is this thing, and what is it for?" | Concept | Covers an idea, a design choice or a trade-off, with no procedure. |
| "What exactly does field Y accept?" | Reference | Lists exact fields, parameters, flags, values and errors. |
| "What is this project, and how do I start?" | README | Gives a first-time visitor the big picture and points to the first working command. |

When one page serves more than one of these questions, break it up. Give each
part one task, and link the parts to each other (rule R2).

## Opening rules (all types)

The first paragraph does three jobs:

1. It names the reader: "This page is for operators who run the agent on
   Linux."
2. It names the outcome: "After it, you can rotate the agent's keys."
3. It names what is out of scope and where that lives: "To install the agent,
   see Install the agent."

Requirements go in a `Prerequisites` section before the first step (rule R4).

A page with steps ends with a check the reader runs, the result that the
reader expects to see, and links to follow-up tasks (rule R6).

## Skeletons

Use these when the score band says rewrite.

### Tutorial

```markdown
# Build your first BACKUP_JOB

This tutorial is for developers who have not used the tool before. At the
end, you have a backup job that runs every night. It does not cover restore.
To restore files, see Restore a backup.

## Prerequisites

## Create the job

1. ...

## Check the result

## Next steps
```

### How-to

```markdown
# Rotate the access key

This page is for operators with a running agent. It shows how to replace the
access key without downtime. For key concepts, see How access keys work.

## Prerequisites

## Rotate the key

1. ...

## Verify the rotation

## What to do next
```

### Concept

```markdown
# Access keys

Intro: who should read this, and what they understand afterward.

## How keys are scoped

## Why keys expire

## Related pages
```

### Reference

```markdown
# Configuration file reference

Intro: what the file controls and who edits it.

The following table lists each field:

| Field | Type | Default | Description |
|-------|------|---------|-------------|
```

### README

```markdown
# PROJECT_NAME

One sentence: what the project does and who it is for.

## Install

## Quickstart

## Documentation

## Contributing

## License
```

The `License` heading in a README skeleton points to the project's own
licence. This skill writes no licence text.
