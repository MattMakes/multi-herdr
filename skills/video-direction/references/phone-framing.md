# Phone framing, proof, hero, and brand intro

Goal: a viewer on a phone, who sees the frame 360 px high and has no team
context, understands the subject and the claim of every shot.

Words: a plate is the base footage of a scene. The hero is the 1 payoff
moment of the film. The critic is the reviewer of `video-qa`. The operator
is the human who approves the film: reach the operator through whoever
gave you the task.

## What the direction phase writes

The direction phase has no shot list. It writes these film targets in the
`## Phone framing` section of `DIRECTION.md`, and no `timeline.json`
field:

- minimum subject width: 100 px or more at 1080p
- minimum important label: 10 px high or more in a 360 px-high view, or a
  `1.5` to `1.6` push-in
- menu and UI budget: 8 s per 80 s of film, scaled to the target duration
- hero hold: 2 s to 2.5 s
- the `Brand intro:` line (see "Use the brand intro")

The sections below hold the reason for each target and how the later
phases meet and measure it. The storyboard phase (`video-storyboard`)
writes the timeline fields. The capture phase (`video-capture`) writes
the sidecar and stages the takes.

## Frame for a phone

- Keep the main subject 100 px to 120 px wide or larger at 1080p. Record
  the measured width in capture sidecar `pixel_facts.subject_width_px`.
  The capture sidecar gate and the critic check this value.
- The viewer must find the subject within 1 s after each cut. The critic
  checks this rule.
- When a plate is too wide, the storyboard adds `reframe` to the timeline
  scene. Use a `1.5` to `1.6` scale when that range gives a clear phone
  frame.
- Keep each important UI label at least 10 px high in a 360 px-high view.
  If it is smaller, use a `1.5` to `1.6` push-in on the important control.
  The critic checks the rendered label and push-in.
- Keep all menu and UI footage at 8 s or less in an 80 s film. Scale this
  limit in proportion to the target duration. `check_timeline.py` checks
  this limit.

The storyboard gate checks `reframe` values in `timeline.json`. The capture
sidecar gate checks measured pixels. The critic checks what the rendered
frame communicates to a viewer. The fields `reframe` and `gauge_inset` are
defined in `references/scene-fields.md` of `video-storyboard`.

Capture phase: stage a new take when the subject, action, or UI is weak.
Change the camera distance and product state for the shot. Do not use an
edit to rescue a weak take.

## Prove the hook and each claim

The first shot must prove the hook line in the first 2 s. Each short has its
own hook line and its own proof shot. Do not reuse a hook that its first shot
does not prove. The critic checks each hook.

Show each caption claim on screen during the caption. For a stat change, the
storyboard uses `gauge_inset` so the viewer can see the value change.

## Place the hero

Use 1 hero moment. Put it last in the content and on the largest music lift.
After the payoff, hold the hero for 2 s to 2.5 s. Put the CTA or end card
after this hold. The critic checks the hero order, music lift, and hold.

## Use the brand intro

This section is the 1 home of the brand intro rules. Build the brand intro
as its own small unit. It is iterated with the operator before episode
production starts.

- Keep the intro from 5 s to 6 s.
- Use the same intro in every long video in the series.
- In a long video the intro follows the cold open. It comes first only
  when the operator approves that format. The first content shot must
  still prove the content hook.
- Open each short on content. Show logos only at the end of a short.

The critic checks the intro duration, long-video consistency, and short open.
