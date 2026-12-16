# Team kinds

## Classifying a team

Classify by the team's primary mission and the reason its boundary exists.
Ask all these questions. More than 1 can be a yes, since a specialist part
can deliver value or expose an API: then the reason for the boundary decides.
Do not guess: if you lack the facts, ask what the team produces, who consumes
it, and the route by which work arrives.

1. Does the team move a piece of business value for its own users all the
   way from the first idea to a live release?
   A yes gives `stream-aligned`.
2. Does its output reach other teams as a self-service product or an API?
   Yes: `platform`.
   Caveat: if consumers must file tickets and attend meetings to get
   anything, the team is a ticket queue for shared services. Call it a
   misfit and plan a conversion (see below).
3. Is its main output other teams gaining a skill, through engagements that
   end?
   Yes: `enabling`.
   Caveat: an engagement with no end is a hidden dependency, not enabling.
4. Is it responsible for a part where scarce specialist knowledge is truly
   needed?
   Yes: `complicated-subsystem`.
   Caveat: if ordinary engineers could own the part, it is a component team.
   It should be merged into the streams that use it.
5. All no: the team is left over from coordination work. Plan to convert or
   dissolve it.

### Example: a "platform" that runs on tickets

The ops group calls itself the platform. Getting a new message queue takes
a ticket and roughly 2 weeks.

Answer: this is not a platform. It is a ticket queue for shared services.
Find which requests come in most often and make those self-service first.
Add a product manager who treats stream teams as customers.

## Stream-aligned

- The default kind. Aim for roughly 6 to 9 stream teams per team of any
  other kind.
- Every skill the stream needs sits inside the team. Size about 5 to 9
  people.
- The team runs what it builds, on-call included, and releases without
  passing work to anyone.
- Track how often it deploys, how long a change takes to reach production, how often a change fails,
  time to restore service, and a regular team health check.
- Warning signs:
  - finished work goes to a separate ops or test group
  - the team owns too many domains
  - nobody on the team can debug production
  - people outside the team push items straight into its backlog

## Enabling

- Size: 2 to 5 experienced coaches.
- Researches practices ahead of stream demand.
- Coaches by pairing and brief engagements inside the stream team's actual
  work. Leaves on a date agreed in advance.
- Success: weeks after the coaches leave, the stream team does the practice
  without help. Ticket counts and code written by coaches do not count.
- Warning signs:
  - engagements with no end
  - coaches doing the work instead of teaching it
  - publishing standards that no team asked for
  - becoming a gate that must approve work

## Complicated-subsystem

- Rare. Most organizations need 0 or 1.
- A few real specialists, plus engineers who make their output easy to
  consume.
- Wraps the difficult part in the simplest possible interface, so a
  consumer can integrate in a few days.
- Always ask: could a stream team own this part instead?
- Warning signs:
  - scope grows to swallow every hard problem
  - only 1 or 2 people understand the part
  - the team exists because a technology is in fashion

## Platform

- An internal product. Its customers are the stream teams.
- Self-service, with documentation and onboarding. A dedicated product
  manager. A public roadmap, service-level targets and a deprecation policy.
- Start with the thinnest viable platform. It can be just a wiki page that
  lists vetted services, with notes on usage.
- Success: teams adopt it by choice. Streams get to their first deployment,
  or a fresh environment, sooner. Developer survey results improve. Each
  stream has fewer tools to learn.
- Warning signs:
  - mandated use
  - a renamed ticket queue
  - a long build with no research into what users need
  - a scope that tries to meet every need

## Converting a team to another kind

| From | Conversion |
|---|---|
| Component team | Use recent tickets and commits to find which streams it serves. Place each person individually, not the team as a block. Give the component 1 owner, move it into the platform, or retire it. Run a handover with a date. Expect cross-team tickets about it to drop close to 0. |
| Operations team | Put each repeated request in 1 of 3 buckets: automate it, teach the streams to do it, or stop doing it. Make the 2 or 3 most common requests self-service before the queue closes. Move on-call to the streams, with coaching. Give the team a product manager. |
| Central test group | Embed testers into the streams. Form a temporary enabling group to coach test practice. |
| Design approval board | Replace it with a small enabling group, staffed part time, which also advises on team boundaries. |
