# Decision tree: from blocker to technique

The book's catalog is alphabetical (WELC ch 25). This file routes from what blocks the test to the technique to try first, and to the next one when the first does not fit. The order inside each branch is the order of preference: least edit and least debt first.

Find the procedure of each technique in:

- [catalog-object-techniques-1.md](catalog-object-techniques-1.md): construction and parameters.
- [catalog-object-techniques-2.md](catalog-object-techniques-2.md): globals, statics and methods.
- [catalog-build-and-procedural.md](catalog-build-and-procedural.md): build, link, preprocessor and no-class code.
- [libraries.md](libraries.md): code you cannot edit.
- [hidden-inputs.md](hidden-inputs.md): time, randomness, environment, files, processes, network, database.

## Step 0: name the need and the language

1. Run the construction test: the smallest test that builds the thing and calls it. Read the first error. Check: you can quote it.
2. Name the need. **Separation**: the code does not build or run in the harness. **Sensing**: it runs, but the test cannot see an effect. **Both**.
3. Name what the language gives you. Inheritance: yes or no (Rust, Go, C: no). Run-time null checks: yes or no (C, C++: no). Overrides dispatched from a constructor: yes (Java, C#, TypeScript), no (C++), not applicable (Rust). Preprocessor: C and C++ only.

## Global order of preference

Addition (not in the book). The book gives pairwise rules, not 1 order. The order below follows those rules and the debt of each technique.

When more than 1 technique fits, choose the first in this list:

1. **No production edit.** Test through a public method. Pass Null. Use a seam that exists already (a parameter, an interface field).
2. **Add a parameter with the real default.** Parameterize Constructor, Parameterize Method, Extract Interface, a function field. Low debt, often a lasting design seam.
3. **Override 1 point.** Extract and Override Call, Subclass and Override Method, Replace Global Reference with Getter, Extract and Override Factory Method, Extract and Override Getter.
4. **Move structure.** Expose Static Method, Break Out Method Object, Introduce Instance Delegator, Encapsulate Global References, Adapt Parameter, Extract Implementer, Pull Up Feature, Push Down Dependency, Template Redefinition.
5. **Test-only state.** Introduce Static Setter, Supersede Instance Variable, Text Redefinition. They leave shared state or a setter production must not call.
6. **Build-level.** Link Substitution, Replace Function with Function Pointer, preprocessing seam, Definition Completion, header fake definitions.
7. **Last resort.** Primitivize Parameter.

## Branch A: construction fails

The constructor needs arguments that are hard to build, or it creates something the test cannot allow.

**A1. A constructor argument is hard to build.**

1. The path under test does not use it, and the language fails loudly on null: Pass Null.
2. The path uses a little of it, and you can edit its class: Extract Interface on the direct argument type only, and a fake. Do not go deeper into an onion of arguments.
3. The class name is the right interface name, and you have no rename tool: Extract Implementer. If the class is in a hierarchy, use Extract Interface with a new name.
4. Extract Interface would need an interface for each class in a hierarchy (aliased parameter), or only 1 method of the argument is bad: Subclass and Override Method on that method of the argument's class.
5. You cannot edit the argument's class (a library type, sealed, final, no public constructor): Adapt Parameter. Rust: a local trait on the foreign type first.
6. No inheritance (Rust), and the type is concrete: a trait plus a generic parameter or `dyn`. See [rust.md](rust.md).

**A2. The constructor creates an object the test cannot allow.**

1. The created object has no construction dependencies of its own: Parameterize Constructor.
2. The constructor creates many objects, or a chain: Extract and Override Factory Method, when the language dispatches overrides from a constructor.
3. C++, and the constructor only creates the object: Extract and Override Getter.
4. C++, and the constructor also uses the object, or its logic is too tangled: Supersede Instance Variable.
5. Many methods of the created object are a problem, not 1: Extract and Override Getter.
6. You do not want callers to depend on the new parameter type: Extract and Override Factory Method in place of Parameterize Constructor.
7. No inheritance: Parameterize Constructor with a second constructor, or a generic with a type alias (Template Redefinition).

**A3. The constructor connects, reads a file, or starts a thread.** The construction test passes but the object is not safe. Treat the hidden work as A2 (move the creation out), or as a hidden input ([hidden-inputs.md](hidden-inputs.md)).

**A4. The constructor or class reads a global or a singleton.** Go to Branch C.

## Branch B: a parameter of the method under test is hard to build or to sense

Use A1 in the same order. Also:

1. The method creates the object itself, inside its body: Parameterize Method. If the new type must not leak to callers: Extract and Override Factory Method.
2. The parameter's interface is very wide and the code uses 2 of its methods: Adapt Parameter with a narrow interface, or Extract Interface with only the used methods. Prefer a narrow interface you own over a mock of the wide one.

## Branch C: a global, a static or a singleton

**C1. 1 call to a global function or a static method is the problem.** Extract and Override Call. No inheritance: a function field that defaults to the global.

**C2. Many calls to the same global in 1 class.** Replace Global Reference with Getter.

**C3. Static methods on a utility class.** Introduce Instance Delegator, then pass the instance with Parameterize Method or Parameterize Constructor.

**C4. A singleton reached from many classes.**

1. Its public methods can set the state the test needs, and it uses no outside resource: add a reset for tests, called in setup and teardown.
2. It does work a test must not run: Introduce Static Setter with a protected constructor and a test subclass.
3. Its dependencies are very wide: Extract Interface on the singleton, and change the field and accessor types. The book judges this costly for little gain. Without a refactoring tool, use Extract Implementer.
4. It is a library singleton: wrap it ([libraries.md](libraries.md)).
5. Never put a test flag or conditional compilation inside the singleton.

**C5. Global variables used across many methods or classes.** Encapsulate Global References, then supply the fake with Introduce Static Setter, Parameterize Constructor, Parameterize Method or Replace Global Reference with Getter. Globals used in 1 method: Parameterize Method.

**C6. Global free functions you want to replace as a set.** Encapsulate Global References, free-function variant: an interface with 1 method for each function. Static wrappers or free functions that call free functions give no seam.

**C7. You want to remove the global, not only test around it.** Parameterize Method or Parameterize Constructor, not Introduce Static Setter.

Before any of C4 to C6 under a parallel test runner, read "Global seams under parallel tests" in [hidden-inputs.md](hidden-inputs.md).

## Branch D: the effect is hidden (sensing)

**D1. The method returns nothing and writes to other objects.** Extract command and query methods, then override or fake them.

**D2. The effect goes through a call on a collaborator.** Use the seam at that call: a fake through Extract Interface or a function field, which records the call.

**D3. The effect is a single call to a global.** Extract and Override Call, with an override that records.

**D4. In procedural code, the effect goes out through a call you cannot sense.** Separate pure logic: a function that returns the value, and a thin function that sends it. For sensing with different values in each test, use the preprocessor (C) or a function pointer, not a link seam.

## Branch E: the method to change is private or hard to reach

1. A public method reaches it: test through the public method.
2. Making it public would let callers break the object's state: move it to a new class where it is public, and the old class calls it.
3. You cannot do that move now: make it protected and reach it through a test subclass. Rust: a child `mod tests` can call private items, so no change is needed.
4. A test would need reflection to reach private state: change the design, not the access rules.

## Branch F: the class is hard to build, but the method under test does not need it

1. The method is small and uses no instance data: Expose Static Method.
2. The method is large or uses instance data or methods: Break Out Method Object. Data only: pass a small data class. Methods: pass a back reference, then Extract Interface on it.
3. A cluster of methods does not touch the bad dependencies: Pull Up Feature.
4. The bad dependencies are spread through the class, not in a few methods: Push Down Dependency, or repeated Extract Interface. A few methods: Subclass and Override Method.
5. You must add new logic, and bringing the class under test is far too costly now: add the logic in a new tested function or class. Primitivize Parameter only as a last resort.

## Branch G: build, link or include problems

1. The test does not compile because of includes (C, C++): build up includes 1 at a time, with fake definitions in a separate test program. Only for a very large class with severe dependencies.
2. A class's method bodies must differ in the test, and no object seam exists (C, C++): Definition Completion, for the first break only.
3. A procedural library must be faked: Link Substitution, best for "tell" libraries.
4. Link changes would be heavy, or you also want a production seam (C): Replace Function with Function Pointer.
5. The dependency is everywhere in C or C++ code and nothing else fits: a preprocessing seam.
6. The code is already a generic or template, and Extract Interface does not fit: Template Redefinition. In Rust, it is a first choice ([rust.md](rust.md)).
7. Code with no classes and no local seams: find a pinch point and use link seams there.
8. An interpreted language with open classes, and no other seam: Text Redefinition, restored after each test.
9. TypeScript or another module language with direct imports: module substitution is a link seam ([typescript.md](typescript.md)).

## Branch H: a library or an API

1. A few library classes called from many places: thin wrapper.
2. A small API, or you want full separation: Skin and Wrap the API.
3. A large, complex API mixed with your logic: Responsibility-Based Extraction.
4. Both a test seam and a better application interface: both, in 2 layers.
5. A sealed library type as a parameter: Adapt Parameter.

## Branch I: a hidden input

Time, randomness, environment, files, subprocesses, network, database, threads: [hidden-inputs.md](hidden-inputs.md). The usual technique is Parameterize Constructor or Parameterize Method with the real source as the default.

## "Use X when Y fails" rules

| Try first | When it does not fit | Use instead |
|---|---|---|
| Pass Null | the path uses the argument | Extract Interface on the direct type |
| Pass Null | C or C++ with no null trap | a fake |
| Extract Interface | you cannot edit the type | Adapt Parameter |
| Extract Interface | it needs interfaces for a whole hierarchy | Subclass and Override Method on the bad method |
| Extract Interface | the class name is the right interface name, no rename tool | Extract Implementer |
| Extract Implementer | the class is in an inheritance hierarchy | Extract Interface with a new name |
| Parameterize Constructor | many created objects, or a chain | Extract and Override Factory Method |
| Extract and Override Factory Method | C++ | Extract and Override Getter, or Supersede Instance Variable |
| Extract and Override Getter | the constructor also uses the object | Supersede Instance Variable |
| Parameterize Method | the type must not leak to callers | Extract and Override Factory Method |
| Extract and Override Call | many calls to the same global | Replace Global Reference with Getter |
| Extract and Override Call | many methods of 1 object are a problem | Extract and Override Getter |
| Reset for tests | public methods cannot set the state, or it uses outside resources | Introduce Static Setter with a test subclass |
| Introduce Static Setter | the singleton is in a library | a wrapper |
| Introduce Static Setter | you want to remove the global | Parameterize Constructor or Parameterize Method |
| Parameterize Method | the globals are used across many methods | Encapsulate Global References |
| Expose Static Method | large, or uses instance state | Break Out Method Object |
| Expose Static Method, Break Out Method Object | a whole cluster is clean | Pull Up Feature |
| Subclass and Override Method | the dependency is spread through the class | Push Down Dependency |
| Link Substitution | link changes are heavy, or values must vary per test | Replace Function with Function Pointer, or the preprocessor |
| Skin and Wrap | the API is large and complex | Responsibility-Based Extraction |
| Adding code to an untestable class | the class cannot come under test now | a new tested function or class. Primitivize Parameter as a last resort |
| An object seam (C, C++) | no class to hang it on, and the dependency is everywhere | a preprocessing seam |

## Coverage

Every catalog technique of the book appears in this tree: Adapt Parameter, Break Out Method Object, Definition Completion, Encapsulate Global References, Expose Static Method, Extract and Override Call, Extract and Override Factory Method, Extract and Override Getter, Extract Implementer, Extract Interface, Introduce Instance Delegator, Introduce Static Setter, Link Substitution, Parameterize Constructor, Parameterize Method, Primitivize Parameter, Pull Up Feature, Push Down Dependency, Replace Function with Function Pointer, Replace Global Reference with Getter, Subclass and Override Method, Supersede Instance Variable, Template Redefinition, Text Redefinition.
