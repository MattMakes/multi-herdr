# Object techniques, part 1: construction and parameters

Each technique here changes object structure so that a test can build the code and pass in a fake. They are made to be done before tests exist (WELC ch 25). They are low-risk only when you follow the steps exactly, with [safe-edit-disciplines.md](safe-edit-disciplines.md). Part 2 is [catalog-object-techniques-2.md](catalog-object-techniques-2.md): globals, statics and methods.

Examples are pseudo-code in a class-based style. For the Rust form of each technique, read [rust.md](rust.md). For TypeScript, read [typescript.md](typescript.md).

Every entry has the same 5 parts: when, procedure, why it is safe, limits, debt.

## Parameterize Constructor

**When:** a constructor creates an object that the test must replace, and that object has no construction dependencies of its own (WELC ch 9, ch 25). This is the first technique to try for a creation in a constructor.

**Procedure:**

1. Copy the constructor. Check: 2 constructors with identical bodies.
2. Add a parameter to the copy, of the type of the created object. In the copy, delete the creation and assign the parameter to the field. Check: the copy creates nothing of that type.
3. Replace the body of the original constructor with a call to the new constructor. Pass the original creation expression as the new argument. Check: the original constructor is 1 line.
4. If the language cannot call 1 constructor from another, move the shared body into a private `init(dep, ...)` method. Both constructors call it.
5. If the test needs a fake, apply Extract Interface to the parameter type.
6. Build and run the existing tests. Check: green, and no caller changed.

Before:

```text
constructor(period):
    this.receiver = MailReceiver(config.host)
    this.period = period
```

After:

```text
constructor(period):
    this(MailReceiver(config.host), period)

constructor(receiver, period):
    this.receiver = receiver
    this.period = period
```

**Why it is safe:** every existing caller still calls the old signature. That signature builds the same object as before and passes it on. Only the test calls the new constructor.

**Limits:** when the constructor creates many objects, or creates objects from other created objects, the parameter list grows long. Use Extract and Override Factory Method then. Production code can start to call the new constructor and spread a dependency on the parameter type.

**Debt:** a second constructor that only tests use. Remove it, or make it the only constructor, when the callers can pass the dependency.

## Parameterize Method

**When:** a method (not a constructor) creates an object that the test must replace or sense (WELC ch 25). Also use it to pass a global value in, in place of a read of the global.

**Procedure:**

1. Copy the method. Give the copy a new name that says what it takes, for example `run_with(result)`. Check: the name is unique in the class.
2. Add a parameter to the copy for the created object. Delete the creation in the copy and use the parameter. Check: the copy creates nothing of that type.
3. Replace the body of the original method with a call to the copy. Pass the original creation expression. Check: the original method is 1 line.
4. Build and run the existing tests. Check: green.

**Why it is safe:** existing callers call the original method. It creates the same object and forwards it.

**Limits:** the new method exposes a type that was internal. If you do not want callers to depend on it, use Extract and Override Factory Method. An overload with the same name saves a rename but confuses readers. Prefer a new name.

**Debt:** a second method that only tests call. Fold the 2 together when the callers can pass the value.

## Extract and Override Factory Method

**When:** a constructor creates an object that the test must replace, the creation is too tangled for Parameterize Constructor, and the language dispatches to a subclass override from inside a base constructor (Java, C#, TypeScript). Not C++. Not a language with no inheritance (WELC ch 25).

**Procedure:**

1. Find the creation in the constructor. Include the creation of its inputs. Check: you can mark the exact lines.
2. Extract those lines into a protected, overridable method that returns the object. The constructor assigns its result. Check: the constructor body has 1 call in place of the lines.
3. Write a test subclass that overrides the factory method and returns a fake. Check: the test subclass builds in the harness.

**Why it is safe:** the creation code moves without a change. Production gets the same object.

**Limits:** C++ runs the base version of a virtual method during the base constructor, so the override does nothing there. In Java-like languages and TypeScript, the override runs before the fields of the subclass are set. An override that reads its own fields sees nothing. Keep the override self-contained. Calling an overridable method from a constructor is a hazard in production code.

**Debt:** a protected factory method that exists for tests, and a constructor that calls an overridable method. Replace both with Parameterize Constructor when tests exist.

## Extract and Override Getter

**When:** a constructor creates an object and does nothing else with it, the language does not allow Extract and Override Factory Method (C++), or many methods of that object are a problem (WELC ch 25). For 1 problem method, Extract and Override Call is easier.

**Procedure:**

1. Name the field that needs a getter. Check: 1 field.
2. Move all creation logic for the object into a getter method. Make the getter overridable.
3. Replace every use of the field in the class with a call to the getter. Check: a text search for the field name finds it only in the getter and in the constructors.
4. In every constructor, set the field to "empty" (null, `None`).
5. Make the getter lazy: when the field is empty, create the object, store it, and return it.
6. Write a test subclass that overrides the getter and returns a fake.

**Why it is safe:** the creation code moves without a change. Every access goes through 1 point.

**Limits:** the object is now created at first use, not at construction. If its creation has a side effect (a connection opens), the time of the side effect changes. This is a behavior change in timing. Check the creation for side effects before you start. A direct read of the field before the getter runs gets "empty". In a language with no garbage collection, delete the test object the same way the code deletes the real one.

**Debt:** a lazy getter and an overridable method that exist for tests. Replace them with constructor injection when tests exist.

## Supersede Instance Variable

**When:** a constructor creates an object and also uses it, the language blocks Extract and Override Factory Method (C++), and the constructor logic is too tangled for Parameterize Constructor (WELC ch 25). In a language that allows overrides during construction, Extract and Override Factory Method is usually better.

**Procedure:**

1. Name the field to replace.
2. Add a method `supersede_<field>(new_value)`. Use the uncommon word "supersede", so that a text search finds any production use.
3. In the method, release the old object correctly. Then store the new one. Check: in a language with manual memory management, the destructor does not also release it.
4. If another field points to the same object, update that field too. Check: a search for the old object's uses in the class finds no second holder.
5. In the test, build the object normally. Then call the supersede method with a fake.

**Why it is safe:** production never calls the method.

**Limits:** the constructor still creates the real object and runs its side effects before the test can replace it. A setter that swaps a collaborator makes the object's behavior depend on its history. The type of the field must already accept a fake (an interface type, or a generic).

**Debt:** a test-only setter. Make it unreachable from production (a test-only build flag where the language has one). Delete it when the constructor takes the dependency.

## Pass Null

**When:** a constructor or a method needs an argument that is hard to build, and you believe the path under test does not use it (WELC ch 9). Use it only in a language that fails loudly on a null use at run time.

**Procedure:**

1. In the test, pass null (or the language's nearest "nothing") for each hard argument. Check: the test builds.
2. Run the test.
3. If the code uses the argument, the run fails with a null-use error. Supply a real object or a fake for that argument only. Check: each failure names 1 argument.
4. Repeat until the test runs. Add real arguments 1 at a time, as tests need them.

**Why it is safe:** the change is in test code only. Any use of the null fails at once, so the test cannot pass by accident.

**Limits:** do not use it in C or C++ unless the platform traps a null dereference. Otherwise the test can corrupt memory and pass with wrong results. Never pass null in production code. There, a Null Object (an object with the real interface whose operations do nothing) removes the null checks, but only where the caller does not count successes. A language with no null needs a stand-in: a fake whose methods all fail with "not expected". See [rust.md](rust.md).

**Debt:** none in production code. The test depends on the path not using the argument. When a later change makes the path use it, the test fails loudly, which is the right signal.

## Extract Interface

**When:** the code under test depends on a class that is hard to build or that you want to sense through, and you can edit that class (WELC ch 25). It is the usual best way to break a parameter dependency, and one of the safest techniques.

**Procedure:**

1. Create an empty interface with the name you want. Do not use an `I` prefix unless the code base already does. Check: it builds.
2. Make the existing class implement the empty interface. Build and run the tests. Check: green. Nothing can break, because the interface is empty.
3. Change the place that uses the object (a parameter, a field, a constructor argument) to the interface type.
4. Build. For each error that names a missing method, add that method's declaration to the interface. Check: each added method is one the code under test calls.
5. Repeat step 4 until the build is clean.
6. Write a fake that implements the interface. Give it empty bodies for methods the test does not use, and public fields to set return values or read recorded calls.

**Why it is safe:** a wrong step is a compile error. Only the methods that the compiler shows are used go into the interface.

**Limits:** do not put every public method in the interface. Put only the used ones. In C++, if a subclass hides a non-virtual method with the same signature, making that method virtual through the interface changes which method runs, and the build stays clean. Add a new virtual method with a new name that delegates instead. Static methods cannot go on an interface. When you need an interface for every class in a hierarchy, the design gets 1 interface per class. Cut only the bad method then, with Subclass and Override Method.

**Debt:** low. An interface with 1 production implementation. It often becomes a real design seam. Rename it later if the name names an implementation and not a role.

## Extract Implementer

**When:** you want an interface, the best name for the interface is the current class name, and you have no rename tool (WELC ch 25). When the class has a superclass or subclasses, prefer Extract Interface with a new name.

**Procedure:**

1. Copy the class declaration. Give the copy a new name, for example `ProductionX`. Check: 2 classes with the same body.
2. In the original class, delete every non-public method and every field.
3. Make each remaining public method abstract, so the original becomes an interface. In C++, add a pure virtual destructor and check that no subclass hides one of these methods with a non-virtual one.
4. Remove each import or include of the interface file that is no longer needed. Delete each 1 at a time and build.
5. Make `ProductionX` implement the interface. Build it. Check: it implements every method.
6. Build the whole system. Each error is a place that creates the old class. Change each to create `ProductionX`. Check: the build is clean.
7. Run the tests.

**Why it is safe:** every reference to the old name still compiles, because the name now means the interface. The compiler lists every creation site, because an interface cannot be created.

**Limits:** many steps. The creation sites now name a concrete class, so the dependency picture does not improve by itself.

**Debt:** creation sites that name the production class. Move them behind a factory or a constructor parameter later.

## Adapt Parameter

**When:** a method takes a parameter whose type you cannot fake: a third-party type you cannot edit, a sealed or final type with no public constructor, a type tied to 1 technology, or an interface so wide that a fake needs dozens of methods (WELC ch 10, ch 25).

**Procedure:**

1. Read the method. Write down what it needs from the parameter, for example "the first value of field `name`, or nothing". Check: a short list of operations.
2. Design a narrow interface with only those operations. Name it by role, not by technology. Keep each operation close to the present use, so the method body needs only trivial edits.
3. Write a production implementation that wraps the original type and delegates. Put the exact behavior of the old use into the wrapper, including edge cases (empty, missing, many values).
4. Write a fake implementation.
5. Write a test that passes the fake to the method. It does not build yet.
6. Change the method to take the narrow interface. Change each caller to wrap its argument in the production implementation. Check: the build is clean.
7. Run the test and the existing tests. Check: green.

**Why it is safe:** it is not mechanically safe. It is the 1 technique that cannot preserve the signature, because its purpose is to change a parameter type. The risk grows with the distance between the old type and the new interface. Prefer the version you are most sure of over the version with the best structure. Do the diff review of [safe-edit-disciplines.md](safe-edit-disciplines.md) twice.

**Limits:** production code gets a wrapping step. If an element type inside a collection is also sealed, wrap each element too (Skin and Wrap, [libraries.md](libraries.md)). A mock library for the wide interface is an alternative, but it keeps the low-level type in production code.

**Debt:** a wrapper class with no direct test. Cover it with a contract test ([libraries.md](libraries.md)).

## Primitivize Parameter

**When:** you must add new logic to a class that is far too costly to bring into a test harness now, and the new logic needs only simple data from it (WELC ch 25). This is a last resort. Adding the code to a tested class, or a new tested class, is better.

**Procedure:**

1. Write a free function that does the new work on plain data (numbers, strings, lists, small records). Develop it test-first. Check: its tests pass.
2. Add a method to the class that builds the plain data from its own state and calls the free function. Keep that method a mechanical conversion with no decisions. Check: the method has no branch.

**Why it is safe:** the new logic is fully tested. The conversion method is untested, so it must stay trivial.

**Limits:** it exposes the internal representation, splits the class's logic, adds untested conversion code, and copies data. It postpones the real dependency work.

**Debt:** high. Record a plan to bring the class under test and fold the function back in, or wrap it in a small class.

## Parameter problems that are not 1 technique

**Onion parameter.** To build the argument you need objects that need more objects (WELC ch 9). Ask what the code under test needs from the argument. If nothing, use Pass Null. If simple behavior, apply Extract Interface or Extract Implementer to the direct argument type only. Do not go deeper into the chain. Check: the fake implements only the methods of the direct type that the code calls.

**Aliased parameter.** Extract Interface would need an interface for each class in a hierarchy, because the object is also stored in a field of a base type (WELC ch 9). Ask why the dependency is bad: creation, a side effect, or speed. Cut only the bad methods: subclass the argument class in the test, and override only the method with the side effect. If the side effect is mixed with needed logic in 1 method, extract it into its own method first.

**Construction blob.** A constructor creates several objects and builds more objects from them (WELC ch 9). Do not move the creation to the callers without tests. Choose by language:

1. A language that dispatches overrides from a constructor: Extract and Override Factory Method.
2. C++: Supersede Instance Variable, or Extract and Override Getter if the constructor does not use the object.
3. A language with no inheritance: a second constructor that takes the inner object (Parameterize Constructor), with the old constructor kept. See [rust.md](rust.md).
