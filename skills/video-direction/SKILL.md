---
name: video-direction
description: "Use when a video project starts - a launch film, product demo, CLI walkthrough, concept explainer or short social cut - and you must fix the creative direction before anyone storyboards, captures, animates or records audio. Writes BRIEF.md (audience, 1 takeaway, format, loaded taste notes) and DIRECTION.md (3 directions with rendered key frames and a chosen line, then the palette with WCAG AA contrast, type scale, motion grammar, audio mood at -14 LUFS), reusing MOTION.md or BRAND.md tokens when the project has them. Picks a narrative archetype from references/archetypes.md."
---

# Video Direction

Goal: make each creative decision that later phases obey once, and write
it down with a number, so that no later phase guesses.

Done when: `BRIEF.md` and `DIRECTION.md` are in the video project folder,
a `chosen:` line holds the pick, every "Direction checklist" line passes
and the hand-off is sent. Nothing is captured, animated or recorded
before that.

## Who and what

- Requester: who gave you this task. Ask once, with your recommendation,
  and end your turn. When the `horch` command exists, always ask with
  `horch tell orchestrator "QUESTION: <question>. Recommend: <pick>"`: a
  reply in your pane reaches nobody. Without `horch`, ask in your reply.
  With nobody to ask, record it and go on, but never pick.
  The operator is the human behind it, reached through the requester.
- Video project folder: the folder that will hold `timeline.json`. Paths
  here are relative to it. The producer (`video-produce`) writes
  `PRODUCTION.md` there, with the request and the `Format:` line.
- Later phases: `video-storyboard` writes the shots and `timeline.json`
  (plan gate: `check_timeline.py`), `video-capture` records and measures
  them (capture sidecar gate), and the critic of `video-qa` judges the
  rendered film.

## Order of work

1. Read `.video/NOTES.md` in the video project folder when it exists.
   It holds taste notes from earlier films. Follow them unless the brief
   says otherwise.
2. Read the request and the product. Run the product or read its README
   when you can. A direction for a product you did not see is a guess.
3. Look for existing tokens: `MOTION.md`, `BRAND.md`, a design-system
   token file, or brand colors in the product's CSS. Reuse them (see
   "Reuse existing tokens"): copy each value with its source file and
   token name.
4. Read `Format` from `PRODUCTION.md`: `short` or `long`. Write `BRIEF.md`.
   When `PRODUCTION.md` is missing or has no `Format:` line, do not guess:
   send `QUESTION:` to the requester with the target length and your
   recommended format, and stop before step 5.
5. Pick 1 archetype from `references/archetypes.md`. Its format label must
   match `Format`. Its duration range must contain the target duration.
6. Write 3 directions and render 1 key frame for each (see "Three
   directions"). Send the requester 1 message by `horch tell orchestrator`:
   the 3 names with 1 sentence each, the 3 PNG paths and your
   recommendation. End your turn. The requester picks 1. The pick arrives
   as a message that resumes you at step 7. Until then, do not pick, do
   not poll and do not start step 7. Write the pick as a `chosen:` line.
7. Write the rest of `DIRECTION.md` for the chosen direction.
8. Write the film's phone framing targets and the brand intro line (see
   "Phone framing and brand intro").
9. Check every "Direction checklist" line. Fix a value that fails, then
   hand off.

When blocked (no archetype fits, the product cannot be run or read, a
file is missing, no Chrome renders): try 1 other way. Then send 1
`QUESTION:` with what is missing, the nearest option and your
recommendation, and stop. Change an archetype's beats only when the
requester agrees, and write the change and its reason in `DIRECTION.md`.

## BRIEF.md

The brief answers "who watches, and what must they remember". Keep it
under 1 page. Required sections:

| Section | Rule |
|---|---|
| Audience | 1 named group with 1 sentence on what they know already. "Developers" is too wide. "Backend developers who run CI on every pull request" is correct. |
| Core takeaway | Exactly 1 sentence of 15 words or fewer. Every scene supports it or is cut. |
| Proof | 1 to 3 concrete facts the video shows (a number, a before/after, a live run). |
| Call to action | 1 action with 1 destination (a URL, a command, a store link). |
| Format | Write the line `Format: short` or `Format: long`, from `PRODUCTION.md`. Then give aspect, resolution, frame rate and target duration, from the table below. |
| Channel | Where the video plays (landing page hero, social feed, docs page, talk, YouTube video page). For `short`, it sets sound-off defaults and the safe zones: assume muted. For `long`, the film plays on a YouTube page with captions only and no voice-over. |
| Constraints | Brand rules, banned claims, legal text, deadlines. Write "none" when there are none. |
| Loaded notes | 1 line: `Loaded notes: .video/NOTES.md` when you read it, or `Loaded notes: none` when it does not exist. |

Format values. Use only these:

| Aspect | Resolution | Use |
|---|---|---|
| `16:9` | `1920x1080` | Web hero, docs, talks, video sites |
| `9:16` | `1080x1920` | Vertical social feeds and stories |
| `1:1` | `1080x1080` | Square feed posts |

- Frame rate: `30` fps for talking, UI capture and slides. `60` fps for
  fast motion, scrolling capture and cursor-heavy demos.
- Target duration, `short`: `15s`, `30s`, `60s` or `90s`. Pick the
  shortest one that holds the proof.
- Target duration, `long`: 180 s to 900 s, with aspect `16:9` only. Pick
  the shortest length that holds the proof and 3 chapters or more.
- A length from 91 s to 179 s fits neither format. Send the requester a
  `QUESTION:` to choose 90 s (`short`) or 180 s or more (`long`).
- A 2nd aspect is a later reframe of the master inside 1 format, not a 2nd
  direction. A short cut of a long film is a separate production with
  `Format: short`.

## DIRECTION.md

`DIRECTION.md` is a token sheet plus short reasons: values a checker or
a teammate can use without asking.

### Three directions

Show 3 different directions as real frames. You decide the 3. The
requester picks 1. Each is a different answer to "how should this
takeaway feel to this audience?" (both from `BRIEF.md`). A viewer must
tell them apart from the key frames alone: 3 palette swaps of 1 layout
is a weak set. Make 1 the safe choice for this brand and 1 a risk.

The plan gate reads this section. Write it in this exact form:

```markdown
## Directions

### D1: Calm drift
- Motion language: slow springs, long holds
- Material: paper cut-outs on a warm ground
- Depth: no
- Key frame: qa/directions/d1.png
- Palette: #F4F1EA #1D1F24 #E4572E
- Palette source: BRAND.md color tokens

### D2: ...
### D3: ...

chosen: D2
```

- 3 directions, headed `### D<n>: <name>`. The gate passes more: write
  more only when the requester asks.
- No 2 directions share both motion language and material. Change at
  least 1 of the 2.
- Exactly 1 direction has `Depth: yes` (parallax, layered planes, a
  camera move in space). The others have `Depth: no`. The gate enforces
  the count, so the requester always sees 1 option with depth.
- Each direction has its own key frame: a PNG under `qa/directions/`.
- The palette lists hex colors. The source names where they come from:
  a brand file and token, a page of the product site, or `new`.
- `chosen: D<n>` names 1 listed direction. Write it only after the
  requester picks.

Render a key frame: a PNG at the exact film resolution, from the browser
engine that renders the film's text, so the frame is honest about type
and color. Write 1 static HTML page per direction at the film size, for
example `directions/d1/index.html`, with the hook headline in that
direction's palette, type and material. Then screenshot it with headless
Chrome. The command is the current example. When a flag fails, check it
against `"$CHROME" --help` and keep the goal:

```bash
horch browser run-exclusive -- \
  "$CHROME" --headless=new --disable-gpu --hide-scrollbars \
  --disable-features=MacAppCodeSignClone \
  --window-size=1920,1080 --screenshot=qa/directions/d1.png \
  "file://$PWD/directions/d1/index.html"
```

`$CHROME` is `CHROME_PATH`, else `$(horch browser binary)`. Without `horch`,
use the machine's Chrome (macOS:
`/Applications/Google Chrome.app/Contents/MacOS/Google Chrome`) and omit
the first line, which lets 1 dedicated Chrome run at a time. The
`MacAppCodeSignClone` switch stops macOS Chrome from copying its app to
the disk at each start. Open each PNG and look at it before you send it.
The sections below describe the chosen direction only.

Write the Palette, Typography, Motion grammar and Audio mood sections of the chosen direction from `references/direction-tokens.md`.

### Archetype and beats

Name the archetype and copy its beat list with times scaled to the
target duration. For `short`: state the hook pattern you picked and the
first 3 s in 1 sentence: what moves, and what headline text lands. For
`long`: state the cold open and the first 30 s in 1 sentence each: what
moves, and how the first 30 s prove the promise of the title.

### Phone framing and brand intro

No shot list exists yet: `video-storyboard` writes it. Write a
`## Phone framing` section in `DIRECTION.md` with the targets of the whole
film, from "What the direction phase writes" in
[`references/phone-framing.md`](references/phone-framing.md):

- The minimum subject width, the minimum label height or the push-in that
  replaces it, the hero hold, and the menu and UI budget scaled to the
  target duration.
- `Brand intro:` the path of the approved intro, or `needed`. When it is
  `needed`, name it as its own unit in the hand-off, so the requester
  iterates it with the operator before episode production. A short opens
  on content: write `Brand intro: none (short)`.

These are targets, not measurements: the storyboard gate, the capture
sidecar gate and the critic measure each shot against them later.

## Reuse existing tokens

When the project has `MOTION.md`, `BRAND.md` or a design-token file, the
video uses those tokens first. The rules are in "Reuse existing tokens"
of `references/direction-tokens.md`.

## Direction checklist

Check each line before hand-off. Write each result in `DIRECTION.md`
under `## Checks`, for example
`- [x] Palette: 4 colors, text on background 17.0:1`.

- [ ] Audience is 1 named group. Takeaway is 1 sentence of 15 words or fewer.
- [ ] `BRIEF.md` has a `Format: short` or `Format: long` line. The archetype label matches it.
- [ ] Aspect and resolution are 1 row of the format table. Frame rate is 30 or 60 fps. A `long` film is `16:9`.
- [ ] `short`: target duration is 15 s, 30 s, 60 s or 90 s and inside the archetype range.
- [ ] `long`: target duration is 180 s to 900 s and inside the archetype range.
- [ ] Palette has 5 colors or fewer. Every text pair is 4.5:1 or more, with the ratio written.
- [ ] Typography has 2 families or fewer. Headline 64 px or more, body 36 px or more at 1080p.
- [ ] Motion grammar has 2 easing curves or fewer. Transitions are 250 ms to 450 ms.
- [ ] Audio mood names bpm, key, voice persona and voice WPM (`none` for `long`) and -14 LUFS.
- [ ] Every reused token names its source file.
- [ ] `short`: the first 3 s are described: what moves and what headline lands.
- [ ] `long`: the cold open and the first 30 s are described: what moves and how they prove the title's promise.
- [ ] 3 directions, exactly 1 with depth, each with a key frame PNG and a palette source. 1 `chosen:` line.
- [ ] `BRIEF.md` has a `Loaded notes:` line.
- [ ] `## Phone framing` gives the film's subject width, label height or push-in, menu and UI budget and hero hold, each inside its range in `references/phone-framing.md`, and a `Brand intro:` line.

## Hand-off

Send the hand-off to the requester (`horch tell orchestrator`), who
queues the storyboard phase (`video-storyboard`). Send the paths of `BRIEF.md` and `DIRECTION.md`, the
archetype name, a brand intro marked `needed`, and any open risk (a product
feature that is not ready to capture, a missing brand file). Do not write
`timeline.json`: `video-storyboard` owns it.
