# Layered architecture advisor built on inward-only dependencies

Spec `spec-layered-dependency-review` for the skill `clean-architecture`.

A guidance skill that helps an agent design, place and review code in a layered system. Business policy sits at the center, delivery and storage sit at the edge, and every compile-time reference must aim toward the center. The skill rates a codebase on seven yes/no checks, maps the count to a 0 to 10 grade, and names the fix for each failed check. Supporting topics are component grouping and coupling metrics, the five SOLID class-design principles, and how to draw and cross boundaries.

## Purpose

Give an agent a repeatable way to decide which layer a piece of code belongs in, to keep core business policy free of frameworks, databases and transport details, and to score an existing design against a fixed checklist with concrete remedies.

## Triggers

- The user asks where business logic should live, or which layer a class or module belongs to.
- The user wants to isolate core rules from a database, a web framework, a queue or another piece of infrastructure.
- The user names a layered style such as hexagonal (ports and adapters), onion or a layout that shows the business domain at the top level.
- The user wants to replace a framework or data store with little rework, or asks whether the framework should call application code or the other way round.
- The user asks for module or component boundaries, or wants a review of how dependencies flow between parts of a system.

## Outputs

- A grade from 0 to 10, the list of failed checks, and for each failed check the specific dependency to invert or the code to move.
- Placement advice: which layer a given piece of code belongs in, and the reason.
- Refactoring steps that turn an outward reference into an inner-layer interface plus an outer-layer implementation wired at startup.
- Component-level advice: how to group classes, how to remove cycles, and computed stability, abstractness and distance values when the user supplies dependency counts.

## Capabilities

- reads: Source files and design notes in the user's project that the user asks the agent to review.

## Behaviors

- b1. Given A system is described as rings. The center ring holds enterprise rules, the next ring holds application operations, the third ring holds translators, and the outer ring holds frameworks, drivers and tools., when The agent judges whether a reference between two pieces of code is allowed., then The agent allows a reference only when it targets the same ring or a ring closer to the center. Code in an inner ring must not name anything declared in an outer ring, including types, functions, variables or wire formats. The agent states that four rings is common but not fixed.
- b2. Given Runtime calls must travel outward, for example when an application operation needs to hand its result to a display formatter., when The agent explains how to keep compile-time references aimed inward., then The agent tells the user to declare an interface in the inner ring and implement it in the outer ring. The agent states that the direction of runtime calls and the direction of source references are separate, and only the second one is constrained.
- b3. Given Data must move from one ring to another., when The agent advises on the shape of that data., then The agent requires plain data carriers, simple values or domain events shaped for the convenience of the inner ring. The agent rejects persistence-mapped records, framework request or response objects and third-party library types as boundary payloads. Untyped maps are acceptable in dynamic languages, but the agent prefers typed carriers in statically typed ones.
- b4. Given The agent finds an inner-ring reference to a concrete outer-ring class., when The user asks how to repair it., then The agent gives four steps in this order. First, name the concrete outer thing that is referenced. Second, write an interface in the inner ring that expresses what the inner code needs. Third, move the concrete code outward so that it implements that interface. Fourth, construct and inject the concrete code in the startup entry point.
- b5. Given The user is deciding what goes in an enterprise rule object and what goes in an application operation., when The agent classifies a rule., then The agent puts rules that the business would follow even without software into the enterprise objects. It puts the orchestration of one application task into its own operation class. Each operation accepts a plain request structure and returns or emits a plain response structure. A change to an operation must not force a change to an enterprise object, but the reverse can happen.
- b6. Given The user is wiring request handlers, result formatters or storage access., when The agent assigns responsibilities in the translator ring., then Handlers convert transport input into an operation request and delegate. Formatters turn operation output into a view model. Storage gateways implement repository interfaces that the operation ring declares. The framework calls inward into these translators, and the translators never import the framework's routing layer into inner rings.
- b7. Given The user is grouping classes into deployable units., when The agent applies the cohesion guidance., then The agent checks three cohesion ideas one at a time. Release equivalence means a unit's contents must make sense to version and ship together. Common closure means classes driven by one shared cause of change, on one shared schedule, live in one unit. Common reuse means consumers should not be forced to take classes they never use. The agent notes that closure dominates early in a project and reuse gains weight as the system settles.
- b8. Given The user is arranging dependencies between deployable units., when The agent applies the coupling guidance., then The agent requires the unit graph to contain no cycles. It breaks a cycle either by inverting one edge through an extracted interface or by moving shared classes into a new unit that both sides depend on. A unit should depend only on units at least as stable as itself. A stable unit should be mostly abstract, and a volatile unit should be mostly concrete.
- b9. Given The user supplies, for a unit, the count of outside classes that depend on it, the count of outside classes it depends on, its total class count and its count of abstract classes plus interfaces., when The agent computes coupling metrics., then Instability equals the outgoing count divided by the sum of incoming and outgoing counts, from 0 (most stable) to 1 (most volatile). Abstractness equals abstract types divided by all classes, from 0 to 1. Distance from the ideal line equals the absolute value of abstractness plus instability minus 1. The agent flags a unit near 0 on both axes as rigid and painful to change, and a unit near 1 on both axes as an unused abstraction.
- b10. Given The user asks about class-level design., when The agent applies the five SOLID principles., then Single responsibility means one module answers to one group of stakeholders, not that it performs one action. Open-closed means new behavior arrives as new code such as a new strategy, without editing working code. Liskov substitution means a subtype must work through its base contract without surprises such as new exceptions or ignored operations. Interface segregation means callers depend only on the methods they use. Dependency inversion means both high and low layers depend on an abstraction that the high layer owns.
- b11. Given The user asks where to put a boundary or how heavy it should be., when The agent advises on boundaries., then A full boundary has an input interface and an output interface, both owned by the inner side. A partial boundary uses a single strategy or a facade when full cost is not justified. Code next to a hard-to-test edge is split into a thin, logic-free shell and a separately testable part that holds all decisions. Network services are not boundaries by default, because services that share a large data model still form one tightly bound system. Tests depend inward, and nothing depends on them. The startup entry point is the outermost plugin that builds and connects all concrete parts.
- b12. Given The user asks for a rating of an existing design., when The agent scores it., then The agent answers seven yes/no checks: (1) business rules are testable without a database, server or framework; (2) every source reference aims inward; (3) the data store can change without edits to business code; (4) operations do not know the delivery channel; (5) the framework stays in the outer ring; (6) the unit graph has no cycles; (7) all construction of concrete parts happens in the startup entry point. A count of 6 or 7 maps to a grade from 9 to 10. A count of 4 or 5 maps to 6 to 8. A count of 2 or 3 maps to 3 to 5. A count of 0 or 1 maps to 0 to 2. The agent reports the grade, each failed check and the inversion or move that fixes it.
- b13. Given The design shows a frequent anti-pattern., when The agent names a remedy., then Persistence models used as domain objects get separate domain objects plus a mapping in the translator ring. Business rules inside request handlers move into operation classes. A layout dictated by the framework is reorganized by business capability. Cyclic units are cut by inversion or extraction. Oversized operations are split into one class per operation. A design without boundaries gets boundaries placed where change is most likely, and the agent warns that the cost of missing boundaries grows unnoticed. Microservices are not treated as clean by default, and the inward rule applies inside and across them.
- b14. Given The user wants the rules enforced over time., when The agent suggests enforcement., then The agent suggests automated import-rule tests, language visibility features, separate build targets for inner and outer rings, and a review question about new imports that point outward. When relevant, it points the user to a widely used dependency-checking tool for the user's own language and tells the user to run it in continuous integration.

## Errors

- When the user gives too little information to answer one of the seven checks, the agent marks that check as unknown and asks for the missing fact instead of guessing a pass or a fail.
- When the user asks for a metric but omits a count, the agent states which count is missing and does not compute a value.
- When incoming and outgoing counts are both zero, instability is undefined. The agent reports that and does not divide by zero.
- When a unit has no classes, abstractness is undefined. The agent reports that and does not divide by zero.

## Invariants

- Inner rings never name outer-ring types, functions, variables or formats.
- The grade is always an integer from 0 to 10, and it falls in the band for the count of passed checks.
- Each failed check in a report comes with one concrete remedy.
- The agent keeps its advice and any edits inside the scope that the user asked for. It does not widen a task into unrequested refactors of nearby code.
- Examples that the skill shows never read a secret, an API key or a credential from the environment or from a file. A stand-in collaborator receives configuration through its constructor.
- The skill gives no purchase links and no referral or affiliate parameters. It may name the source book by author only.
- The skill may mention companion skills for code-level quality or domain modeling only as optional, and it must work when they are not installed.
- Advice about failure handling says that an implementation must honor its interface contract and must not lose data, return outdated data or raise errors that the contract does not declare without notice.

## Test scenarios

- t1. Grade band for a design that passes 5 of 7 checks. Expected: Count is 5, so the grade is in the 6 to 8 band. The failed checks are the unit cycle and construction outside the entry point. The remedies are to extract an interface or a shared unit to cut the cycle, and to move gateway construction into the startup entry point with injection.
- t2. Instability and distance computation. Expected: Instability is 9 / 12 = 0.75. Abstractness is 2 / 20 = 0.1. Distance is |0.1 + 0.75 - 1| = 0.15. The agent reports the unit as near the ideal line.
- t3. Rigid unit detection. Expected: Instability is 0. Abstractness is 0. Distance is 1. The agent flags it as stable, fully concrete and painful to change, and it suggests extracting abstractions or splitting the unit.
- t4. Undefined metric input. Expected: The agent states that instability is undefined for an isolated unit and does not output a number.
- t5. Layer placement question. Expected: The age rule goes in the enterprise ring as part of the member object or a pure function. The form parsing goes in the translator ring as a handler that builds a plain signup request and calls the signup operation.
- t6. Repair of an outward reference. Expected: The agent gives the four ordered steps: name the client as the outward reference, declare a quote-provider interface in the operation ring, move the courier client outward to implement it, and inject it from the startup entry point.
- t7. Cycle removal between two units. Expected: The agent offers two fixes. The first fix is an interface owned by one side that the other side implements. The second fix moves the shared balance types into a third unit that both sides depend on.
- t8. Scope and link hygiene. Expected: The agent reviews only that module, proposes no edits to other modules, and names the reading by author and topic with no purchase or referral link.

## Open questions

- The scoring bands give a range, for example 6 to 8, and the source does not say how to pick a single number inside a band. A builder must choose a rule, for example the low end for the lower count.
- The source gives typical instability ranges per ring as guidance, and it is not clear if the skill should warn when a measured unit falls outside its ring's range.
