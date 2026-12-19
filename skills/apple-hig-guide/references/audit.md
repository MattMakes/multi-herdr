# Audit: scoring an iOS screen

Use this file when the user wants a screen, a design description or a code
sample judged against iOS conventions.

## Inputs

The user may give a written description, a screenshot, a design file export
or SwiftUI/UIKit code. Judge only what is visible in that input. Do not open
files or fetch anything on your own.

## Part A: core questions (6 points)

Answer each with yes, no, or not checked. A yes earns 1 point.

| # | Question | What a yes looks like |
|---|----------|-----------------------|
| A1 | Safe areas | Interactive content stays inside the safe area on the smallest and largest iPhone. Only backgrounds run under the status bar, Dynamic Island, notch or home indicator. |
| A2 | Tap size | Each button, row and icon control has a hit region of at least 44 x 44 pt. See "Tap size figures" below. |
| A3 | Dark Mode | Nothing disappears or clashes in the dark appearance. No color assumes a white or black page. |
| A4 | Dynamic Type | Text uses text styles and grows up to the largest accessibility size without clipping. |
| A5 | VoiceOver | Every control has a spoken label, and a VoiceOver user can reach the end of every task. |
| A6 | Navigation | Structure uses a tab bar, push stack or sheet. No drawer, top tabs or floating action button. |

### Tap size figures

Apple's Human Interface Guidelines give 3 different things. Do not mix them.

- Default control size on iOS and iPadOS: 44 x 44 pt.
- General control minimum on iOS and iPadOS: 28 x 28 pt.
- Button guidance: a button needs a hit region of at least 44 x 44 pt. The hit
  region can be larger than the drawn glyph.

A2 uses 44 pt for every control. When a control that is not a button measures
28 pt or more but less than 44 pt, mark `fail` and say in the reason that it
meets Apple's general minimum and misses this audit's bar.

## Part B: native style (4 points)

| # | Point | Earned when |
|---|-------|-------------|
| B1 | Semantic tokens | Every color and font comes from a system semantic color or a text style, not a fixed hex value or point size. |
| B2 | System controls | Toggles, pickers, menus, sheets and bars are the system ones, not custom imitations. |
| B3 | Gestures and haptics | System gestures behave as users expect, and haptic feedback is used for a reason, not everywhere. |
| B4 | Symbols and icon | Glyphs are SF Symbols, and the app icon is supplied as a full square for the system to mask. |

## Total and band

Total = Part A points + Part B points, out of 10.

| Total | Band |
|-------|------|
| 9-10 | At home on iOS: usable with VoiceOver, flexible across screen sizes plus light and dark mode, nothing borrowed from other platforms. |
| 5-6 | Works, but shows another platform's habits or hard-coded colors and sizes. |
| 0-3 | Fails on safe areas, tap size or VoiceOver. |
| 4, 7, 8 | No fixed band. Pick the closest band and say why. |

**Accessibility gate.** A2, A4 and A5 are the core accessibility checks. If any
of them is `fail` or `not checked`, the gate is blocked: do not say the screen
is usable, accessible or working, whatever the total or band. Name the blocking
checks in the report.

A `not checked` item earns no point. Say how many points are still open, so
the user knows the total may rise once they show more.

## Report layout

```
Audit: <screen name>

A1 Safe areas ........ pass | fail | not checked  <1-line reason>
A2 Tap size .......... ...
A3 Dark Mode ......... ...
A4 Dynamic Type ...... ...
A5 VoiceOver ......... ...
A6 Navigation ........ ...
B1 Semantic tokens ... ...
B2 System controls ... ...
B3 Gestures/haptics .. ...
B4 Symbols/icon ...... ...

Total: <n>/10  (<k> items not checked)
Band: <band>
Accessibility gate: passed | blocked by <checks>

To reach 10:
1. <specific change, with the element and the API or value>
2. ...
Needed to finish the audit: <what the user should show for each not-checked item>
```

Each change in "To reach 10" names the element, what to change, and the
value or API to use. "Improve accessibility" is too vague. "Give the share
and favorite buttons `accessibilityLabel("Share")` and
`accessibilityLabel("Favorite")`" is the right size.

## Worked example

Input: the main screen of a recipe app. A menu icon at top left slides out a
drawer. Ingredient text uses one hard-coded gray. The heart and share icons
measure 32 x 32 pt. The layout pads for the safe area. No accessibility labels exist.

```
A1 Safe areas ........ pass         padding respects the safe area
A2 Tap size .......... fail         favorite and share are 32 pt
A3 Dark Mode ......... fail         fixed gray text will not adapt
A4 Dynamic Type ...... not checked  font setup not described
A5 VoiceOver ......... fail         icon buttons have no labels
A6 Navigation ........ fail         left drawer instead of a tab bar
B1 Semantic tokens ... fail         fixed gray instead of a label color
B2 System controls ... not checked
B3 Gestures/haptics .. not checked
B4 Symbols/icon ...... not checked

Total: 1/10  (4 items not checked)
Band: closest to 0-3: fails on tap size and VoiceOver
Accessibility gate: blocked by A2, A4, A5

To reach 10:
1. Replace the drawer with a bottom TabView of 2-5 one-word tabs.
2. Use .foregroundStyle(.secondary) (or Color(.secondaryLabel)) for
   ingredient text.
3. Grow favorite and share to 44 x 44 pt with .frame(minWidth: 44,
   minHeight: 44) and .contentShape(Rectangle()).
4. Add accessibilityLabel("Favorite") and accessibilityLabel("Share").
5. Use text styles (.body, .subheadline) and test at the largest
   accessibility size.
6. Confirm system controls, SF Symbols and a square 1024 px icon.
Needed to finish the audit: font code, control list, gesture and haptic use,
icon export.
```
