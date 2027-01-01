# Anti-patterns: Legacy formatting to replace

LLMs frequently generate legacy formatting code from pre-iOS 15 training data. This guide covers the patterns you must catch and replace.

## C-style String(format:) for numbers

This is the single most common mistake. Do not format a number shown to the user with `String(format:)`. A string that a program parses is out of scope (`SKILL.md`, Core Instructions).

Avoid: C-style formatting.

```swift
String(format: "%.2f", value)
String(format: "%02d:%02d", minutes, seconds)
String(format: "%d%%", percentage)
String(format: "$%.2f", price)
```

Prefer: FormatStyle.

```swift
value.formatted(.number.precision(.fractionLength(2)))
Duration.seconds(totalSeconds).formatted(.time(pattern: .minuteSecond))
percentage.formatted(.percent)
price.formatted(.currency(code: "USD"))
```

A replacement can change the visible string, because separators and the currency symbol follow the locale. Say so in the finding or the report.

## Legacy Formatter subclasses

Each `Formatter` subclass below has a modern replacement. When a feature you need has none that gives the same result, keep the legacy formatter and say why.

| Legacy | Modern replacement |
|--------|-------------------|
| `NumberFormatter` | `.formatted(.number)` / `FloatingPointFormatStyle` / `IntegerFormatStyle` |
| `DateFormatter` | `.formatted(.dateTime)` / `Date.FormatStyle` |
| `DateComponentsFormatter` | `Duration.formatted(.units())` / `Duration.formatted(.time(...))` |
| `DateIntervalFormatter` | `.formatted(.interval)` / `Date.IntervalFormatStyle` |
| `MeasurementFormatter` | `.formatted(.measurement(...))` |
| `PersonNameComponentsFormatter` | `.formatted(.name(style:))` |
| `ByteCountFormatter` | `.formatted(.byteCount(style:))` |
| `RelativeDateTimeFormatter` | `.formatted(.relative(...))` |

## Common duration formatting mistakes

Agents frequently build manual duration formatting instead of using the built-in styles:

Avoid: manual calculation.

```swift
let minutes = Int(seconds) / 60
let secs = Int(seconds) % 60
return String(format: "%02d:%02d", minutes, secs)
```

Prefer: Duration.TimeFormatStyle.

```swift
Duration.seconds(seconds).formatted(.time(pattern: .minuteSecond))
// Output: "16:40"
```

Avoid: manual hours:minutes:seconds.

```swift
let h = Int(seconds) / 3600
let m = (Int(seconds) % 3600) / 60
let s = Int(seconds) % 60
return String(format: "%d:%02d:%02d", h, m, s)
```

Prefer:

```swift
Duration.seconds(seconds).formatted(.time(pattern: .hourMinuteSecond))
// Output: "0:16:40"
```

## Common date formatting mistakes

Avoid: DateFormatter.

```swift
let formatter = DateFormatter()
formatter.dateStyle = .medium
formatter.timeStyle = .short
return formatter.string(from: date)
```

Prefer:

```swift
date.formatted(date: .abbreviated, time: .shortened)
```

Avoid: custom date format string.

```swift
let formatter = DateFormatter()
formatter.dateFormat = "yyyy-MM-dd"
return formatter.string(from: date)
```

Prefer: ISO 8601 for a fixed wire format such as "2022-02-22".

```swift
date.formatted(.iso8601.year().month().day())
```

Prefer: verbatim for other fixed formats: pin a POSIX locale and the Gregorian calendar. With `calendar: .current`, a user on the Buddhist, Japanese, or Hebrew calendar gets a different year and breaks the format.

```swift
date.formatted(
    .verbatim(
        "\(year: .defaultDigits)-\(month: .twoDigits)-\(day: .twoDigits)",
        locale: Locale(identifier: "en_US_POSIX"),
        timeZone: .gmt,
        calendar: Calendar(identifier: .gregorian)
    )
)
```

## SwiftUI-specific anti-patterns

The rule and its reason are in `swiftui.md`. These are the legacy forms of the same mistake.

Avoid: formatting in string interpolation.

```swift
Text("\(price, specifier: "%.2f")")
Text("\(Date(), formatter: dateFormatter)")
Text(String(format: "%.1f%%", percentage * 100))
```

Prefer: use format: parameter.

```swift
Text(price, format: .currency(code: "USD"))
Text(Date(), format: .dateTime.hour().minute())
Text(percentage, format: .percent)
```

## Verbatim locale pitfall

When using `.verbatim()`, always specify locale explicitly. Omitting it defaults to `nil` and gives broken output such as `"2022-M02-22"`. The examples, the calendar rule for fixed formats and the `.autoupdatingCurrent` trap are in `date-styles.md`, section "Verbatim pitfalls".

## Unnecessary manual locale handling

FormatStyle respects the user's locale automatically. Only set locale explicitly when you need a *specific* locale:

```swift
// UNNECESSARY
let formatter = NumberFormatter()
formatter.locale = Locale.current  // redundant
formatter.numberStyle = .decimal
return formatter.string(from: NSNumber(value: number))!
```

Prefer: locale is automatic.

```swift
number.formatted(.number)

// ONLY set locale when you need a specific one
number.formatted(.number.locale(Locale(identifier: "fr_FR")))
```
