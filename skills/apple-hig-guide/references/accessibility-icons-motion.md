# Accessibility, icons and motion

## VoiceOver

- Label: a noun naming the element ("Favorite", "Profile photo"). Use
  `accessibilityLabel`.
- Value: the current state, if the element has one ("On", "3 of 5"). Use
  `accessibilityValue`.
- Hint: only when the result is not obvious. Begin it with a verb ("Opens
  the recipe"). Use `accessibilityHint`.
- Merge pieces that belong together, such as a photo next to a name, into 1
  element with `.accessibilityElement(children: .combine)`.
- Hide pure decoration with `.accessibilityHidden(true)`.
- Never carry meaning by color alone. Add text, a shape or a symbol.
- Respect Reduce Motion (`@Environment(\.accessibilityReduceMotion)`).
- Recommend a full pass through the app with VoiceOver and Screen Curtain
  on.

### Sign-off checklist

- [ ] Every meaningful image has a label.
- [ ] Every target has a hit region of 44 x 44 pt or more. This is Apple's
      default control size and its button guidance. Apple's general minimum for
      a control is 28 x 28 pt (see `audit.md`).
- [ ] Text scales with Dynamic Type.
- [ ] Contrast meets the minimums (see `layout-type-color.md`).
- [ ] Motion can be reduced.
- [ ] Reading order makes sense.
- [ ] No meaning depends on color only.

## SF Symbols

- Draw icons from the SF Symbols catalog. Its glyphs line up with nearby words
  and grow or shrink with the reader's chosen Dynamic Type size.
- In a tab bar, show the `.fill` variant for the selected tab.

## App icon

- Export 1 flat square at 1024 x 1024 px. Do not round the corners. iOS
  applies the mask.
- iOS 18 and later takes light, dark and tinted versions.
- No text in the icon. Keep a bold, simple outline.
- Older fixed sizes, when a request needs them (px): 87, 120, 152, 167, 180.
- An icon must not hint at a feature the app lacks. Reserve the trash can
  glyph for deletion only.

## Gestures

Never take over these system gestures:

- swipe from the left edge to go back,
- swipe down to close a sheet,
- pull down to refresh a list.

Expected app gestures: swipe a row left for row actions, long press for a
context menu, pinch to zoom.

## Haptics

| Kind | UIKit type | Use for |
|------|------------|---------|
| Impact | `UIImpactFeedbackGenerator` | Something touching or snapping into place |
| Notification | `UINotificationFeedbackGenerator` | Success, warning, error |
| Selection | `UISelectionFeedbackGenerator` | A picker value changing |

Keep haptics light and infrequent. Call `prepare()` shortly before the event
so the tap fires with no lag. In SwiftUI, `.sensoryFeedback` covers the same
cases.

## Animation

Use short spring animations. When Reduce Motion is on, swap them for a fade
or no animation.

```swift
@Environment(\.accessibilityReduceMotion) private var reduceMotion

withAnimation(reduceMotion ? nil : .spring(duration: 0.3)) {
    isExpanded.toggle()
}
```
