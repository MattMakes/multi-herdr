# A web app with no source is acquired by its origin

`recreate acquire <origin> --web --allow-origin <origin>` makes a task with no
source. The task has an empty inventory, an empty capability list with a
global unknown, and the allowed origins in `C/task.json`. Before GATE 1, the
controller adds each capability from a capture with the `curate` operation
`add`. Each capture must be a recorded `web-capture` of this task.

The reason: every other step needs a task, and a live web app has no source to
acquire.

## Consequences

- `web capture` and `web scenario` load only origins that the task allows.
  They refuse a task from source, which has no list.
- `web har` and `web bundle` work on both task kinds.
