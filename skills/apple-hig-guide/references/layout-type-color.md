# Layout, type and color

Values below come from Apple's Human Interface Guidelines unless a line names
another standard. If the current guidelines give a different number, say so and
use Apple's.

## Layout

- Design first for the smallest width the app supports. Find it from the
  project's deployment target and device families. Then check the widest.
- Keep buttons, text and anything tappable inside the safe area. Let only
  backgrounds, images used as decoration, and color fills run under the status
  bar, the Dynamic Island or notch, and the home indicator. In SwiftUI, apply
  `.ignoresSafeArea()` to the background view only, never to the content.
- Side margins: use the system margins (`.padding()` with no value, or
  `layoutMarginsGuide` in UIKit).
- Spacing: reuse the project's spacing values. Do not add a one-off value.
- Rows and tap targets: 44 pt tall or more.
- System bars and insets change between devices. Let system bars size
  themselves, and read insets from the safe area. Never hard-code a bar height.
  To check a layout, run it in the Simulator on the smallest and largest
  supported devices.

## Typography

- Use the system font (San Francisco) through text styles: `.largeTitle`,
  `.title`, `.body`, `.subheadline`, `.footnote`, `.caption`. Do not set
  fixed point sizes. Text styles track the size the user picked in Settings.
- Reference sizes at the default setting: large title 34 pt bold, body 17 pt
  regular, caption about 12-13 pt. Never go below 11 pt.
- Keep the line spacing that the text style gives.
- Text must wrap without clipping or overlap at the smallest supported width.
- Align text left. Do not justify it.
- Build hierarchy with weight and color first. Avoid large jumps in size.
- When a custom dimension (an icon size, a padding) must grow with text,
  wrap it in `@ScaledMetric`.
- Check every screen with the text size slider at its accessibility
  maximum.

```swift
struct IngredientRow: View {
    @ScaledMetric(relativeTo: .body) private var iconSize: CGFloat = 24
    let name: String
    let amount: String

    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: "leaf")
                .frame(width: iconSize, height: iconSize)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 4) {
                Text(name).font(.body)
                Text(amount).font(.subheadline).foregroundStyle(.secondary)
            }
        }
        .frame(minHeight: 44)
        .accessibilityElement(children: .combine)
    }
}
```

## Color and appearance

- Use system semantic colors: `label` and `secondaryLabel` for text,
  `systemBackground` / `secondarySystemBackground` for layers,
  `systemGroupedBackground` for grouped lists, `separator` for dividers.
  They switch for Dark Mode by themselves.
- Default tint: system blue. Red: destructive actions. Green: success.
- Put each custom color in the asset catalog with both a light and a dark
  value. Make dark accent values a little dimmer and a little more saturated
  than their light partners.
- Never assume the page behind a view is white or black.
- Preview in light, in dark, and with Increase Contrast turned on.

## Contrast minimums

These are the WCAG 2.2 level AA minimums. They apply in both light and dark
appearance.

| What | Minimum ratio |
|------|---------------|
| Body text | 4.5:1 |
| Large text (18 pt or more, or 14 pt or more in bold) | 3:1 |
| Glyphs, outlines of controls and focus indicators | 3:1 |

Xcode's Accessibility Inspector can measure contrast on a running screen.
