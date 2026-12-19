# Browser agent actions

Open this file only if the user's goal is AI assistants inside a browser doing jobs
on the site.

## Declared agent actions

WebMCP is a draft of the W3C Web Machine Learning Community Group that lets a
page declare actions for browser agents. Support differs by browser and
build: check the current state for each browser the target users run, and
record the browser and build in the report. WebMCP markup is optional and
does not score unless the owner names a target browser that requires it.
The checks below help any agent that operates the page like a person.

## Flow audit

1. Pick the flows with high value for the business (for example: book,
   buy, request a quote, subscribe, contact).
2. Map each flow: entry page, each step, the success state.
3. For each form, note if it is a native HTML `<form>` or a form built by
   scripts.
4. For each agent test, record the browser name, build number and the
   feature flags that were on.

Flow table:

| Flow | Found | Started | Finished | Stopped at step | Browser build and flags |
| --- | --- | --- | --- | --- | --- |
| Book appointment | yes | yes | no | 3: date picker | <build>, <flags> |

If the tested build does not have the needed feature, write `unsupported
build` in the row. That is not a site failure.

## Safe testing of flows with side effects

Reservations, orders, account creation and outgoing messages change the world. For such
flows:

- Offer a choice: an isolated pre-production clone that the owner approves,
  or a partial run on production that stops before the first step with a
  side effect.
- A dummy login or a stop before the last screen is not safe by itself: an
  earlier step can hold a slot, create an account or send a message. Before
  a production run, confirm for each step that it changes nothing, from the
  owner or from the request the step sends. Stop before the first step you
  cannot confirm.
- Get a clear yes from the orchestrator before a run that would really finish
  the job in production or transmit someone's personal details. That yes
  covers one named run only.

Example: someone wants an agent to reserve a genuine dentist slot on the
public site. Send the orchestrator the 2 choices and ask which to take. Book
nothing until the orchestrator confirms consent to a live booking.

## Forms that agents can operate

- Use a native HTML `<form>` with a submit button whose text names the action.
- Each field has a `<label>` and a `name`.
- Use native validation (`required`, `type`, `pattern`, `min`, `max`).
- Keep the main steps in the raw HTML, not only in script-built widgets.

## Implementation notes for actions that change data

State all of these in the recommendation:

- The server still validates every input.
- The server still checks authorization.
- The server blocks duplicate submits (for example with an idempotency key).
- The human confirms before the final submit.
- A form that looks complete is not proof that an agent can finish the flow.
  Test the flow end to end.

## Friction map

One row per step of each flow:

| Flow | Step | Friction for agents | Options that keep the control | Owner decision |
| --- | --- | --- | --- | --- |
| Newsletter | 1 | Bot challenge shown before the email field | Challenge only on suspicious traffic. Guest path with rate limits. Move the challenge after the email field with server-side scoring | pending |
| Checkout | 1 | Account required before the first step | Guest checkout with rate limits. Delegated sign-in | pending |

Rules:

- Never advise removing a bot challenge or a login requirement outright.
- List alternatives under which spam defence and sign-in checks survive, and
  let the owner pick.
