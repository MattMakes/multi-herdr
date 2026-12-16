---
name: book-software-design-philosophy
description: Use when a module, a public interface or a proposed change may add complexity it does not need - shallow classes with many entry points and little logic, clumsy or over-wrapped APIs, forwarding-only methods, a fact held by two modules, a choice between a generic operation and caller-specific ones, or the amount of design effort a task deserves. Gives an 8-question rating, named symptoms and causes, and located fixes.
---

# Software design philosophy review

`code-standard` and the project's own rules win when this book says something
else.

This skill asks 1 question of every design: after the change, is the system easier or
harder for the next person to understand and change? You answer it with a
fixed 8-question checklist, a 0 to 10 rating, named symptoms and causes, and
small fixes that point at the requester's own code.

Deep modules and the small functions of Clean Code both stay true under rules
4 and 5 of the code standard. Rule 5: a module is deep when a small interface
hides much work, and many small functions inside a deep module are good. Rule
4: extract a function when it has 1 job that you can name, never to reach a
line count. Depth is a property of the interface, not of function length.

The skill only advises. You read what the requester shows you, and you reply.
You do not run programs, you do not edit files because of this skill, and you
need no network.

## Workflow

1. **Get the material.** You need code, an interface, or a written description
   of the design or change. With none of these, ask the requester for the
   module, the interface or the change, then stop. In a fleet, send that
   question to the orchestrator. Give no rating yet.
2. **Note what you cannot see.** If the callers of a module are not in front of
   you, say that your depth and leakage findings are partial. Name the files or
   call sites you would need to confirm them.
3. **Look for the common design faults** in `references/depth-and-leakage.md`:
   shallow modules, pass-through methods, the same decision held by two
   modules, modules split by the order of execution, generality that nothing
   needs today, and options pushed up to callers.
4. **Run the checklist.** Answer the 8 questions in
   `references/checklist.md` with the fault evidence from step 3. Each one
   passes, fails or is unknown when its evidence is missing. Rate the design,
   or give the range that the unknowns allow, and place it in its band.
5. **Diagnose.** When the requester reports that changes hurt, name the
   symptom and the cause with `references/symptoms-and-causes.md`. When they
   ask where to spend cleanup time, weight each part as that file explains.
6. **Size the effort** with `references/design-effort.md` when the question is
   the amount of design work that a task deserves.
7. **Report** in the shape below.

## Report shape

- The rating or range, its band, the list of failed questions and the list of
  unknown questions. Never give a rating without those lists.
- For each failed question: the place in the material (file, class, function
  or parameter) and 1 fix for it.
- Any symptom and cause you named, tied to the same places.
- Short rewrites of an interface, in the requester's programming language,
  when a rewrite makes the fix clear.
- The partial-findings note from step 2, when it applies.

Each finding ties to a specific spot in the material and to a specific
change. A general remark with no location is not a finding.

## Scope during edit work

When you are fixing or building something and you notice a design improvement
that the request did not ask for, do not make it. Finish the requested edit
only. Then list the improvement as an optional follow-up with 1 sentence of
reason. Do not merge classes, rename modules or restructure nearby code on your
own. Details and an example are in `references/design-effort.md`.

Code-level readability belongs to `book-clean-code`. Layers and dependency
direction belong to `book-clean-architecture`.

## What this skill touches

- **Reads:** the source files, API definitions and design documents that the
  requester names. You need them to answer the checklist and to tie each
  finding to a location.
- **Writes:** nothing.
- **Hosts:** none.
- **Programs:** none.

## References

- `references/checklist.md`: the 8 questions, the scoring rule, the bands and
  a worked rating.
- `references/symptoms-and-causes.md`: the 3 symptoms, the 2 causes, the kinds
  of dependency, and how to weight complexity across a codebase.
- `references/depth-and-leakage.md`: module depth, information leakage,
  splits by time, general versus special interfaces, and option overload.
- `references/design-effort.md`: tactical versus strategic work, when quick
  work is fine, and scope discipline.
