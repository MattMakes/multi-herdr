# An agy model id is checked against `agy models` before the launch

agy takes an unknown `--model` without an error and runs its own default
model and effort. horch then reported a model that the pane did not run.
So the google quota probe also runs `agy models`, and `routing::decision::decide`
checks the teammate's model id against that list before it looks at quota.

## Consequences

- The list is kept in `PoolReading.models` of the `google` pool in the quota
  file under the state root. It is as fresh as the last quota probe. A
  spawn runs `agy models` only to learn if agy has a login (ADR 0067), and it
  does not use that list.
- An id that is not in the list makes the pool `broken` for that teammate,
  with the reason "agy has no model <id>: agy models does not list it". The
  usual rule then applies: the first usable fallback (`SUBSTITUTED:`), or
  `REFUSED:`, or `--force`. An operator `--model` is exact, so it is refused.
- When `agy models` fails, the reading holds no list. The spawn goes ahead and
  its decision line carries 1 `NOTE:` that the model was not checked.
- A teammate states an id that `agy models` lists, such as
  `gemini-4-neon-medium`, and still sets `effort`. The id carries an effort,
  and `--effort` sets the one that runs.
