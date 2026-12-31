# Brief template

Copy the block below to the plan folder of the run as `brief.md`. Replace each `<slot>`. Write
"none" in a slot that has no value. Keep the operator's words in "Operator request" unchanged.

```markdown
# Overhaul brief: <game name>

## Game

- Path: <absolute path of the game>
- Engine and version: <engine>
- Genre, and incremental or not: <genre>
- Build and start command: <command, or "not found">
- Base branch and run branch: <branches>

## Operator request

<the message of the operator, word for word>

## Goal

- Player result (Q2): <demo and full game, with the length of each, in proportion to the content of the game>
- Must change (Q1): <list>
- Must stay (Q1): <list>
- Features the operator named: <list>
- Remove, only what the operator named: <list>
- Count of juice ideas: <count; default 5 to 10>
- Count of new features: <count; default 3 or more>

## Look and sound

- Q1 changes the look, so stage 2 writes `design/look.md`: <yes or no>
- The brief names sound, so stage 2 writes `design/sound.md`: <yes or no>
- Style direction: <direction, or "the style the game has">
- Reference images, for direction only: <paths>
- Art families, 1 worker for each: <list>
- Music and sound effects: <list>

## Limits

- Platforms and screen sizes (Q3): <list>
- Input devices: <list>
- Pool and top-tier seats: <limit>
- Files and systems that nobody may change: <list>
- Originality: take principles from other games. Copy no name, character, art, music, level or look.

## Fixed rules

- 1 run and 1 branch. No phase 2. Do not cut the game back.
- Each juice idea and each feature serves the primary kind of fun: <"stage 1 decides", then the kind>.
- Feedback during play reads without words. Text that is the game stays. Menu items: 1 to 3 short words as a starting point.
- No placeholder stays: each line of `review/gaps.md` ends in `state: open` or `state: closed by <ticket>`.
- Test levers use the game's own rules, duplicate no rule, and are in no export.
- A balance claim needs a simulation or a bot run.

## Outputs

| Stage | File |
|---|---|
| 1 Review | `review/gameplay.md`, `review/gaps.md`, `review/fun.md` |
| 2 Design | `design/juice.md`, `design/look.md` (when its line above is yes), `design/sound.md` (when its line above is yes), `spec.md` |
| 3 Balance proof | `balance/report.md` |
| 4 Tickets | `tickets/MAP.md` |
| 5 Build | commits on the run branch |
| 6 Playtest proof | `playtest/report.md`, `playtest/review.md` |

## Assumptions

| # | Question | Answer | Confirmed by the operator |
|---|---|---|---|
| Q1 | What changes and what stays | <answer> | <yes or no> |
| Q2 | What the player gets | <answer> | <yes or no> |
| Q3 | Limits | <answer> | <yes or no> |
```
