# Enforcing context boundaries in code

Run 2 of `ddd-balance` adds 1 architecture fitness test per boundary to Slice 0 of `09-code/implementation-plan.md`. This file says how to write those tests for each stack. Pick the section for the target stack in `09-code/code.json`. Name the tool, the rule type and the baseline file in each Slice 0 line.

## 1. The frozen baseline workflow

A new rule on an existing codebase finds old violations. A rule that fails on day 1 gets switched off. Use this workflow for every tool:

1. Add the boundary rule: 1 rule per cross-context boundary from `03-decompose` relationships and `06-organise` deployables.
2. Run the tool once and record every existing violation in a baseline file. Commit the baseline.
3. In CI, fail only on new violations: violations that are not in the baseline.
4. Keep the baseline shrink-only. A fix removes its entry. Nobody adds an entry to pass CI. Review each baseline diff: lines may only go away.

Greenfield code starts with an empty baseline. The rule then fails on the first violation.

Slice 0 must contain the words "frozen baseline", "new violations" and "shrink-only". `ddd balance final` checks for them.

Example Slice 0 lines for a Java system:

```
- R1 fitness test: ArchUnit rule `ordering` must not depend on `invoicing..internal..` (frozen baseline in `archunit_store/`).
- R2 fitness test: Spring Modulith `ApplicationModules.of(App.class).verify()` covers `shipping` -> `customers`.
- Rule: record a frozen baseline of existing violations, commit it, fail CI only on new violations, keep the baseline shrink-only.
```

## 2. Java and Kotlin: ArchUnit

- Write each boundary as an `ArchRule`, for example `noClasses().that().resideInAPackage("..ordering..").should().dependOnClassesThat().resideInAPackage("..invoicing.internal..")`.
- Wrap it: `FreezingArchRule.freeze(rule)`. The first run stores the current violations. Later runs fail only on violations not in the store, and remove entries that are fixed.
- Configure the store in `archunit.properties`:
  - `freeze.store.default.path=archunit_store` (commit this folder);
  - `freeze.store.default.allowStoreCreation=false` in CI, so a missing store fails the build and does not quietly create a new baseline. Set it to `true` only for the 1 local run that creates the store;
  - `freeze.store.default.allowStoreUpdate=true`, so fixed violations leave the store and it shrinks.
- Kotlin uses the same API on the JVM bytecode.

## 3. Java with Spring: Spring Modulith

- Each direct sub-package of the application's main package is an application module. Map 1 bounded context to 1 module.
- In a test, call `ApplicationModules.of(Application.class).verify()`. It fails on cycles between modules, on access to types outside a module's API, and on dependencies that a module does not allow.
- For a softer start, call `ApplicationModules.of(Application.class).detectViolations()`. It returns the violations without throwing, so you can compare them with a committed baseline list and fail only on new ones.
- Expose a module's public types with `@NamedInterface` on a package or type. Restrict who a module may use with `@ApplicationModule(allowedDependencies = { "invoicing", "customers::api" })` in `package-info.java`.

## 4. Python: import-linter

- Configure contracts in `.importlinter`, `setup.cfg` or `pyproject.toml` (`[tool.importlinter]`). Run `lint-imports` in CI.
- `independence` contract: the listed modules (1 per context) must not import each other. Use it for peer contexts.
- `layers` contract: higher layers may import lower layers, not the reverse. Use it for the layers inside 1 context, or for an upstream/downstream order between contexts.
- `forbidden` contract: a source module must not import the listed modules. Use it for 1 directed boundary, for example `shipping` must not import `customers.internal`.
- Frozen baseline: list each existing violating import in the contract's `ignore_imports` (for example `shipping.address -> customers.models`). Commit the file. Remove lines as they are fixed. Do not add lines to pass CI.

## 5. TypeScript and JavaScript: dependency-cruiser

- Write each boundary as a `forbidden` rule in `.dependency-cruiser.js` with `from.path` and `to.path` patterns per context.
- Create or update the baseline: `depcruise src --config --baseline`. It writes `.dependency-cruiser-known-violations.json` by default. Commit it.
- In CI: `depcruise src --config --ignore-known`. Known violations drop to severity `ignore`; new ones fail.
- Keep it shrink-only: `depcruise src --config --baseline --baseline-mode shrink-only`. It removes fixed violations from the baseline and never adds new ones. `--baseline-mode full` replaces the whole baseline: do not use it in CI.
- Rules with `reachable: true` work with `--ignore-known`. The old problem with that combination (issue #998) was fixed in 16.10.4. Use 16.10.4 or newer and do not describe it as a current limitation.

## 6. TypeScript monorepos: Nx and ESLint

- Nx: tag each project by context and layer in `project.json` (`"tags": ["context:ordering", "type:domain"]`). In the ESLint config, set the rule `@nx/enforce-module-boundaries` with `depConstraints`, for example `{ "sourceTag": "context:shipping", "onlyDependOnLibsWithTags": ["context:shipping", "context:shared-kernel"] }`.
- Plain ESLint: `no-restricted-imports` with `patterns` blocks imports of another context's internal folders.
- Frozen baseline for both: ESLint has no baseline store of its own. Keep a committed list of known violations, or use ESLint's bulk suppressions file where your ESLint version has it. Fail on any violation not in the list. Shrink the list only.

## 7. .NET: NetArchTest

- Write a test per boundary: `Types.InAssembly(typeof(Order).Assembly).That().ResideInNamespace("Shop.Shipping").ShouldNot().HaveDependencyOn("Shop.Customers.Domain").GetResult()`.
- `HaveDependencyOn` matches the namespace you give and every namespace under it. Check the exact prefixes: a too-short prefix blocks more than you intend.
- A rule passes vacuously when the selector matches no types. Assert first that the selection is not empty, for example `Types.InAssembly(...).That().ResideInNamespace("Shop.Shipping").GetTypes()` has at least 1 type.
- NetArchTest has no freeze store. Keep a checked-in allowlist file of existing violating type names. The test fails on `GetResult().FailingTypeNames` entries that are not in the allowlist. Remove entries as they are fixed.
- Project references in `.csproj` files are a 2nd, compiler-enforced layer: 1 project per context, and no reference to another context's domain project.

## 8. Unity: assembly definitions

- Put each context in its own `.asmdef`. A context can use only the assemblies listed in its `references`.
- Set `"autoReferenced": false`, so the predefined `Assembly-CSharp` does not see the context by default.
- Set `"noEngineReferences": true` on pure domain assemblies, so domain code cannot depend on `UnityEngine`.
- The compiler enforces these rules. The baseline is the current `references` list: removing a reference is the shrink step.

## 9. Unreal Engine: module `Build.cs`

- Put each context in its own module. Prefer `PrivateDependencyModuleNames` over `PublicDependencyModuleNames`: a private dependency does not leak to the modules that depend on yours.
- Treat each entry in `CircularlyReferencedDependentModules` as a coupling finding. It exists for legacy circular modules only. Never add it in new code. List existing entries as the baseline and remove them over time.

## 10. Go: `internal/` packages

- The Go compiler forbids an import of a package under `internal/` from outside the tree rooted at the parent of `internal/`. Put each context's implementation under `<context>/internal/` and expose only its API package.
- No baseline is needed for new code: the build fails at once. For existing violations, move code in steps and keep a short list of packages still outside `internal/`.

## 11. C and C++: CMake

- Make 1 library target per context. Link dependencies with `target_link_libraries(<target> PRIVATE <dep>)` when they are an implementation detail. `PRIVATE` keeps the dependency out of the target's link interface, so consumers do not inherit it.
- Use `PUBLIC` only when the dependency appears in the target's public headers. Use `INTERFACE` for header-only API targets.
- Baseline: the current `PUBLIC` links between context targets. Convert them to `PRIVATE`, or remove them, over time.

## 12. Brownfield diagnostics: code-maat change coupling

Static rules find import dependencies. Change coupling finds files that change together, which shows hidden functional or model coupling. Use it on an existing codebase before you rate strength in Run 1 or Run 2.

- Export the history: `git log --all --numstat --date=short --pretty=format:'--%h--%ad--%aN' --no-renames > git.log`. Read it with `-c git2`.
- `-a coupling`: pairs of modules that change in the same commits, with a degree in percent.
- `-a soc` (sum of coupling): how many other modules each module changes with.
- `-g contexts.txt`: a grouping file that maps paths to contexts (1 line per context, for example `src/ordering => ordering`). The analysis then reports coupling between contexts, not files.
- Defaults to know: `--min-coupling 30` (percent), `--max-changeset-size 30` (larger commits are skipped), `--min-revs 5` and `--min-shared-revs 5`.
- 2 contexts in different deployables with high change coupling are evidence for `functional` or `model` strength. Cite the coupling degree in `strength_evidence`.
