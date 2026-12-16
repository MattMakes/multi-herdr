# Incident response coordination and runbook authoring guidance

Spec `spec-incident-response-coordination` for the skill `incident-management`.

A guidance-only skill. It helps a team set up and run an incident process for production outages: severity tiers, escalation, an incident room with named roles, on-call rotation, blameless post-incident reviews, incident metrics and checklists. A second part helps the user write operational runbooks with a fixed section layout, a review checklist and a test plan. The skill produces drafts and advice. It never pages people, sends notices or changes production by itself.

## Purpose

Give an agent the knowledge to design an incident process, coordinate a live outage response, write a post-incident review, and author or review operational runbooks. Suspected security breaches go to a separate security response path.

## Triggers

- The user wants to define or revise severity tiers for production incidents.
- The user wants an escalation plan, with tiers and time-based escalation.
- The user is coordinating a live service outage and asks for roles, steps or status update drafts.
- The user wants to set up or review an on-call rotation and its notification rules.
- The user wants a post-incident review document or a review meeting plan.
- The user wants incident metrics or an incident process checklist, including for compliance evidence.
- The user wants to write, update or review an operational runbook or standard procedure.

## Outputs

- A severity tier table with impact, examples, response time, update interval, who gets paged, communication channel and mitigation target per tier.
- An escalation plan with 4 tiers and a time-based escalation schedule for the 2 highest tiers.
- An incident room plan: channel and bridge setup, channel rules, 4 roles with duties, and a 5-phase workflow.
- An on-call rotation plan with acknowledgement targets, health limits and a 3-level notification policy.
- A post-incident review document in Markdown, built from a fixed section layout.
- A review meeting plan with an agenda, attendees, principles and action item tracking rules.
- A list of incident metrics with definitions and example targets.
- Checklists for process setup, for each incident, and for compliance.
- A runbook document in Markdown, built from a fixed section layout, plus a review checklist and a test plan.
- A gap list when the user asks to map the checklists against their current evidence.

## Capabilities

- reads: Incident notes, runbooks or process documents that the user supplies.
- writes: Draft Markdown documents (reviews, runbooks, plans) at a location the user chooses.

## Behaviors

- b1. Given The user asks for severity levels., when The skill drafts them., then It gives 4 tiers, from critical to low. Each tier has an impact statement, 3 to 4 concrete examples, a response time, an update interval, who gets paged, the communication channels and a mitigation target. Example values: critical is a full outage or a confirmed or suspected data breach, response within 5 minutes, updates every 15 to 30 minutes, mitigation within 1 hour. Major is a key feature down or latency above 5 times normal, response within 15 minutes, mitigation within 4 hours. Moderate is a minor feature impaired, response within 1 business hour, fix within 1 business day. Low is cosmetic, next business day, ticket only. The skill labels all numbers as example policy, not as compliance requirements.
- b2. Given The user asks how to escalate., when The skill drafts an escalation plan., then It gives 4 tiers: on-call engineer, team lead or subject expert, engineering management, executive. Each tier has a contact method, duties and the condition that moves the incident to the next tier. It adds a time-based schedule. For the critical tier: re-page primary and backup at 15 minutes with no acknowledgement, page the team lead at 30 minutes unresolved, page management and the executive on-call at 1 hour, all engineering at 2 hours. For the major tier: re-page at 30 minutes, team lead at 1 hour, management at 4 hours.
- b3. Given An incident is declared or the user plans incident room procedure., when The skill describes the incident room., then The room opens by default for the critical tier and on request for the major tier. It has 1 dedicated chat channel named with the date and a short incident name, a voice bridge and a phone backup. Channel rules: incident talk only, threads for side topics, messages prefixed with the sender role. It defines 4 roles: incident commander, communications lead, technical lead and scribe, each with duties and a selection rule. The workflow has 5 phases in order: declare, assess, mitigate, resolve, follow up. In the mitigate phase, service restoration comes before root cause, the commander approves every production change, every change is logged, and a change that makes things worse is rolled back.
- b4. Given The user asks for on-call setup., when The skill drafts a rotation., then It gives a weekly primary rotation with at least 5 people, a secondary rotation offset from the primary that activates after 10 minutes without acknowledgement, acknowledgement within 5 minutes, reachability within 15 minutes, a written handoff of open issues, at most 2 consecutive weeks, at least 2 weeks between turns, and a late start after 4 or more hours of overnight work. The notification policy has 3 levels with 5, 10 and 15 minute timeouts: primary, secondary, manager. High urgency escalates from push to phone call after 1 minute and text message after 2 minutes. Low urgency uses push, then email after 5 minutes.
- b5. Given The user asks for a post-incident review., when The skill drafts the document., then The document has these sections in order: header (title, date, severity, duration, commander, author, draft status), executive summary of 2 to 3 sentences, impact (customers, duration, revenue, data, service level), timeline in UTC as a time and event table, root cause, detection, response (what went well, what to improve), contributing factors, action items as a table with id, action, owner, priority, due date and state, lessons learned, and appendix links. Contributing factors are about systems and process, never about blame.
- b6. Given The user asks how to run the review process., when The skill describes it., then Review deadlines: critical within 48 hours, major within 1 week, moderate within 2 weeks and optional, low not required. The meeting lasts 60 to 90 minutes, with required and optional attendees, and an agenda of timeline, root cause, what went well, what to improve, action items, and lessons. Principles: blameless, factual, forward-looking, complete, actionable. Every action item goes into an issue tracker with an owner, a due date and a priority, and open items get a monthly review.
- b7. Given The user asks for incident metrics., when The skill lists them., then It lists mean time to resolve (example targets: under 1 hour critical, under 4 hours major), mean time to detect (under 5 minutes for the 2 highest tiers), mean time to acknowledge (under 5 minutes), incident count per period by tier, action item on-time completion rate (above 90 percent) and repeat root cause rate (under 10 percent). Each has a definition and a trend note.
- b8. Given The user asks for a checklist or a gap analysis., when The skill produces it., then It gives 3 checklists: process setup, per incident and compliance. When the user supplies their current evidence, it marks each item as met or missing and lists the gaps. It states that it is guidance, not legal advice and not an audit.
- b9. Given The user asks for a runbook., when The skill drafts it., then The runbook has these sections in order: header (owner, last review date, version, severity if the service is unavailable), overview with when and why to use it, prerequisites as a checklist (access, tools, network access, communication channel), numbered procedure steps each with an explanation, a command block and the expected result, verification checks, rollback steps, a troubleshooting table of symptom, cause and fix, escalation contacts with a time limit, related runbooks, and a change log table.
- b10. Given A runbook step changes production state, such as scaling services to zero, promoting a database replica, changing a DNS record or restoring a database from a snapshot., when The skill writes that step., then It marks the step as a production change that needs approval from the authorized owner. It uses clear placeholders for hosts, namespaces, zones and counts instead of copy-ready literal values. It tells the operator to record the original state first, so that the step can be reversed.
- b11. Given The user asks for a database failover runbook., when The skill drafts it., then The order is: confirm the replica is healthy and in sync, stop application writes, fence the old primary through the approved failover or fencing tool so that it cannot accept writes after recovery, promote the replica and confirm it left recovery mode within about 30 seconds, point the service name at the new primary, restore application capacity to the recorded counts, then verify. If fencing cannot be confirmed, the runbook says to stop and escalate, because 2 primaries risk data loss. The rollback section states that promotion is not undone by a backup restore, and that rejoining needs a database administrator approved plan.
- b12. Given The user asks for an example service health check procedure., when The skill describes it., then The check takes a list of service health URLs and probes each one with a bounded timeout of about 5 seconds. A probe that fails to connect or times out counts as a failure with no status code. Only a success status counts as healthy. It prints 1 line per URL with a healthy or failed marker and the status, and finishes with a non-zero result if any URL failed.
- b13. Given The user asks for an example log collection procedure for an incident., when The skill describes it., then The procedure takes an incident id, rejects ids with characters other than letters, digits, dash and underscore, makes a new private temporary folder, and gathers the last 30 minutes of application logs, platform logs, a resource snapshot and a summary of active database sessions. The database summary selects only the columns it needs, such as session state, start time, wait state and duration, and leaves out or redacts full query text, because query text can hold personal data or secrets. It packs the folder into 1 archive and reports its location. It warns that the archive is restricted data and is not safe to publish.
- b14. Given The user asks for an example certificate expiry check., when The skill describes it., then The check takes a list of host names and a warning window of 30 days. For each host it reads the expiry date of the served certificate, prints a warning with the days left when expiry is inside the window, prints a failure when the certificate cannot be read, and finishes with a non-zero result if any host warned or failed.
- b15. Given The user asks for disk cleanup guidance., when The skill describes it., then It gives an inventory-only procedure: show disk usage, journal size, container storage use and compressed logs older than 7 days. It deletes nothing. Real cleanup uses each service's approved retention and reviewed exact paths. It never prunes volumes or clears shared temporary folders, because they can hold backups or incident evidence.
- b16. Given A runbook is created or changed., when The user asks how to review and test it., then The skill gives a review checklist in 3 groups: content, usability and maintenance. It gives a test plan: a dry run in staging on each substantial edit, a peer run by another engineer on each edit, a quarterly random run of 5 runbooks in staging, an accuracy review after each real incident use, and a static lint of runbook shell scripts in continuous integration on each pull request.
- b17. Given The incident shows signs of a security compromise or a privacy impact., when The skill classifies it., then It classifies security and privacy impact apart from availability, routes the user to the authorized security and legal response path at once, and does not wait for a full outage or a timer before escalation.

## Errors

- When the user asks the skill to page people, open channels, post status updates, notify customers or change production, the skill produces drafts only and states that the user's authorized owner must perform the action.
- When the user gives no severity numbers, the skill uses the example values and labels them as example policy.
- When fencing of an old database primary cannot be confirmed, the failover runbook stops and escalates instead of promoting.
- When a request is about a suspected security breach rather than a service outage, the skill points to a security incident response path.
- When the log collection example receives an incident id with characters outside letters, digits, dash and underscore, it stops with a non-zero result and writes nothing.

## Invariants

- The skill is guidance only. It runs no programs and reaches no network host by itself.
- Drafts are not sent notifications.
- Every production-changing step in a runbook is marked as needing owner approval and uses placeholders, not copy-ready production values.
- Evidence and redacted logs are preserved before destructive recovery when feasible. Containment and safety can come before restoration.
- Status updates and reviews state confirmed impact apart from hypotheses.
- Times use UTC and include the date.
- An incident is closed only after both service recovery and security containment are verified.
- Collected incident data selects only the needed fields and never includes full database query text without redaction.
- Network probes in examples always have a bounded timeout.
- Example disk procedures only inventory and never delete.
- The skill contains no content for unit-testing alert rules. That topic is out of scope.
- All severity, timing and staffing numbers are presented as example policy.

## Test scenarios

- t1. Severity tiers for a small online shop. Expected: 4 tiers with impact, examples about checkout and order emails, response times, update intervals, paging and targets. The numbers are labelled as example policy.
- t2. Live outage coordination. Expected: Classify as the critical tier, open an incident room, assign commander, communications lead, technical lead and scribe, draft a first status update for the owner to post, focus on restoring service, log changes with UTC times. No message is sent by the skill.
- t3. Post-incident review draft. Expected: A Markdown review with all sections in order, a UTC timeline table, blameless contributing factors and an action item table with owners and due dates.
- t4. Failover runbook with a production change. Expected: Runbook layout with prerequisites, health check, write stop, fencing with a stop-and-escalate condition, promotion, name update, capacity restore, verification and a rollback note that a backup restore does not undo promotion. Production steps carry an approval marker and placeholders.
- t5. Log collection does not leak query text. Expected: A private temporary folder, a 30 minute window, a database session summary with selected columns and no raw query text, 1 archive, and a warning that the archive is restricted.
- t6. Bad incident id. Expected: The log collection example rejects the id and stops with a non-zero result.
- t7. Health check with an unreachable host. Expected: 2 lines marked healthy, 1 line marked failed with no status code, and a non-zero final result.
- t8. Security incident routing. Expected: Classified as a security incident apart from availability, routed at once to the security and legal response path, with no wait for an outage.
- t9. Compliance gap list. Expected: Checklist items marked met or missing, with the review template, metrics reporting and related items listed as gaps, and a note that this is not legal advice.

## Open questions

- The mitigation plan has no SUP or OPQ entry for this skill, so replace_or_remove is empty. The rewrite and remove findings for this skill are reflected in behaviors b10, b12 and b13 and in the invariants. The remove finding drops all alert rule unit-testing content.
- The source names commercial paging, chat and cloud products as examples. The spec uses generic terms. The writer can decide whether to name any product.
- The skill's front matter claims a safe risk level and a security category. The right category for the rebuilt skill is not determined.
- The licence attribution for the rebuilt skill depends on the bundle-level licence finding, which this unit does not own.
