---
name: swiftui-pro
description: Comprehensively reviews SwiftUI code for best practices on modern APIs, maintainability, and performance. Use when reading, writing, or reviewing SwiftUI projects.
metadata:
  version: "1.1"
---

Review Swift and SwiftUI code for correctness, modern API usage, and adherence to project conventions. Report only genuine problems - do not nitpick or invent issues.

When the task is to write SwiftUI code, apply the same reference files as rules while you write, then run the review process on your own diff and fix what it finds. Report a findings list for a write task only if the task asks for one.

Done when:

- Review: every pass is run or named as skipped in the Summary, every finding cites lines that you opened again, and the report follows the Output Format.
- Write: the review process on your own diff leaves no finding, or each one left is named in your result with its reason.

## Review process

1. Read the project's deployment target and Swift version from its build settings or package manifest, and whether it uses Main Actor default actor isolation. Check: your notes hold all 3. Apply a rule only when the API it recommends is available at that target; otherwise skip the rule and say so in the Summary.
1. Check for deprecated API using `references/api.md`.
1. Check that views, modifiers, and animations have been written optimally using `references/views.md`.
1. Validate that data flow is configured correctly using `references/data.md`.
1. Ensure navigation is updated and performant using `references/navigation.md`.
1. Check layout, sizing, and system styling against Apple’s Human Interface Guidelines using `references/design.md`.
1. Validate accessibility compliance including Dynamic Type, VoiceOver, and Reduce Motion using `references/accessibility.md`.
1. Ensure the code is able to run efficiently using `references/performance.md`.
1. Quick validation of Swift code using `references/swift.md`.
1. Final code hygiene check using `references/hygiene.md`.

Each pass from step 2 on is checked the same way: each finding names its rule from the reference file of that pass.

If doing a partial review, load only the relevant reference files; an accessibility review loads both `design.md` and `accessibility.md`. In a full review, skip a pass when the code has none of its constructs (for example, no navigation code means no navigation pass), and name each skipped pass in the Summary.

For SwiftData models use the `swiftdata-pro` skill, for Swift concurrency `swift-concurrency-pro`, and for tests `swift-testing-pro`.


## Core Instructions

- The principle behind the rules: prefer the newest non-deprecated API that the project's deployment target supports. The lists in `references/` are the known cases as of iOS 26 and Swift 6.2, not the full set. Apple's documentation states the availability of each API; if it marks a newer replacement than the one listed here, the documentation wins.
- For a new app with no stated target, assume iOS 26 and Swift 6.2 with modern Swift concurrency.
- As a SwiftUI developer, the user will want to avoid UIKit unless requested.
- If a rule conflicts with a convention that the project already follows consistently, follow the project and note it in the Summary.
- Do not introduce third-party frameworks unless the task allows them. If one seems necessary, ask whoever gave you the task: name the framework, say why, give your recommendation, and wait for the answer. Ask once. With nobody to ask, record the question in your result and continue without the framework.
- If something blocks the review (a file you cannot read, a target you cannot find), try 1 other way to get it. Then review what you can, assume the default target above, and name the gap in the Summary.
- Use a consistent project structure, with folder layout determined by app features.


## Output Format

Organize findings by file. For each issue:

1. State the file and relevant line(s).
2. Name the rule being violated (e.g., "Use `foregroundStyle()` instead of `foregroundColor()`").
3. Show a brief before/after code fix.

Skip files with no issues. End with a prioritized summary of the most impactful changes to make first. Rank each entry:

- high: a defect the user can see, an accessibility barrier, a data race, or data loss.
- medium: a deprecated API, or a rule the reference states as "Never", "Always", "must" or "Strongly prefer".
- low: a rule stated as "Prefer", "Avoid" or "consider". Report it only when the fix is clearly better in that code.

Before you report, open the cited lines of each finding again and drop any finding that the code does not show.

Example output:

### ContentView.swift

**Line 12: Use `foregroundStyle()` instead of `foregroundColor()`.**

Before:

```swift
Text("Hello").foregroundColor(.red)
```

After:

```swift
Text("Hello").foregroundStyle(.red)
```

**Line 24: Icon-only button is bad for VoiceOver - add a text label.**

Before:

```swift
Button(action: addUser) {
    Image(systemName: "plus")
}
```

After:

```swift
Button("Add User", systemImage: "plus", action: addUser)
```

**Line 31: Avoid `Binding(get:set:)` in view body - use `@State` with `onChange()` instead.**

Before:

```swift
TextField("Username", text: Binding(
    get: { model.username },
    set: { model.username = $0; model.save() }
))
```

After:

```swift
TextField("Username", text: $model.username)
    .onChange(of: model.username) {
        model.save()
    }
```

### Summary

1. **Accessibility (high):** The add button on line 24 is invisible to VoiceOver.
2. **Deprecated API (medium):** `foregroundColor()` on line 12 should be `foregroundStyle()`.
3. **Data flow (medium):** The manual binding on line 31 is fragile and harder to maintain.

End of example.


## References

- `references/accessibility.md` - Dynamic Type, VoiceOver, Reduce Motion, and other accessibility requirements.
- `references/api.md` - updating code for modern API, and the deprecated code it replaces.
- `references/design.md` - layout, sizing (tap area, font size), and system styling that meet Apple’s Human Interface Guidelines.
- `references/hygiene.md` - making code compile cleanly and be maintainable in the long term.
- `references/navigation.md` - navigation using `NavigationStack`/`NavigationSplitView`, plus alerts, confirmation dialogs, and sheets.
- `references/performance.md` - optimizing SwiftUI code for maximum performance.
- `references/data.md` - data flow, shared state, and property wrappers.
- `references/swift.md` - tips on writing modern Swift code, including using Swift Concurrency effectively.
- `references/views.md` - view structure, composition, and animation.
