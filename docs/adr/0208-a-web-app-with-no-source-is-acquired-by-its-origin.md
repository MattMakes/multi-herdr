# A web app with no source is acquired by its origin

`recreate acquire` with `--web` makes a task from an origin and no source.
The task starts with an empty inventory, an empty capability list and the
origins that the operator allowed. Before GATE 1, the controller adds each
capability from a recorded web capture of this task. Every other step
needs a task, and a live web app has no source to acquire.

## Consequences

- The capture and scenario commands load only the origins that the task
  allows. They refuse a task from source, which has no such list.
- A capability of such a task rests on a recorded capture, not on a claim
  of the controller.
