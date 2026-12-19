# Root-cause session

## Method

Ask "why" about each answer, about 5 levels deep. Branch where more than 1
cause applies, and verify each link against evidence; do not invent links to
fill a chain. At each level, propose a remedy sized to that level: small for the first levels, a
team-process change at the last.

Do not stop at the first answer. The first answer is a symptom.
Do not blame a person. If an answer names someone, ask why the system let
that mistake through.

## Running the session

1. Gather the people affected by the failure.
2. State the failure in 1 sentence with facts: what, when, how long.
3. Ask the whys out loud and write each answer and its proof down.
4. Agree on a remedy per level, with an owner and a date.
5. Review the remedies at the next session.

## Example

Failure: password-reset emails stopped for 6 hours.

| Branch | Why | Remedy |
|---|---|---|
| Both | Why did emails stop? The email provider rejected the requests. | Restore sending and resend the lost emails. |
| Both | Why were they rejected? The API key had expired. | Renew the key and note its new expiry date. |
| Prevention | Why did it expire unnoticed? No alert watches key expiry. | Add an alert ahead of each key expiry. |
| Detection | Why did 6 hours pass? No check watches the email send rate. | Add a monitor on send rate that pages on a drop. |
| Both | Why were these checks missing? The release checklist has no step for external service health. | Add that step to the checklist and review it on a fixed schedule. |

Each branch ends at a team process. No person is blamed.
