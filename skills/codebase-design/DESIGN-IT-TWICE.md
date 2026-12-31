# Design It Twice

Goal: 2 or more independent, radically different interface designs for 1 chosen deepening candidate (see [DEEPENING.md](DEEPENING.md)), each made under a different constraint, then a comparison and 1 recommendation. Based on "Design It Twice" (Ousterhout): your first idea is unlikely to be the best.

Done when your task result holds each design with its 5 output items, the comparison and your recommendation. You decide the constraints and the recommendation. Whoever gave you the task decides which design is built.

Uses the vocabulary in [SKILL.md](SKILL.md): **module**, **interface**, **seam**, **adapter**, **port**, **leverage**.

## Process

### 1. Frame the problem space

Before asking for workers, write an explanation of the problem space for the chosen candidate:

- The constraints any new interface would need to satisfy
- The dependencies it would rely on, and which category they fall into (see [DEEPENING.md](DEEPENING.md))
- A rough illustrative code sketch to ground the constraints, not a proposal, just a way to make the constraints concrete

Put this first in the message of Step 2.

### 2. Ask for workers

A **worker** is another agent that designs in parallel with you. Only whoever gave you the task can start one, so ask that party, once: 1 plain-text message that starts with `QUESTION:`, asks for 2 or more workers, gives your recommended number, and says where each worker delivers its design (for example 1 file path per worker). In a horch fleet that party is the orchestrator and the command is `horch tell orchestrator`. Each worker must produce a **radically different** interface for the deepened module.

Give each worker a separate technical brief (file paths, coupling details, dependency category from [DEEPENING.md](DEEPENING.md), what sits behind the seam). Put the briefs after the problem-space explanation of Step 1, 1 brief per worker. Each brief must make sense without that explanation. Give each worker a different design constraint. This rule is firm; the constraints are yours to choose. Pick ones that pull the designs apart for this candidate and leave out any that does not fit it. Starting points:

- "Minimize the interface: aim for 1–3 entry points max. Maximise leverage per entry point."
- "Maximise flexibility: support many use cases and extension."
- "Optimise for the most common caller: make the default case trivial."
- "Design around ports & adapters for cross-seam dependencies." Only when a dependency crosses the seam (categories 3 and 4).

Include the [SKILL.md](SKILL.md) vocabulary in the brief so each worker names things consistently with the architecture language. When the project has a domain glossary (for example `GLOSSARY.md` or `CONTEXT.md` at its root), include its terms too. This skill ships no glossary of its own.

Each worker outputs:

1. Interface (types, methods, params, plus invariants, ordering, error modes)
2. Usage example showing how callers use it
3. What the implementation hides behind the seam
4. Dependency strategy and adapters (see [DEEPENING.md](DEEPENING.md))
5. Trade-offs: where leverage is high, where it's thin

If the answer is no, if no answer has come when you are ready to design, or if there is nobody to ask, write the designs yourself, 1 after the other and each under its own constraint, before you compare them. Do not wait idle for an answer. Say in your result that 1 author wrote them all.

### 3. Present and compare

Before you compare, check that each design has all 5 output items of Step 2. Ask its worker for a missing item, or write it yourself if the worker is gone. Do not compare a design that lacks an item.

In your task result, present the designs sequentially, then compare them in prose. Contrast by **depth** (leverage at the interface), **locality** (where change concentrates), and **seam placement**.

After comparing, give your own recommendation: which design you think is strongest and why. If elements from different designs would combine well, propose a hybrid. Be opinionated: give a strong read, not a menu.
