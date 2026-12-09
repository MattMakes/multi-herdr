# Object techniques, part 2: globals, statics and methods

Part 1 is [catalog-object-techniques-1.md](catalog-object-techniques-1.md): construction and parameters. The same rules apply here. Do each technique before tests exist, with the disciplines of [safe-edit-disciplines.md](safe-edit-disciplines.md). Examples are pseudo-code. For Rust, read [rust.md](rust.md). For TypeScript, read [typescript.md](typescript.md).

Every entry has 5 parts: when, procedure, why it is safe, limits, debt.

## Subclass and Override Method

**When:** a method that the test does not care about does harm (a side effect, a hard dependency), or the test must see a value that a method produces (WELC ch 25). Most techniques in this file are a form of this one.

**Procedure:**

1. Name what must be separated or sensed. Find the smallest set of methods whose override does it. Prefer methods that exist already. Check: a list of 1 to 3 methods.
2. Make each method overridable: virtual in C++, non-final in Java, overridable in .NET, not `#private` in JavaScript.
3. Widen its visibility as far as a subclass needs, and no further. Java and C# need protected. TypeScript needs protected, not private.
4. Write a test subclass that overrides only those methods. The override does nothing, returns a test value, or records its arguments. Check: the test subclass builds in the harness.
5. Use the test subclass in the test.

```text
class TestableBilling extends Billing:
    sent = []
    override send_invoice(invoice):
        sent.append(invoice)          # sensing, no mail goes out
```

**Why it is safe:** production code changes only in modifiers (virtual, protected, not final). Production still runs its own methods.

**Limits:** an override that removes behavior is valid only when the test does not check that behavior. A test of message content cannot use an override that returns an empty message. How well it works depends on the factoring of the class: sometimes the side effect is in a small method, sometimes in a large one. Extracting new methods only to override them carries its own risk. The "paper view" helps: any group of statements that you could extract into a method is a place a test subclass could replace. Not available in a language with no inheritance. See [rust.md](rust.md).

**Debt:** wider visibility and overridable methods that only tests override. Narrow them when the dependency comes in through a parameter.

## Extract and Override Call

**When:** 1 call inside a method, often to a static method or a global function, is the only problem. You want to stop its side effect or sense its arguments (WELC ch 4, ch 25). When many calls in the class go to the same global, use Replace Global Reference with Getter.

**Procedure:**

1. Find the declaration of the called function. Copy its signature exactly. Check: parameters and return type match character for character.
2. Add a new method on the current class with the copied signature. Make it overridable. In C++, call the global with the `::` prefix, so the call does not reach the new method.
3. Move the call into the new method body, unchanged. Replace the original call with a call to the new method. Check: the arguments at the call site did not change.
4. In a test subclass, override the new method to return a test value, record its arguments, or do nothing.

**Why it is safe:** the new method's body is the old call. The call site passes the same arguments. An Extract Method tool makes the move trivial.

**Limits:** the override can drift from the real behavior. Keep it minimal.

**Debt:** a 1-line delegating method that exists for tests. Replace it with an injected dependency later.

## Replace Global Reference with Getter

**When:** a class uses 1 global (a static call such as a singleton accessor counts as a global) in several places, and the test needs a different object (WELC ch 25).

**Procedure:**

1. Name the global reference. Check: a text search lists every use in the class.
2. Write a getter in the class that returns the global. Make it overridable.
3. Replace every reference to the global in the class with a call to the getter. Check: the search from step 1 finds the global only in the getter.
4. Write a test subclass that overrides the getter and returns a fake.

**Why it is safe:** the getter returns exactly the global. Every reference goes through 1 point.

**Limits:** you still need a fake of the global's type. When the global is a singleton with a private constructor, make the constructor protected so a fake can subclass it, or apply Extract Interface to its class.

**Debt:** a getter that only tests override. Replace it with constructor injection when tests exist.

## Introduce Static Setter

**When:** code reaches a global, a singleton or a global factory, many classes do the same, and you cannot pass the dependency in everywhere now (WELC ch 9, ch 25).

**Procedure for a singleton:**

1. Ask why the class is a singleton. Valid reasons: 1 such thing exists in the world, 2 instances cause harm, or 2 instances cost too much. Often it is only a global variable. Check: you can write the reason.
2. Make the constructor protected (or public if the reason is only "a global variable"), so a test can create a subclass.
3. Add a static setter, for example `set_testing_instance(x)`. It releases the old instance correctly, then stores the new one.
4. If the singleton's public methods can put it in the state the test needs, create a real instance in test setup, fill it, and set it.
5. If the singleton does work a test must not run, write a test subclass that overrides that work (Subclass and Override Method).
6. Set the instance in test setup. Reset it in teardown. Check: each test starts from the same state.
7. Guard the setter: add a check that searches for calls to it outside test code, or a run-time alarm when it runs in production.

**Procedure for a plain global variable:** replace the object in the test directly. If the reference is constant or final, remove that qualifier, and mark it as "test access only".

**Procedure for a global factory that returns a new object on each call:**

1. Define an interface for the factory operation.
2. Give the factory a static field of that type. Set it to an object that makes the production product.
3. Make the static factory method delegate to the field.
4. Add a static setter for the field. Tests set a fake factory.

**Resetting instead of setting:** when the singleton's public methods let a test set its state, and it uses no outside resource, add `reset_for_testing()` that clears the stored instance. Call it in setup and teardown (WELC ch 9). Each test then gets a new instance on first use.

**Why it is safe:** production never calls the setter, so the accessor returns the same object as before.

**Limits:** the setter changes state that every test in the process shares. Under parallel tests, 1 test can see the fake of another. Read [hidden-inputs.md](hidden-inputs.md), "Global seams under parallel tests", before you use it. A test flag or conditional compilation inside the singleton is the worse alternative: it spreads. A library singleton cannot take a setter. Wrap it ([libraries.md](libraries.md)). Extract Interface on the singleton changes the field type and the accessor return type: a large change for little gain.

**Debt:** high. A test-only setter, a relaxed constructor, and a global that remains. Plan to pass the dependency in (Parameterize Constructor, Parameterize Method) and delete the setter.

## Encapsulate Global References

**When:** code reads or writes global variables, or calls free functions, and the test needs to change what they are. Use it when the globals are used across many methods or classes. When they are used in 1 method, Parameterize Method is smaller (WELC ch 19, ch 25).

**Procedure for global data:**

1. Choose the globals to wrap. Globals that are used together, or changed near each other, belong in 1 class.
2. Create a class to hold them. Name it for the methods it will hold one day. A good name is enough.
3. Copy the global declarations into the class as public members. Keep their names. Move any initialization into the class.
4. Comment out the original global declarations.
5. Declare 1 global instance of the new class.
6. Build. Each error is a reference to an old global. Fix each one by a prefix with the instance name. Check: the build is clean, and each edit is only a prefix.
7. Give the code a way to receive another instance: Introduce Static Setter, Parameterize Constructor, Parameterize Method, or Replace Global Reference with Getter.

**Procedure for free functions:**

1. Create an interface with 1 method for each free function the code calls.
2. Write a production implementation whose methods only call the free functions. Each method returns what the free function returns.
3. Write a fake that holds test data.
4. Make the client receive the interface (Parameterize Constructor). Production passes the real implementation.

**Why it is safe:** the data and its names do not change. Only the access path changes, and the compiler finds each access. Leave logic where it is. Move only data or tiny methods while no tests exist.

**Limits:** the intermediate code is uglier: a prefix on every reference. Wrapping free functions as static methods, or as free functions that call other free functions, gives no seam. Only the interface form gives an object seam.

**Debt:** 1 global instance that remains. Pass it in, then delete the global.

## Introduce Instance Delegator

**When:** code calls static methods, often on a utility class, that a test cannot allow (WELC ch 25).

**Procedure:**

1. Name the static method. Check: 1 method.
2. Add an instance method to the same class with the same signature and a name that does not clash. It only calls the static method.
3. Give the code under test an instance of the class, with Parameterize Method or Parameterize Constructor.
4. Change the static calls in the code under test to calls on the instance. Check: the arguments did not change.
5. In the test, pass a subclass or a fake that overrides the instance method.

**Why it is safe:** the instance method only delegates. Production passes a real instance that does what the static call did.

**Limits:** you need a way to create the object outside and pass it in. A class with many statics and a few instance delegators looks odd.

**Debt:** the delegators. When every call goes through them, move the bodies into the instance methods and delete the statics.

## Expose Static Method

**When:** you must change a method, its class cannot be built in a test, and the method uses no instance data and no instance methods (or only ones that can also become static) (WELC ch 10, ch 25). When the method is large, or uses instance state, use Break Out Method Object.

**Procedure:**

1. Write a test that calls the method as a static method of the class. It does not build yet.
2. Extract the method body into a new static method. Copy the body and the signature. Give it a new name, for example from a parameter name (`validate(packet)` becomes `validate_packet(packet)`). The old method calls the new one.
3. Build.
4. If errors show that the body uses instance data or instance methods, check whether those can also become static. If they can, make them static and build again. If they cannot, stop and use Break Out Method Object.
5. Restrict the new method's access as far as the test allows.

**Why it is safe:** the compiler rejects a static method that touches instance state. The old method stays as a delegate.

**Limits:** copy the body, never retype it. A retyped condition can invert silently. A public static invites calls from everywhere.

**Debt:** a static method whose owner is not clear. It is a candidate to move later, for example onto the parameter's class.

## Break Out Method Object

**When:** a long method needs a change, its class is hard to build in a test, and the method is too large or uses too much instance state for Expose Static Method (WELC ch 10, ch 25).

**Procedure:**

1. Create a new class for the method's code.
2. Give it a constructor whose parameters are an exact copy of the method's parameters. If the method uses instance data or methods of the original class, add a reference to the original object as the first parameter.
3. Declare 1 field for each constructor parameter, of exactly the same type. Make the declarations by a copy of the parameter list. Assign each parameter to its field.
4. Add an empty method with no parameters, for example `run`.
5. Copy the old method body into `run`. Build.
6. Each error is a use of the original class's state or methods. Route it through the stored reference. Make a private method of the original class public, or add a getter, in place of making a field public.
7. When the new class builds, change the original method to create the new object with its own arguments (and itself) and call `run`. Check: the original method is 2 lines.
8. If the original class still blocks the test, apply Extract Interface to the reference type.

Variants: if the method uses no instance state, no back reference is needed. If it uses only data, pass a small data class in place of the back reference.

**Why it is safe:** the body and the parameters move by copy. The compiler lists every reference the move broke. Callers see no change.

**Limits:** the original class gains public methods that only its method object uses. A method object that holds references must not outlive the call.

**Debt:** widened visibility on the original class and a back reference. Narrow them when the method object becomes its own design unit.

## Pull Up Feature

**When:** you need to work on a cluster of methods, and the dependencies that block building the class do not touch that cluster (WELC ch 25). It is less work than repeated Expose Static Method.

**Procedure:**

1. Name the methods to pull up.
2. Create an abstract superclass for the class.
3. Copy the methods to the superclass. Build.
4. For each missing reference the compiler reports (fields, helper methods), copy it to the superclass too. Check: the build is clean.
5. Write a test subclass of the abstract class, with any methods the test needs to set up state.

**Why it is safe:** the methods move by copy, the compiler lists every missing piece, and production still creates the original class, which inherits the same methods.

**Limits:** features are now spread over 2 classes. Keep the superclass abstract, so every concrete class is one that something creates.

**Debt:** a weak class split. Later, move the bad dependency into its own object and fold the classes together.

## Push Down Dependency

**When:** a class has dependencies (for example UI calls) spread through it, and overriding a few methods is not enough (WELC ch 25).

**Procedure:**

1. Try to build the class in the harness. Name each dependency that breaks the build.
2. Create a new subclass with a name for the environment of those dependencies, for example `DesktopReport`.
3. Copy the fields and methods that hold the dependencies into the new subclass. In the original class, make those methods protected and abstract. Make the original class abstract.
4. Build. Each error is a creation of the original class. Change each one to create the environment subclass.
5. Write a test subclass of the original class. Build the tests. Check: the test subclass can be created.

**Why it is safe:** the dependent code moves by copy. Production creates the environment subclass, which has the same behavior.

**Limits:** every production creation site changes. That is a wide edit when creation is spread.

**Debt:** an inheritance split by environment. Under tests, pull the pure parts back up, and delegate the remaining environment calls to a separate object.

## Extract command and query methods (undetectable side effect)

**When:** a method returns nothing, and its effects go only to other objects (a window, a text field, a socket). The test has no place to sense the work (WELC ch 10).

**Procedure:**

1. Extract the whole body into a new method that takes plain values. Keep the framework callback (an event handler) as a thin caller that unpacks the event and calls the new method.
2. If a problem object is a local, make it a field, so extracted methods can reach it.
3. Extract each block that uses the problem object into its own method. Make each one a command (changes state, returns nothing) or a query (returns a value, changes nothing). Never both.
4. Name each method for what it does for this class, not for the UI part it touches.
5. Write a test subclass, or a fake behind an interface, where commands record their input and queries return test values.
6. Call the extracted method in the test. Assert on the records.

Use an Extract Method tool where you can. The hand edits between tool steps are the riskiest part.

**Why it is safe:** each step is an extract-method refactoring. Production calls the same code in the same order.

**Limits:** the extracted methods can be awkward, for example a method that breaks when called twice. The class stays tied to the UI framework.

**Debt:** awkward method boundaries and poor names. Fix them under tests.
