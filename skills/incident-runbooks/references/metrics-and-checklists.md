# Incident metrics and checklists

## Metrics

Targets are **example policy**.

| Metric | Definition | Example target | Trend note |
|---|---|---|---|
| Mean time to resolve (MTTR) | Average time from start of impact to full recovery | SEV1 under 1 hour, SEV2 under 4 hours | Look at the trend per quarter, a single long incident skews the mean |
| Mean time to detect (MTTD) | Average time from start of impact to the first alert or report | Under 5 minutes for SEV1 and SEV2 | A rise points to missing or noisy alerts |
| Mean time to acknowledge (MTTA) | Average time from page to acknowledgement | Under 5 minutes | A rise points to on-call load or bad routing |
| Incident count | Incidents per week or month, split by tier | No fixed target | Watch for growth in SEV1 and SEV2 |
| Action item completion | Share of review action items closed by their due date | Above 90% | A fall means reviews do not lead to change |
| Repeat root cause rate | Share of incidents whose root cause was seen before | Under 10% | A rise means fixes did not stick |

## Checklists

### Process setup

- [ ] Severity tiers defined and published
- [ ] Escalation plan with contacts and time-based steps
- [ ] On-call rotation with secondary and health limits
- [ ] Paging and notification policy configured
- [ ] Incident room procedure and 4 roles defined
- [ ] Status update template
- [ ] Security incident response path documented
- [ ] Post-incident review template
- [ ] Review deadlines per tier
- [ ] Incident metrics reported on a fixed schedule
- [ ] Runbooks for the main services

### Each incident

- [ ] Tier set and commander named
- [ ] Security signs checked, security path used when needed
- [ ] Room opened (SEV1, or SEV2 on request)
- [ ] Status updates on the tier interval, UTC with dates
- [ ] Every production change approved and logged
- [ ] Evidence kept before destructive recovery
- [ ] Recovery and, if needed, containment verified before close
- [ ] Review scheduled within the tier deadline
- [ ] Action items in the tracker with owners and due dates

### Compliance evidence

- [ ] Written incident response policy with an owner and a review date
- [ ] Record of each incident: tier, timeline, impact, resolution
- [ ] Records of notifications to customers or regulators where required
- [ ] Completed reviews for each required incident
- [ ] Action item tracking with closure evidence
- [ ] Metrics reports kept over time
- [ ] Proof that on-call staff were trained on the process
- [ ] Yearly review of the policy

## Gap list

When the user describes what they have, mark each item with 1 status:

- `Met`: the user says it exists.
- `Missing`: the user says it does not exist.
- `Unverified`: the user did not mention it. List it as an open question
  for the orchestrator, not as a gap.
- `Not applicable`: the user says it does not apply to them, with the reason.

List every `Missing` item as a gap with a short next step.

Example: the team owns tiers and a pager rota. It has no template for
reviews, and it measures nothing.

- Met: severity tiers, on-call rotation.
- Missing and listed as gaps: the post-incident review template, metrics
  reporting, metrics reports kept over time.
- Unverified and listed as open questions: review deadlines, completed
  reviews, and every other item they did not mention.

End every gap list with this note: "This list guides you. It is neither an audit nor legal advice.
Check your obligations with your compliance or legal team."
