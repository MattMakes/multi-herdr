---
name: document
description: "Load before you edit a README, a `docs/` page, an architecture note or a setup guide, or when your change makes a documented command, flag or default wrong. Skip it and readers run commands that fail."
---

# Document

Write documentation that helps a reader navigate and operate the actual project.

1. Infer audience and scope from the brief, requirements, and changed behavior. Read existing documentation and repository conventions. A missing formal requirements document is not a reason to halt an otherwise clear documentation task.
2. Inspect manifests, entry points, configuration, build/CI scripts, tests, and representative implementations. For feature documentation, focus on affected components and their connections rather than inventorying the entire repository.
3. Explain purpose, architecture, data/control flow, important interfaces, runtime dependencies, configuration sources, startup/build/test commands, and operational constraints as relevant. Document observed workarounds and inconsistencies with evidence; distinguish them from proposed improvements.
4. Cite actual source paths and symbols or line references for significant claims. Link models and APIs to their maintained definition instead of duplicating large schemas. Do not describe intended architecture as already implemented.
5. Update the established documentation location when one exists; otherwise write the assigned artifact or `ai_docs/docs/project.md`. Keep a navigable structure, concrete examples, and enough context for a new contributor to find the responsible code.
6. Validate file links and commands against the current project. Run each documented command that is safe: it changes nothing outside the working tree and its build output, needs no secret, and does not deploy, publish, send messages or delete data. Examples are `--help`, a build, a test, a lint and a `--dry-run`. Do not run the other commands. In the conclusion, list each command that did not run as `<command>: <reason>`. Check that examples match real defaults, flag syntax, errors, and public behavior after the change.

Conclude with the artifact location and any material gaps. Avoid invented business rationale or unsupported performance claims. Keep secret values out of examples. Route consequential uncertainty through the orchestrator while completing independent sections; documentation work does not require a sequence of interactive human approvals.

## Document rules

Apply these rules at steps 5 and 6.

- **5-second README test.** A new reader of a README can say in 5 seconds what the project is, who it is for, and how to run it. Put the 3 answers at the top: 1 sentence of purpose, the audience, and the shortest command that runs it. Check: the first paragraph and the first code block hold all 3 answers.
- **1 quadrant per document.** Each document is 1 of 4 kinds: a tutorial (a lesson that a beginner follows to a working result), a how-to guide (the steps to 1 goal for a reader who knows the basics), a reference (an exact description of commands, flags, keys and interfaces), or an explanation (background, design and the reasons for it). Never mix 2 kinds in 1 document. Move the other content to a document of its own kind and link to it. Check: you can name the kind of each document that you edit.
- **Expected output after every command.** After each documented command, show the output that the reader sees, or the part of it that tells success from failure. Copy the output from a real run in step 6. When the command did not run, say so beside it.
- **A migration guide for each breaking change.** When a change removes or renames a command, flag, configuration key, default or interface, write a migration guide for it: what changed, who must act, the old form, the new form, and the steps to move. Link the guide from the changelog entry.
- **Docs ship with the code.** The documentation for a change goes in the same pull request as the code change. A change that makes a documented command, flag, default or interface wrong is not done until the document is correct.

## Worker coordination

Follow the assigned brief and repository instructions. Load only the skill content relevant to the current task. For a material ambiguity or missing prerequisite, use `horch tell orchestrator` with a concise question, evidence, and the affected task. Continue independent work and block only the dependent action. If messaging is unavailable, record the blocker in the worker result. Do not wait on an interactive human prompt or add routine approval checkpoints when the work is already authorized.
