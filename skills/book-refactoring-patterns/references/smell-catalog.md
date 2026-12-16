# Smell catalogue

Every reported smell needs 3 things: its name, its family, and 1 or more
catalogued refactorings. Give a primary refactoring and, where the table
gives one, a secondary one. Otherwise write none. When a smell is present is in `scoring.md`.

## The 5 families

| Family | What has gone wrong |
| --- | --- |
| Bloaters | Something has grown too big to handle. |
| Object-orientation abusers | Inheritance or type switches are used badly. |
| Change preventers | One change spreads across many places, or one place absorbs many kinds of change. |
| Dispensables | Something exists that the code would be better without. |
| Couplers | Classes depend on each other too tightly. |

## Bloaters

| Smell | Primary | Secondary |
| --- | --- | --- |
| Overlong function | Extract each step whose name tells more than its code into a function with that name | Swap a local temp for a method that computes the value |
| Class that holds too much | Move 1 group of fields and methods into a new class | Move special-case behavior into a new subclass |
| Too many parameters | Bundle the parameters into 1 object | Pass the whole source object, not its parts |
| Values that always appear as a group | Give the group its own class | Bundle the group into 1 parameter object |
| Primitive obsession (domain values as raw strings or numbers) | Replace primitive with value object | Replace magic number with named constant, or replace type code with subclasses |

A comment that introduces a block inside a long function marks a seam. For
example, a 40-line function with commented parts for validating, pricing,
storing and notifying becomes 4 extracted functions named after those parts,
and the comments disappear into the names.

## Object-orientation abusers

| Smell | Primary | Secondary |
| --- | --- | --- |
| The same type switch in many places | Let each subtype carry its own version of the branch | Hold the varying behavior in a swappable strategy object, when the type of an object changes during its life |
| Subclass that uses little of what it inherits | Push each unused member down to only the subclasses that need it | Replace inheritance with a parent instance in a field, only when no caller uses the subclass as its parent type (type checks, assignment, overrides) and the class keeps real work of its own, not only forwarders |
| Two classes that do one job behind unlike method names | Give their methods the same names and signatures | Pull the common methods up into 1 interface or base class |

Example: the same branch on vehicle kind (bike, van, truck) sits in the fare,
insurance and route code. Create 1 subclass or strategy per kind, give each a
fare, insurance and route method, and delete the 3 switches.

## Change preventers

| Smell | Primary | Secondary |
| --- | --- | --- |
| Divergent change (1 class edited for many unrelated reasons) | Extract class per reason to change | Split phase |
| Shotgun surgery (1 change edits many classes) | Move method and move field into a single owner | Inline class to gather scattered parts |

## Dispensables

| Smell | Primary | Secondary |
| --- | --- | --- |
| Lazy class (does too little) | Inline class | Collapse hierarchy |
| Speculative generality (abstraction nobody uses yet) | Collapse hierarchy | Remove parameter, inline function |
| Dead code (unreachable or never called) | Remove dead code | none |
| Duplicated code | Extract function | Pull up method into a common base |

Dead code rule: report it as a dispensable and recommend removal. Delete it
only if it lies inside the user's request. A helper nobody calls, found in
another module that the request does not cover, stays in place and appears in the suggestions.

### Same decision or same shape

Duplication is a repeated decision, not repeated text. When 2 places make the
same decision and change for the same reason, recommend 1 shared function.
When 2 places only look alike and change for different reasons, they stay
apart. Example: 2 copies of the invoice date format are 1 decision, so they
share 1 function. The invoice date format and the log timestamp format look
alike but change for different reasons, so they stay apart.

## Couplers

| Smell | Primary | Secondary |
| --- | --- | --- |
| Feature envy (a method leans on fields of a different class rather than its own) | Move method to that data | Extract function, then move it |
| Inappropriate intimacy (2 classes reach into each other) | Move method or move field | Extract a neutral class both can use |
| Message chains (a caller navigates through many linked objects) | Hide delegate behind 1 call | Extract function, then move it |
| Middle man (a class does nothing but forward) | Remove middle man | Inline function |

## Conditional logic

These problems belong to the family of the code around them (often bloaters
or object-orientation abusers). Report the family that fits best.

| Problem | Refactoring |
| --- | --- |
| Nested or complex conditional | Decompose conditional: give the test, and each branch whose name tells more than its code, its own named function |
| Several conditions with the same outcome | Consolidate conditional expression into 1 named check |
| Special cases hidden several levels deep | Check each special case first and exit at once, so the main path stays flat |
| Repeated null checks | Introduce special case: an object that does exactly what every caller already does on absence. Where a caller raises an error for a missing required value, keep that error |
| An assumption the code relies on but never states | Introduce assertion that fails fast when the assumption breaks |
