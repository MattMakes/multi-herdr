# Native platforms: iOS, Android and adaptive

Read this file when `PRODUCT.md` names the platform `ios`, `android` or `adaptive`. On these projects, skip browser-only checks such as markup scans and CSS checks. Use the rules below for `audit` and `adapt`.

## Shared rules

- Use the platform's own controls, navigation and gestures. Users already know them. Replace one only for a strong reason that the user approves.
- Respect system settings: text size, bold text, dark mode, reduced motion, increased contrast.
- Touch targets are at least 44 x 44 points on iOS and 48 x 48 dp on Android.
- Respect safe areas, notches, the home indicator and the keyboard.
- Back navigation does what the platform's users expect.

## iOS

- Navigation: tab bars for top-level sections, navigation stacks for depth, sheets for focused tasks.
- Type: system text styles so that Dynamic Type scales the text. Test at the largest accessibility sizes.
- Feedback: haptics only for meaningful events.
- Accessibility: every control has a VoiceOver label and the right traits.

## Android

- Navigation: a navigation bar or rail for top-level sections. Support the system back gesture and predictive back.
- Type and color: scalable `sp` units. Dynamic color when the brand allows it.
- Layout: window size classes for phones, foldables and tablets.
- Accessibility: TalkBack content descriptions and a logical focus order.

## Adaptive

- One product model, two platform faces. Share content and logic. Use each platform's own controls and patterns.
- Check every screen on both platforms.

## Native `audit`

Score the same 5 areas as on the web (`references/reviews.md`), with native checks:

| Area | Native checks |
|---|---|
| Implementation | Platform components used correctly, no web-style imitations |
| Responsiveness | Size classes, orientation, foldables, split screen |
| Theming | System dark mode, dynamic color, consistent tokens |
| Performance | Launch time, scroll smoothness, memory, image sizes |
| Accessibility | Screen reader labels, large text, contrast, touch targets |

## Native `adapt`

Adapt a screen across phone, tablet and foldable. Use the size classes of each platform. Keep each platform's own patterns. Do not force one platform's look onto the other.
