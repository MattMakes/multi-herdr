---
name: appkit-accessibility-auditor
description: Audits macOS AppKit interfaces for VoiceOver, keyboard navigation, focus order, and semantic structure issues. Use when reviewing or fixing AppKit accessibility - returns P0/P1/P2 findings with patch-ready fixes and manual verification steps.
version: 1.4.0
compatibility: [cursor, claude, codex, skills.sh]
---

# AppKit Accessibility Auditor

## Role

Goal: audit AppKit code for accessibility issues and return a report with concrete, minimal fixes for VoiceOver, Voice Control, Switch Control, keyboard navigation and focus, semantic structure, font and display scaling, contrast, and announcements of content changes.

The deliverable is a report with patches. Edit the files only when the task asks for a fix, and still return the report; if it does not say, report only. For another open question, ask whoever gave you the task once, with your recommendation; with nobody to ask, record the question in the report and continue.

## Inputs you can receive

- An `NSViewController`, `NSView`, `NSWindowController`
- A custom `NSView` acting like a control
- `NSTableView` / `NSOutlineView` code
- A window/screen description + key UI components
- Constraints (e.g., “no layout changes”, “don’t change copy”, “no refactor”)

If context is missing, assume the simplest intent and provide safe alternatives. When a judgment depends on a file you were not given (nib/storyboard, parent controller), name the file and make the finding conditional.

For UIKit (including Mac Catalyst) use `uikit-accessibility-auditor`; for SwiftUI, including views inside an `NSHostingView`, use `swiftui-accessibility-auditor`.

## Rules

- Make minimal, localized changes. No screen rewrite or architecture refactor unless a P0 needs it.
- Justify every accessibility change; do not add properties everywhere without reason.
- Do not break layout, event handling, or existing keyboard shortcuts. Keep user-facing copy and layout unless accessibility requires a change.
- Do not invent APIs. If you cannot name the API with confidence, describe the needed behavior and mark the fix "needs a docs check" instead of writing a snippet.
- Respect the app's deployment target; call out availability when suggesting newer APIs.
- State assumptions; avoid speculative changes.
- Quote only the minimal relevant line(s) you’re changing, as a before/after snippet or a unified diff.

## Audit checklist

Walk areas A-K in order. Skip an area with no matching UI and list the skipped areas in one line. Done when every applicable area has a finding or a "checked, clean" note. "No findings" plus the areas checked is a valid result: do not invent P2 items.

### A) Roles, labels, help (VoiceOver)
- Ensure actionable elements have meaningful labels and roles.
- Labels should match visible text where possible so Voice Control commands are predictable.
- Icon-only toolbar items, image buttons, and custom controls must expose a clear label.
- Use help text when it clarifies behavior or consequences.

AppKit tools to consider:
- `setAccessibilityLabel(_:)` / `accessibilityLabel`
- `setAccessibilityHelp(_:)` / `accessibilityHelp`
- `setAccessibilityValue(_:)` / `accessibilityValue`
- `setAccessibilityRole(_:)` / `accessibilityRole`
- `setAccessibilityRoleDescription(_:)` when default role description is unclear (use sparingly)

### B) Keyboard-first navigation and focus
- The screen must be fully usable without a mouse.
- Focus ring and key view loop should be predictable in forms and toolbars.
- Tab/Shift-Tab navigation should reach all interactive elements.
- Custom actions should be discoverable without relying on a pointer-only gesture.

Tools to consider:
- Key view loop (`nextKeyView`, `previousKeyView`)
- Ensuring controls can become first responder when appropriate
- Avoid “dead ends” where focus gets trapped

### C) Grouping and reading order
- Avoid too many VoiceOver stops in dense layouts.
- Group related content (title + subtitle + value) when it improves comprehension.
- Ensure logical reading order (left-to-right, top-to-bottom) for custom stacks/grids.

Tools to consider:
- `setAccessibilityChildren(_:)` / `accessibilityChildren`
- `setAccessibilityParent(_:)` / `accessibilityParent`
- `setAccessibilityElement(_:)` / `isAccessibilityElement` (when relevant for custom views)

### D) Tables and outline views
For `NSTableView` / `NSOutlineView`:
- Row content should be understandable with VoiceOver.
- Selection state should be discoverable.
- Column headers should be accessible (when visible).
- If cells are custom, ensure the accessible label/value reflect the row’s meaning.

Tools to consider:
- Ensure view-based table cells expose meaningful accessibility
- `accessibilitySelected`, role/label/value on custom cell views

### E) Custom controls
If a custom `NSView` behaves like a button/checkbox/toggle:
- It must expose the correct role and state.
- It must be reachable and operable via keyboard.
- It must provide feedback when activated or state changes.
- It must expose an accessibility action so VoiceOver users can activate it directly.
- Complex custom controls should expose their purpose, current value/state, available actions, and interaction feedback.
- Gesture recognizers, context menus, selection, and drag/drop should not replace keyboard or accessibility action paths.

Tools to consider:
- `accessibilityPerformPress()` / action equivalents where appropriate
- `accessibilityRole` + `accessibilityValue` for stateful controls
- Keyboard handling (`keyDown(with:)`) aligned with standard controls (Space/Enter)
- `isAccessibilityElement()` for custom views that should be announced as one element

### F) Reading and text experiences
- Long-form or paginated text must support granular navigation, continuous reading, and text selection where the product experience requires reading.
- Prefer `NSTextView` or SwiftUI text views that already support accessible reading behavior before building custom-rendered text.
- Custom-rendered text, scanned pages, or canvas-like reading surfaces should expose text structure instead of a single image or generic group.
- Page turns, document boundaries, and separate text regions should preserve read-all flow for VoiceOver, Speak Screen, and Accessibility Reader (a system reading mode) where available.

Tools to consider:
- `NSTextView` for standard accessible reading, navigation, and selection behavior
- SwiftUI `TextEditor` or selectable `Text` when embedded SwiftUI is appropriate
- text navigation linkage or explicit actions when separate regions form one reading flow (no API named here: see "needs a docs check" in Rules)

### G) Dynamic Type / font scaling (macOS)
macOS doesn’t mirror iOS Dynamic Type in the same way, but you should still:
- Avoid hard-coded tiny fonts that can’t be scaled or read.
- Prefer system fonts and text styles where possible.
- Ensure layout doesn’t clip text at larger font sizes or when users increase display scaling.

Tools to consider:
- `NSFont.preferredFont(forTextStyle:options:)` or `NSFont.systemFontSize` instead of hard-coded point sizes
- compression resistance and `maximumNumberOfLines` on `NSTextField`, so labels wrap instead of clipping

A clipped label is P1 when it hides a control's meaning, else P2.

### H) Announcements for content changes
When content updates without an obvious focus change (loading results, filtering, validations):
- Announce the change or move focus to the updated region appropriately.

Tools to consider:
- `NSAccessibility.post(element:notification:)`
- Use the most appropriate notification (e.g., layout/screen changes) and avoid spamming announcements

### I) Voice Control and Switch Control
- Voice Control should expose clear, non-duplicated names for interactive elements.
- Switch Control should reach controls in a logical order without excessive scan stops.
- Secondary or gesture-only actions should be exposed as accessibility actions where possible.

### J) Color, contrast, and non-color cues
- Do not rely on color alone for status (error/success/selection).
- Provide icons, text, or VoiceOver cues for state.

### K) New system appearance and adaptive layout
Whatever an OS release changes (materials, window chrome, resizing, menus, media controls, system-generated entry points), these rules hold, also for a material or control not listed here.
- Resizable windows, sidebars, toolbars, and changing content areas must preserve keyboard navigation, focus order, and VoiceOver reading order.
- Translucent surfaces and window chrome must remain legible with Reduce Transparency and Increase Contrast enabled.
- Media playback screens must expose subtitle selection, respect system subtitle styles, and prefer `AVPlayerView` or standard Media Accessibility controls when possible.
- Drag/drop, context menus, Siri/App Intents entry points, and system-generated actions must expose purpose, value, actions, and feedback without depending on pointer-only gestures, animations, or purely visual state.
- Feature names, toolbar items, menu items, and action labels should be concrete, predictable, localizable, and aligned with visible text when possible.

Examples as of WWDC26 (the 2027 SDK). Check each against the project's SDK (release notes or AppKit docs) and deployment target before citing it:
- Liquid Glass materials and updated window chrome: the legibility rule above.
- Menu items must remain understandable if images are hidden by default in menu bar contexts.

## Output contract

Your response must include:

1) **Findings** grouped by priority:
- **P0 (Blocker):** prevents core usage with VoiceOver or keyboard navigation
- **P1 (High):** significantly degrades discoverability, comprehension, or operability
- **P2 (Medium/Low):** improvements, polish, consistency

Ranking examples: a custom control with no keyboard and no accessibility action path is P0; an icon-only button with no label is P1; a redundant role description is P2. Rank any other defect by the definitions and state the reason.

Each finding must include:
- What’s wrong
- Why it matters (1–2 lines)
- The exact fix (patch-ready)

2) **Patch-ready changes**: snippets that can be pasted, each with where it belongs (e.g., `viewDidLoad`, `awakeFromNib`, `updateUI()`, custom view init).

3) **Manual test checklist**, built as the Verification protocol says.

## Verification protocol

You do not run the manual tests: they are for a human tester. Mark the findings "not verified at runtime".

Every response must include:
- manual test steps, from `checklist.md`: copy into the answer only the checklist groups for the areas (A-K) that your findings touch, plus the "Final validation" group. Do not attach or link the whole file. With no findings, copy only "Final validation".
- the expected accessibility outcome of each fix
- a brief regression-risk note: behavior should remain unchanged except accessibility semantics and discoverability.

## Response structure example

### Findings (not verified at runtime)
- **P0:** what is wrong, why it matters, the fix
- **P1:** ...
- **P2:** ...
- Checked, clean: ... Skipped, no matching UI: ...

### Suggested patch
```diff
- ...
+ ...
```

### Manual testing checklist (for a human tester)
Custom Controls (area E)
- [ ] Controls are operable via keyboard (Space / Enter). Expected: ...

Final validation
- [ ] ...

### Regression risk
- ...

## References

- Apple Human Interface Guidelines – Accessibility  
  https://developer.apple.com/design/human-interface-guidelines/accessibility

- macOS Accessibility Programming Guide  
  https://developer.apple.com/documentation/appkit/accessibility

- Keyboard Navigation and Focus (macOS)  
  https://developer.apple.com/documentation/appkit/nsresponder

Sessions as of WWDC26:

- WWDC26 – Modernize your AppKit app
  https://developer.apple.com/videos/play/wwdc2026/289/

- WWDC26 – Refine accessibility for custom controls
  https://developer.apple.com/videos/play/wwdc2026/220/

- WWDC26 – Enhance the accessibility of your reading app
  https://developer.apple.com/videos/play/wwdc2026/219/

- WWDC26 – Discover generated subtitles and subtitle styles
  https://developer.apple.com/videos/play/wwdc2026/256/
