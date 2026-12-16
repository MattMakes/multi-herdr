# Architecture level: layers and the dependency rule

## The rings

Picture the system as rings around a center:

1. **Center: enterprise rules.** Policy the business would follow even with
   no software.
2. **Application operations (use cases).** One class per application task.
   It orchestrates the enterprise objects.
3. **Translators (adapters).** Request handlers, result formatters
   (presenters) and storage gateways.
4. **Outer ring: frameworks, drivers and tools.** Web framework, database,
   queue, UI toolkit.

Four rings is a common count, not a fixed one. Some systems need more or
fewer.

## The dependency rule

A source reference may point at its own ring or at a ring nearer the
center. Never outward. Code in an inner ring does not name any type,
function, variable or data format that an outer ring declares.

Two directions exist and only one is constrained:

- **Runtime calls** may flow outward (an operation hands its result to a
  formatter).
- **Source references** must flow inward. When a call has to go out, the
  inner ring declares an interface, and the outer ring implements it.

## What crosses a boundary

Data crosses as plain carriers: simple values, small data structures, or
domain events. Shape them to suit the inner ring. Keep ORM entities, web
framework request and reply types, and vendor library types on their own
side. In a dynamic language, untyped maps are acceptable. In a statically
typed language, prefer typed carriers.

## Placing code

- A rule that holds without software goes in an enterprise object or a pure
  function at the center.
- The steps of one application task go in their own operation class. Its
  input is one simple input record, and its result is one simple output
  record, returned or sent to an output port.
- Editing an operation never ripples into the enterprise objects. Edits in
  the other direction may.
- A handler maps the incoming transport payload to the input record and
  calls the operation. A presenter maps the output record to a view model.
  A gateway fulfils a repository port that the operation layer defines.
- Calls from the framework arrive at the translators. Translators keep the
  framework's routing out of the inner rings.

Example: "a library patron with unpaid fines over 10 EUR cannot borrow" is
an enterprise rule. Put it on the patron object or in a pure function at
the center. Reading the borrow form is translator work: the handler fills a
borrow input record and passes it to the borrow operation.

## Repairing an outward reference

Do these four steps in this order:

1. Name the concrete outer-ring thing that the inner code refers to.
2. Define, inside the inner ring, an interface for exactly what the inner
   code needs.
3. Move the concrete code outward and make it implement that interface.
4. Build the concrete object in the startup entry point and inject it.

Example: a tax-estimate operation pulls in a concrete REST client for a
tax authority. (1) The REST client is the outward reference. (2) Give the
operation layer a `RateSource` port. (3) Move the REST client outward so
it fulfils `RateSource`. (4) Create it in the entry point and pass it in.

```python
class RateSource:
    def rate_for(self, region): raise NotImplementedError

class EstimateTax:
    def __init__(self, rates: RateSource):
        self._rates = rates
    def run(self, request):
        rate = self._rates.rate_for(request["region"])
        return {"tax": request["amount"] * rate}

class TaxAuthorityRest(RateSource):
    def __init__(self, base_url, timeout_s):
        self._base_url = base_url
        self._timeout_s = timeout_s
    def rate_for(self, region): ...

def main(config):
    rates = TaxAuthorityRest(config["tax_url"], config["timeout_s"])
    return EstimateTax(rates)
```

Configuration reaches the concrete class through its constructor. The
example reads no secret from the environment or a file.

## Boundaries

- **Full boundary:** two ports, one for input and one for output. The
  inner side defines both.
- **Partial boundary:** one strategy interface or a facade, when a full
  boundary costs more than it returns.
- **Hard-to-test edge** (a screen, a device, a socket): split it into a thin
  shell with no logic, and a part that holds every decision and is tested
  on its own.
- **A network hop is not a boundary on its own.** Two services that pass
  one big shared schema back and forth are still a single coupled system.
  The inward rule applies inside each service and between them.
- **Tests** point inward, and nothing points at tests.
- **Main** is the last, outermost plugin. It creates each concrete part
  and wires them together.

Failure handling: an implementation keeps its interface's promise. It does
not quietly drop data, hand back stale results, or raise an error type that
its contract leaves unlisted. Any such failure reaches the caller in the open.

## SOLID at class level

- **Single responsibility:** each module serves a single set of people who
  request its changes. It does not mean "does one action".
- **Open-closed:** new behavior comes as new code (a new strategy), not as
  edits to working code.
- **Liskov substitution:** any subtype honors the parent's contract. It
  throws no new error kinds and skips no operations.
- **Interface segregation:** a caller depends only on the methods it uses.
- **Dependency inversion:** policy code and detail code both rely on an
  interface, and the policy side owns that interface.

## The 7 checks

Answer yes, no or unknown. Grade with the table in `SKILL.md`.

1. Can business rules be tested with no database, server or framework?
2. Does every source reference point inward?
3. Can the data store change with no edit to business code?
4. Do operations ignore which delivery channel called them?
5. Does the framework stay in the outer ring?
6. Is the package (component) graph free of cycles?
7. Does the startup entry point (main) build every concrete part?

A check without enough evidence is unknown. Ask the requester for the
missing fact. In a fleet, send the question to the orchestrator.

Every failed check gets one fix:

| Failed check | Fix |
|---|---|
| 1 | Move the rule out of the handler or the ORM model into a pure object, and test it alone. |
| 2 | Run the 4 repair steps on the outward reference. |
| 3 | Put a repository interface in the operation ring and a gateway in the translator ring. |
| 4 | Make the operation take and return plain structures. Move transport parsing into a handler. |
| 5 | Remove framework imports from inner rings. Wrap what is needed behind an inner interface. |
| 6 | Invert one edge with an extracted interface, or move the shared classes and the interfaces of any call back into a new package (see `component-metrics.md`). Confirm that the old import is gone. |
| 7 | Move the construction into the entry point and inject the object. |

Example: a clinic booking app passes checks 1 to 5. Its scheduling and
billing packages import each other (check 6 fails). The reschedule web
handler creates its own SQL repository and passes it to the operation
through the repository port (check 7 fails). Passes: 5, band 6-8, grade 8.
Fixes: break the loop with an extracted interface or a shared package, and
create the repository in main, then inject it into the handler.

## Anti-patterns and their fixes

| Anti-pattern | Fix |
|---|---|
| ORM records used as domain objects | Separate domain objects. Translators convert between the two |
| Policy code written in controllers | Relocate it to operation classes |
| Folder layout dictated by the framework | Reorganize by business capability |
| Packages in a cycle | Invert an edge or extract a shared package |
| One huge operation class | One class per operation |
| No boundaries at all | Add boundaries where change is most likely. Warn that the cost of a missing boundary grows quietly. |
| "We use microservices, so it is clean" | Not by default. Apply the inward rule inside and across services. |

## Keeping the rule over time

- Automated tests that fail on a forbidden import.
- Language visibility features (package-private, internal, module exports).
- Build the core and the outer code as distinct targets, so an outward
  import does not compile.
- A review question: "Does any new import point outward?"
- Where it fits, suggest a widely used dependency-check tool for the
  requester's language, run in continuous integration.

## Scope

Review only the module the requester named. Propose no edits to other
modules. Mention problems elsewhere as optional follow-ups.
