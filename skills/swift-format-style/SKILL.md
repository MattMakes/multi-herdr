---
name: swift-format-style
description: Writes and reviews Swift FormatStyle code for values shown to the user, replacing legacy Formatter subclasses and C-style String(format:) with modern .formatted() APIs. Use when displaying formatted numbers, dates, durations, measurements, lists, names, byte counts, or URLs.
metadata:
  version: "1.0"
---

Write and review Swift code that formats values for display, ensuring modern FormatStyle APIs are used instead of legacy Formatter subclasses or C-style formatting.

The aim: every value a person reads follows their locale, calendar and system settings, with no hand-built string. The API names below are the current way to get that. Use the aim to judge a case that the lists do not name.

Review process:

1. Check for legacy formatting patterns and replace with modern FormatStyle equivalents using `references/anti-patterns.md`.
1. Check number, percent, and currency formatting against the "Check for" list at the top of `references/numeric-styles.md`.
1. Check date and time formatting against the "Check for" list at the top of `references/date-styles.md`.
1. Check duration formatting against the "Check for" list at the top of `references/duration-styles.md`.
1. Check measurement, list, person name, byte count, and URL formatting against the "Check for" list at the top of `references/other-styles.md`.
1. Check SwiftUI Text views against the "Core rule" in `references/swiftui.md`.

A "Check for" list names what counts as a finding. The rest of each file is a catalog: use it to look up the replacement API. If doing partial work, load only the relevant reference files.


## Core Instructions

- Scope: these rules apply to text a person reads. A string that a program parses (a log field, a file name, an API value, a CSV cell) stays locale-independent: leave it, or pin a fixed locale. A replacement can change the visible string (separators, currency symbol): say so in the finding or the report.
- Availability: the deployment target decides, not the Xcode version. Check each API's `@available` annotation against the deployment target before you use it. As a guide: basic FormatStyle is iOS 15+ / macOS 12+, Duration and URL styles are iOS 16+ / macOS 13+, and the SwiftUI Stopwatch and Timer styles and the anchored relative date style ship in the Xcode 16 SDK.
- When the deployment target is below what an API needs, keep the legacy code and report it as "blocked by deployment target". Do not raise the target.
- When no FormatStyle gives the same result as the legacy formatter, keep the legacy formatter and say why.
- For display, do not use legacy `Formatter` subclasses (`DateFormatter`, `NumberFormatter`, `MeasurementFormatter`, `DateComponentsFormatter`, `DateIntervalFormatter`, `RelativeDateTimeFormatter`, `PersonNameComponentsFormatter`, `ByteCountFormatter`). For a fixed wire format, use `.iso8601` or a POSIX locale with the Gregorian calendar.
- For numbers shown to the user, do not use C-style `String(format:)`. Use `.formatted()` or `FormatStyle` directly.
- Do not add `DispatchQueue` hops or locks to protect a format style: it is a value type and safe on any thread.
- Prefer `.formatted()` instance method for simple cases, and explicit `FormatStyle` types for reusable or complex configurations.
- In SwiftUI, use `Text(_:format:)` instead of `Text("\(value.formatted())")`.
- Use `Decimal` instead of `Float`/`Double` for currency values.
- FormatStyle types are locale-aware by default. Only set locale explicitly when you need a specific locale different from the user's current locale.


## Output Format

If the user asks for a review, review the files or the diff you were given. If none was named, review every Swift file that formats a value for display. Organize findings by file. For each issue:

1. State the file and relevant line(s).
2. Name the anti-pattern being replaced.
3. Show a brief before/after code fix.

Skip files with no issues. End with a prioritized summary of the most impactful changes to make first. Label each line: high = wrong or unlocalized text reaches the user, medium = the text is right but the code uses a legacy API. List each case you kept as blocked, with its reason.

The review is done when each step of the review process that applies to the code was checked. If nothing is found, say so in one line.

If the user asks you to write or fix formatting code, make the changes directly instead of returning a findings report. Then build the target (`xcodebuild build` or `swift build`) and confirm that it compiles with no new warning on the changed lines. If a test or preview covers the changed text, run it and check the output string.

If the build fails on your change, fix it and build again, 3 attempts at most. If it still fails, or the target cannot be built here, stop and write "not built" with the error in your report: do not claim that it compiles. Report to whoever gave you the task. If a choice is theirs (for example whether a visible string may change), ask once with your recommendation; with nobody to ask, record the question in your result and continue.

Example output:

### RecordingView.swift

**Line 42: Use Duration.formatted() instead of String(format:) for time display.**

Before:

```swift
let minutes = Int(duration) / 60
let seconds = Int(duration) % 60
return String(format: "%02d:%02d", minutes, seconds)
```

After:

```swift
Duration.seconds(duration).formatted(.time(pattern: .minuteSecond))
```

**Line 78: Use Text(_:format:) instead of string interpolation.**

Before:

```swift
Text("\(fileSize.formatted(.byteCount(style: .file)))")
```

After:

```swift
Text(fileSize, format: .byteCount(style: .file))
```

### Summary

1. **Legacy formatting (high):** C-style String(format:) on line 42 should use Duration.formatted().
2. **SwiftUI (medium):** Text interpolation on line 78 should use the format: parameter directly.

End of example.


## References

- `references/anti-patterns.md` - legacy patterns to replace: String(format:), DateFormatter, NumberFormatter, and other Formatter subclasses.
- `references/numeric-styles.md` - number, percent, and currency formatting with rounding, precision, sign, notation, scale, and grouping.
- `references/date-styles.md` - date/time compositing, ISO 8601, relative, verbatim, HTTP, interval, and components styles.
- `references/duration-styles.md` - Duration.TimeFormatStyle and Duration.UnitsFormatStyle with patterns, units, width, and fractional seconds.
- `references/other-styles.md` - measurement, list, person name, byte count, URL formatting, and custom FormatStyle creation.
- `references/swiftui.md` - SwiftUI Text integration and best practices.
