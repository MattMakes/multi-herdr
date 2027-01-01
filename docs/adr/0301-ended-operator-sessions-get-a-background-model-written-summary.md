# Ended operator sessions get a background model-written summary

The work journal shows 1 line for each operator session. The first prompt alone often
does not say what the session did. horch asks `claude --model haiku` for 1 line when
an operator session ends, on the operator's subscription login.

The call runs only in the telemetry collector, on 1 background thread
(`telemetry/summarize.rs`). A hook never runs it, so the exit of a harness session
stays instant. The collector checks at most once a minute for operator sessions that
ended in the last 7 days and have no line in `journal-summaries-YYYY-MM.jsonl`. It
puts them, newest first, on a bounded channel with `try_send`, so a tick never waits.
The thread runs at most 1 child at a time.

The child is `claude_bin()` of `RuntimeContext` with `-p --model haiku
--setting-sources "" --tools ""`, and `--no-session-persistence` when `claude --help`
names it. `runtime::process::scrub_child_env` removes `ANTHROPIC_API_KEY`, and
`HORCH_HOOK_SKIP=1` stops a hook from recording the call. It runs in a new empty temp
dir and is killed after 30 s. Its input is a digest of at most 8 KiB: the first
prompt, later prompts, tool names and the final answer, read from the transcript, or
from the hook prompt previews and tool names when no transcript is found. The answer
becomes 1 line of at most 160 characters with no control character.

## Consequences

- Each ended operator session costs 1 short haiku call on the operator's
  subscription. horch never uses an API key for it.
- A failure of any kind writes 1 `status: "failed"` line. The session is never asked
  again, and the journal shows its first prompt.
- A session with no prompt to read gets a `failed` line without a model call.
- Until the line exists, the journal shows the first prompt with `summary_source`
  `pending`.
