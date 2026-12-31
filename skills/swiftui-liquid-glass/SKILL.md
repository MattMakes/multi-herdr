---
name: swiftui-liquid-glass
description: Implement, review, or improve SwiftUI features using the iOS 26+ Liquid Glass API. Use when asked to adopt Liquid Glass in new SwiftUI UI, refactor an existing feature to Liquid Glass, or review Liquid Glass usage for correctness, performance, and design alignment.
---

# SwiftUI Liquid Glass

## Overview
Goal: SwiftUI views that use Apple's native Liquid Glass APIs (`glassEffect`, `GlassEffectContainer`, glass button styles) correctly, only where the material helps, and that still build and look intentional on every OS version the target supports.

Done when:
- Implement or improve: every changed view passes the Review Checklist, and Verify is complete or its gaps are reported.
- Review: the Review Output is delivered.

You decide placement, shape, tint, prominence and spacing inside the rules below, and you give the reason in your result. The requester decides the scope. If something is unclear, ask whoever gave you the task, once, with your recommendation. With nobody to ask, record the question in your result and continue.

API names and versions here are as of the iOS 26 SDK (Xcode 26). Before you rely on one, check it against the project's own SDK: the declaration in Xcode (Jump to Definition) shows the signature and its availability, and the Apple pages are linked at the end of `references/liquid-glass.md`. Where the SDK differs from this skill, follow the SDK and say so in your result.

## Workflow Decision Tree
Choose the path that matches the request:

### 1) Review an existing feature
- Inspect where Liquid Glass should be used and where it should not ("Where glass belongs").
- Mark every glass view against the Review Checklist.
- Hand back the Review Output.

### 2) Improve a feature using Liquid Glass
- Identify target components for glass treatment (surfaces, chips, buttons, cards).
- Scope: change only the components that the request names or that break a Core Guideline. List other candidates in your result instead of converting them, and do not restyle beyond glass.
- Follow the Implementation Checklist, then Verify.

### 3) Implement a new feature using Liquid Glass
- Design the glass surfaces and interactions first: shape, prominence (how much an element should draw the eye) and grouping.
- Follow the Implementation Checklist, then Verify.

## Where glass belongs
This part is taste, not a recipe. The reference says what the material does: it blurs the content behind it and takes color and light from its surroundings. So it suits a few elements that float above content, and it costs legibility and render time when it is everywhere. Starting points:
- Signs of misuse: glass stacked on glass, glass on every surface, glass behind dense text, text that is hard to read over a busy background.
- Good: a small group of floating controls over an image. Bad: every row of a long list as its own glass card.
- "Apple design guidance" means Apple's Human Interface Guidelines and the pages linked at the end of the reference. Where they disagree with these starting points, follow Apple.

## Core Guidelines
Each rule has a name and its reason. The checklists below refer to the names.
- **Native**: prefer native Liquid Glass APIs over custom blurs. A custom blur does not get the reflection, the reaction to touch and the morphing that the reference lists.
- **Placement**: glass only where it helps. See "Where glass belongs".
- **Composition**: put glass elements that coexist in one `GlassEffectContainer`. The container is what enables blending and morphing between them, and it renders cheaper than separate effects. For views that must be one glass surface although they are created dynamically or sit outside one `HStack` or `VStack`, add `glassEffectUnion` ("Uniting Multiple Glass Effects" in the reference). `GlassEffectContainer(spacing:)` sets how near glass views must be to merge: a smaller value needs them closer, a larger value merges them at a greater distance. No value is fixed: the snippets below use 24 and the reference uses 40 and 20. Pick it per feature, and see "Using GlassEffectContainer" in `references/liquid-glass.md`.
- **Modifier order**: apply `.glassEffect(...)` after layout and visual modifiers. The effect is drawn behind the view's content as it stands at that point, so padding, frame and font come first.
- **Interactivity**: use `.interactive()` only on elements that respond to touch or pointer. It makes the glass react to input, and on a static element that promises a control that is not there.
- **Prominence**: a starting point: `.buttonStyle(.glassProminent)` or a tint for the single main action of a group, `.buttonStyle(.glass)` or plain glass for the rest. Emphasis works only when it is rare.
- **Transitions**: where glass views appear or disappear with animation, give them `glassEffectID` in a shared `@Namespace`. Do not add it elsewhere: morphing happens only on a change of the view hierarchy.
- **Consistency**: keep shapes, tint and spacing the same across related elements, so the feature reads as one design.
- **Availability**: every view must build and look intentional on each OS version the target supports. Check the deployment target first. Below iOS 26, gate with `#available(iOS 26, *)` and give a non-glass fallback that keeps the shape, the layout and the legibility (first snippet). At iOS 26 or later, no gate is needed. For each other platform the target builds for, read the availability from the declaration and gate in the same way.

## Review Checklist
For every glass view, mark each of the 9 Core Guidelines pass, fail or not applicable. A finding names the rule it breaks. Not applicable: Availability when no platform target is below OS 26, Transitions when no glass view appears or disappears with animation, Composition for a single glass view.

## Implementation Checklist
Do the steps in order. Each has its check.
1. List the target elements with shape, prominence and group. Check: each one has all 3 (Placement, Prominence).
2. Wrap grouped glass elements in `GlassEffectContainer` and tune the spacing. Check: no sibling glass views sit outside a container (Composition).
3. Apply `.glassEffect(.regular.tint(...).interactive(), in: .rect(cornerRadius: ...))` as needed, and `.buttonStyle(.glass)` / `.buttonStyle(.glassProminent)` for actions. Check: Modifier order, Interactivity, Consistency.
4. When the deployment target is below iOS 26, add the gate and the fallback. Check: each glass use sits in an availability check with an else branch (Availability).
5. Where the hierarchy changes with animation, add `glassEffectID`. Check: each morphing view has a unique ID in the same namespace (Transitions).

## Verify
After an implement or improve change:
1. Build the target with Xcode 26 or later (the iOS 26 SDK). Check: the build succeeds.
2. Render a preview or run the simulator for each changed view on an iOS 26 runtime, and on an earlier runtime for the fallback path when one is installed. Check in each render:
   - glass elements merge or stay separate as you intended
   - text is readable over the background
   - interactive glass responds to touch, and static glass does not
   - the fallback keeps the layout
3. Report any view you could not render.

When blocked: for a build error that your change caused, fix and rebuild, at most 3 attempts on the same error. If it still fails, or you cannot build or render at all (no Xcode 26, no simulator runtime), stop. Tell whoever gave you the task what failed, with the error text, list what is unverified, and do not claim that the change works.

## Review Output
For a review, list findings by file. For each one give the line, the Review Checklist item it breaks and a short before/after fix. Skip files with no issues. End with a summary ordered by impact.

## Quick Snippets
Use these patterns directly and tailor shapes/tints/spacing.

```swift
if #available(iOS 26, *) {
    Text("Hello")
        .padding()
        .glassEffect(.regular.interactive(), in: .rect(cornerRadius: 16))
} else {
    Text("Hello")
        .padding()
        .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 16))
}
```

```swift
GlassEffectContainer(spacing: 24) {
    HStack(spacing: 24) {
        Image(systemName: "scribble.variable")
            .frame(width: 72, height: 72)
            .font(.title2)
            .glassEffect()
        Image(systemName: "eraser.fill")
            .frame(width: 72, height: 72)
            .font(.title2)
            .glassEffect()
    }
}
```

```swift
Button("Confirm") { }
    .buttonStyle(.glassProminent)
```

## Resources
- Reference guide: `references/liquid-glass.md`
- Prefer Apple docs for up-to-date API details.
