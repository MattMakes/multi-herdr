# Build, link and procedural techniques

These techniques work on the build, the linker, the preprocessor or the language run time, not on object structure. Use them when the code has no object seam (procedural code), or when an object seam needs a wide edit that no test protects (WELC ch 19, ch 25). Their enabling point is often outside the program text, so mark it next to the test.

Every entry has 5 parts: when, procedure, why it is safe, limits, debt. For the Rust form, read [rust.md](rust.md). For TypeScript, read [typescript.md](typescript.md).

## Link Substitution

**When:** a procedural language has no object seam, and you need different bodies for some functions in a test, usually to fake an external library (WELC ch 4, ch 25). Best for "tell" libraries: calls whose return value the caller ignores, such as graphics or notification calls.

**Procedure:**

1. Name the functions to fake. Put them in a separate library if they are not in one already. Check: a list of names and signatures.
2. Write alternative definitions with the same names and signatures.
3. For separation, give each an empty body. If it returns a value, return a success code or a value that keeps the code on the path under test.
4. For sensing, make each append a record (the function name and its arguments) to a list that the test reads. Start with the simplest record a test needs.
5. Change the test build so that it links the alternative definitions in place of the real ones. Production links the real ones. Check: the test executable is separate from the production one.
6. Run the code in the test. Assert on the recorded calls, in order.
7. Next to the test, write which build file selects the fakes.

**Why it is safe:** the code under test is not edited. Only the link input changes.

**Limits:** 1 definition of each function per executable. A fake that must behave differently in 2 tests needs state that the test sets, which gets messy. For "ask" calls, a default return value often sends the code down the wrong path. With C++ classes, name mangling makes it hard. In Java, same-named classes earlier on the class path do the same thing. The seam is not one you would use to vary production behavior.

**Debt:** a fake library to keep in step with the real one, and a separate test executable. Add a contract test ([libraries.md](libraries.md)).

## Definition Completion

**When:** a language separates declaration from definition (C, C++), you want different bodies for a class's methods in a test, and no object seam exists (WELC ch 25). Use it only for the worst tangles, and only for the first break.

**Procedure:**

1. Name the class whose method bodies you want to replace.
2. Confirm that the bodies are in a source file, not in the header.
3. Include the class header in the test source file.
4. Confirm that the class's production source files are not in the test build.
5. Build. The linker lists the missing definitions.
6. Write test definitions in the test source file (empty bodies, fixed return values, or sensing code) until the test build links. Check: the build links.

**Why it is safe:** the production source is not touched. Only the test build changes.

**Limits:** the tests that use these definitions need their own executable, or the duplicate definitions clash at link time. 2 sets of bodies for 1 class confuse a debugger.

**Debt:** high. Duplicate definitions to keep. Delete them soon after the class is under test.

## Header dependencies: build up includes and fake definitions

**When:** a large C++ class needs many headers and depends on classes that are hard to use in a test (WELC ch 9). Use it only for a very large class with severe dependencies, as a test point while you split the class.

**Procedure:**

1. Put the test file in the same directory as the class, so the include paths work.
2. Write a construction test: create the object, with no assertion.
3. Add the missing includes 1 at a time. For each, decide whether you need that dependency. Do not copy every include from the class source file.
4. For a dependency that is hard to use, write empty definitions of its methods in the test file. Do not include its real implementation.
5. Build these tests as a separate test program.
6. Move the fake definitions into a shared header that several test files include.

**Why it is safe:** the production class is not edited.

**Limits:** it does not break dependencies in the code. The fake definitions need upkeep.

**Debt:** a separate test program and fake definitions. Remove them as the classes become testable.

## Replace Function with Function Pointer

**When:** a procedural language has function pointers (C), you must replace a function in tests, and Link Substitution or Definition Completion is too heavy (WELC ch 25). It also gives a seam production can use on purpose.

**Procedure:**

1. Find the declarations of the functions to replace.
2. Before each declaration, declare a function pointer with the same name and signature.
3. Rename each original function declaration, for example with a `_production` suffix.
4. In 1 source file, set each pointer to the renamed function at program start.
5. Build. Each error is an old function body. Rename each body to its new name.
6. Check that every entry point, including each test `main`, runs the initialization before the first call.
7. In the test, set the pointer to a fake. Set it back after the test.

```text
# before:  int store(Record r);
# after:   int (*store)(Record r);          # same name, now a pointer
#          int store_production(Record r);  # the old body
#          at start-up:  store = store_production
```

**Why it is safe:** in C a call through a pointer has the same syntax as a direct call, so no call site changes. The build reports each body that still uses the old name.

**Limits:** a pointer that is not set before first use crashes. Some teams forbid function pointers, because a corrupt pointer jumps to random memory.

**Debt:** low. The pointer table is a real seam. Document it.

## Preprocessing seam and the test block (C and C++)

**When:** a C or C++ function calls a function with a bad side effect, and the dependency is everywhere (WELC ch 4, ch 19).

**Procedure:**

1. Add an include of a new local header at the top of the source file, after the real declarations.
2. In that header, under `#ifdef TESTING`, define a macro with the problem function's name and the same argument count.
3. For separation, make the macro expand to nothing.
4. For sensing, make it store its arguments in variables the test reads.
5. Write the tests as functions with assertions, in a separate file that the source file includes at its end under `#ifdef TESTING`.
6. Write a test `main` that calls each test function. Build the file alone with `TESTING` defined. Run it.
7. When the tests grow, move them to a unit-test framework for the language.

**Why it is safe:** without `TESTING`, the includes add nothing. The function body is not edited.

**Limits:** a macro is text replacement, so it can hide bugs. Conditional compilation makes several programs in 1 file. Keep heavy macro use to code that runs under test.

**Debt:** test includes in a production source file. Remove them when an object seam or a function pointer exists.

## Template Redefinition

**When:** a class holds a concrete dependency that a test cannot use, and the language has generics and type aliases (WELC ch 25). In C++, prefer it only when the code is already a template.

**Procedure:**

1. Name the field types to replace.
2. Make the class generic, with 1 type parameter for each of those types. In C++, move the method bodies into the header.
3. Rename the generic class, for example with an `Impl` suffix.
4. Add a type alias with the original class name, set to the generic class with the original types. Check: every existing reference builds without an edit.
5. In the test, use the generic class with fake types.

**Why it is safe:** the alias keeps every reference on the same concrete types. The compiler checks that each fake supplies every operation the class uses.

**Limits:** in C++, code in headers makes builds slower and wider. In a language with type erasure (TypeScript, Java), a type parameter cannot change which class is created. You must also pass an instance in (Parameterize Constructor).

**Debt:** low in a language that monomorphizes. Rust has a strong form of this technique ([rust.md](rust.md)).

## Text Redefinition

**When:** an interpreted language lets a test reopen a class or a module (Ruby, Python, JavaScript), and you want to replace 1 method for tests with no production edit (WELC ch 25).

**Procedure:**

1. Name the class and the method to replace.
2. At the top of the test file, load the module that defines the class.
3. Below the load, replace the method with a test version.
4. Restore the original method after each test. Check: a test that runs after this file sees the original method.

**Why it is safe:** production source does not change. Only the named method changes.

**Limits:** the replacement lasts until the program ends or until you restore it. A later test can run against it. Under parallel tests in 1 process, it is not safe.

**Debt:** a hidden enabling point in the test file. Replace it with an object seam when the code is under test.

## Code with no classes

Procedural code has few seams, and a local break is often hard. Work outward from a pinch point (WELC ch 19).

**Pinch point first.** A pinch point is a test point where a few tests detect the effects of many change points. The `change-impact-map` skill finds them.

1. Take the pinch point from the impact map. Check: 1 entry function.
2. Get the area behind it into a harness with link seams, and with preprocessing seams where the language has a preprocessor.
3. Write tests at the pinch point with `characterization-tests`.
4. Use those tests as feedback while you change the code.

**New behavior goes in new functions.** Do not add code to an old function that has no tests. Write a new function test-first.

1. Put all computation into a function that returns a value, for example `form_command(...)` returns the message.
2. Write a small function that calls the pure function and passes its result to the dependency, for example `send_command(...)`.
3. Test the pure function directly. Test the small function at a higher level, or not at all.

**Function-pointer struct.** When a new function is mostly a sequence of calls to a dependency, and the order matters:

1. Define a struct with 1 function pointer for each dependency operation, for example `retrieve` and `update`.
2. In production, set the pointers to the real functions.
3. Pass the struct to each function that needs the dependency.
4. In tests, pass a struct whose pointers go to fakes that record each call in order.

In most procedural languages with no function pointers, write that function without a unit test and test it at a higher level.

**Path to objects.** When the language has an object-oriented successor (C to C++):

1. Compile the code as the successor language.
2. Treat the program as 1 object: every function is a method of 1 class. This gives no seam by itself. It is a frame.
3. Wrap the problem global function in a class as a virtual method with the same name and signature. The method calls the global function.
4. Declare 1 global instance of that class. Build. At each error, call the method on the instance.
5. Wrap the calling function in a class. Apply Parameterize Constructor: the default constructor uses the global instance, a second constructor takes the instance.
6. In tests, pass a test subclass.

This is Encapsulate Global References applied to procedural code ([catalog-object-techniques-2.md](catalog-object-techniques-2.md)). The result is not good design. It is a wedge to break dependencies.
