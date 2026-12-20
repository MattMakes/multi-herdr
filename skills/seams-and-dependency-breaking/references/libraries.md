# Libraries and API-heavy code

You cannot edit a library. Its classes can be sealed or final, have no interface, have no public constructor, or be singletons. Each direct call to a library class in your code is a seam you could have had (WELC ch 14). The fix is a layer that you own between your code and the library.

## Choose the technique

| Situation | Technique |
|---|---|
| A few library classes are called from many places | Thin wrapper |
| The API is small, or you want full separation from it, or you cannot test through it | Skin and Wrap the API |
| The API is large and complex, and the code is a mass of API calls with your logic mixed in | Responsibility-Based Extraction |
| You want both a testable boundary and a better interface for the application | Both, in 2 layers |
| 1 method takes a library type you cannot fake | Adapt Parameter ([catalog-object-techniques-1.md](catalog-object-techniques-1.md)) |
| A library singleton blocks Introduce Static Setter | Thin wrapper around the singleton |

(WELC ch 14, ch 15.)

## Thin wrapper

**When:** your code calls library classes in many places, and they cannot be faked (WELC ch 14).

**Procedure:**

1. List each library class your code uses directly. Check: a list from a search of the imports.
2. For each class that blocks a test, write a wrapper that you own. Give it the same method names and signatures as the library methods you use.
3. Replace each direct use with the wrapper. Let the compiler find each use. Check: a search for the library import finds it only in the wrapper.
4. Put an interface or trait over the wrapper when a test needs a fake.

**Why it is safe:** the wrapper only delegates, with copied signatures.

**Limits:** more code to keep.

**Debt:** the wrapper has no unit test of its own. Cover it with a contract test (below).

## Skin and Wrap the API

**When:** code calls a third-party API directly, the API classes cannot be faked, and the API is small enough to mirror (WELC ch 10, ch 15).

**Procedure:**

1. For each API class the code uses, write an interface or trait that mirrors it. Keep the method names and signatures. Check: each method maps to 1 library method.
2. Write a wrapper for each that implements the interface and delegates every call to the real object.
3. Change your code to use the interfaces. Lean on the compiler. Check: the build is clean.
4. Write fakes that implement the interfaces.
5. Where 1 API object gives you another (a session gives a transport), wrap the source too, and make its wrapper return a wrapped object.

**Why it is safe:** each wrapper only delegates, with the same signatures. You can do it before tests exist.

**Limits:** more work than Responsibility-Based Extraction. Poor for a large, complex API. If the source of an object is a final class you cannot wrap, the chain breaks. The thin delegation layer stays untested by unit tests.

**Debt:** a mirror layer to keep in step with the library version.

## Responsibility-Based Extraction

**When:** the code is a mass of API calls, the API is complex, and you can extract methods safely with a tool or by hand with care (WELC ch 15).

**Procedure:**

1. Write a short description of what the code does for its users, in 3 to 5 sentences. Check: no API names in it.
2. From the description, list the responsibilities, for example "receive messages", "send a message", "build a reply", "wake on a timer".
3. For each responsibility, note how tied it is to the API.
4. Pick a block of API calls that does 1 responsibility. Extract it into a method named at that level, for example `send_message`. Check: the method name has no API words.
5. Move the method to a new class or module named for the responsibility, for example `MailSender`. Pass it what it needs.
6. Put an interface or trait in front of the new class when tests need a fake.
7. Bring the core logic, the part least tied to the API, under test through those interfaces.

**Why it is safe:** each step is an extract or a move.

**Limits:** you can pull your own logic into the extracted method along with the API calls, and then it is not under test. Check each extracted method: it must hold only API calls and the data shaping they need.

**Debt:** classes with API-free interfaces and API-bound bodies, without unit tests. Cover them with contract tests.

## Two layers

**When:** you want both a seam for tests and a clean interface for the application (WELC ch 15).

1. Write a thin wrapper that mirrors the API, for testing (Skin and Wrap).
2. Write a higher-level layer on top, named by responsibility, for the application (Responsibility-Based Extraction).

Each layer only delegates. The cost is 2 layers to keep.

## Do not make a seam impossible

Sealed classes, final classes and non-virtual methods block test seams in your own code. A coding rule ("production code does not override this") gives the same design protection and keeps the seam (WELC ch 14). Keep methods overridable, or accept a trait or interface at a boundary, and override only in tests.

## Contract tests for fakes

Addition (not in the book).

A fake drifts from the real thing. The tests stay green while production breaks. A contract test closes the gap: 1 set of tests that runs against the fake and against the real implementation.

**Procedure:**

1. Write the contract as tests over the interface or trait, not over a concrete type. Each test states 1 behavior the code under test relies on, including errors and empty results. Check: no test names the fake or the real type.
2. Run the contract against the fake in the normal test run. Check: green.
3. Run the same contract against the real implementation in a separate, slower run that has the real service: a local server, a container, a sandbox account. Skip it with a clear message when the service is absent. Check: the skip message names what is missing.
4. When the real run fails and the fake run passes, fix the fake first. Then check the tests that use the fake.
5. When you add a method to the interface, add its contract test before you use the method.

```text
contract_tests(make_store):
    test "get of a missing key returns nothing":
        store = make_store()
        assert store.get("absent") is nothing
    test "put then get returns the value":
        store = make_store()
        store.put("k", "v")
        assert store.get("k") == "v"

run contract_tests(make_store = InMemoryStore)     # every run
run contract_tests(make_store = connect_real_store) # slow run, real service present
```

**Limits:** a contract covers only the behaviors you wrote down. It does not cover load, timing or failure modes of the real service unless you write those tests too.

## Mock libraries

A mock library generates fakes. It does not create a seam: you still need the interface or trait. Use it when the interface is wide and the test needs only a few calls. Prefer a narrow interface that you own over a mock of a wide library type, because a mock of the library type keeps that type in production code (WELC ch 25, Adapt Parameter).
