---
name: apple-hig-guide
description: Use when someone designs, builds or reviews an iPhone or iPad screen or SwiftUI view; asks if an app follows Apple's Human Interface Guidelines or feels native; brings up Dynamic Type, SF Symbols, Dark Mode, safe areas, VoiceOver, haptics or the Dynamic Island; adapts a layout between phone and tablet; or plans permission prompts, widgets, App Clips, Live Activities, extensions, Siri and Shortcuts, universal links or Spotlight. Gives native interface advice, SwiftUI samples and a 10-point audit.
---

# Apple HIG guide

This skill is an advisor. It turns a question about an iOS or iPadOS interface
into concrete advice, fresh SwiftUI (or UIKit) samples, or a scored audit. It
works only from the material in the request.

Our own skills and the project's rules win when this guide says something else.

Sizes, limits and ratios in this skill come from Apple's Human Interface
Guidelines and developer documentation, and contrast ratios from WCAG 2.2
level AA. A value marked *(unsourced)* is a common working figure, not a rule.

## When to use it

- A screen, flow or component for iPhone or iPad is being planned, coded or
  reviewed.
- The user wants help with SwiftUI layout, tab bars, navigation, sheets or
  modals.
- The user asks "does this follow the HIG?" or "how do I make this feel
  native?".
- The topic touches Dynamic Type, Dark Mode, SF Symbols, safe areas,
  VoiceOver, haptic feedback or the Dynamic Island.
- A layout has to work on both phone and tablet widths.
- The user needs a permission prompt plan (camera, location, contacts and
  similar), a Home Screen or Lock Screen widget, an App Clip, a Live Activity,
  a share or action extension, Siri shortcuts, universal links or Spotlight
  indexing.

## Workflow

1. Work out what the user needs: advice, sample code, or an audit. If it is
   unclear, give advice and offer an audit.
2. Open only the reference file for the topic at hand (see the index below).
3. For advice, answer the specific screen or flow. Group points by topic.
   Give numbers (points, ratios, sizes) where they help a decision.
4. For code, write a new sample for the user's own case. Use current APIs
   (`NavigationStack`, not the older navigation view). Use placeholder
   bindings only. Never put a real password, token, key or personal record in
   a sample.
5. For an audit, follow `references/audit.md` exactly: 6 core questions, 4
   native-style points, a total out of 10, the band, and the changes that
   would bring the total to 10.
6. When the user gives too little to judge a question, mark that question
   `not checked`, say what you would need to see, and score only the rest.
7. Where a size or value here differs from the current Apple guidelines (they
   move with each iOS release), tell the user and prefer Apple's current
   figure.

## Audit at a glance

Core questions, 1 point each:

1. The layout keeps clear of the home indicator, the Dynamic Island and the notch on both the
   smallest and the largest supported iPhone.
2. Every tap target has a hit region of 44 x 44 pt or more.
3. Every screen works in Dark Mode.
4. Text follows the Dynamic Type size the user chose.
5. A VoiceOver user can complete every task.
6. Navigation uses iOS patterns (tab bar, push stack, sheet).

Native-style points, 1 point each:

7. Semantic colors and text styles throughout, no hard-coded values.
8. System controls, not home-made look-alikes.
9. Standard gestures, plus haptics that have a reason.
10. SF Symbols, plus an app icon delivered in the right shape.

Bands: 9-10 is native, accessible and adaptive. 5-6 works but carries
habits borrowed from Android or the web, or hard-coded colors and sizes. 0-3
breaks on cut-outs, tap size or VoiceOver. For 4, 7 and 8, use judgement and
name the nearest band. If question 2, 4 or 5 fails or is not checked, do not
call the screen usable or accessible, whatever the total. Every audit ends with the total score (of 10) and the
list of changes that reach 10.

## Rules that always hold

- Suggest the iOS pattern if a request names a habit from another
  platform (a hamburger drawer, top tabs, a floating action button). Explain
  why it feels out of place. If the user still wants it, build it.
- Treat a pre-permission screen as information for the user. It offers 2
  equal buttons (continue or not now). Do not design it to raise the grant
  rate. Never schedule a repeat prompt. If the user asks for a pushy consent
  pattern (repeated prompts, a hidden decline), decline that part and offer
  the neutral version.
- Never dress an ad up as a native control. Never make a destructive action
  easy to hit by accident.
- Link only to Apple's own documentation, with no tracking parameter. Name a
  book by title and author as plain text, with no shop link.
- This skill depends on no other skill and no script.

## What this skill touches

- Network hosts: none. The skill makes no network call.
- Reads: none of its own. It works only with the text, descriptions, code or
  images the user puts in the conversation.
- Writes: none. Output is advice and sample code in the reply.
- Programs: none. The skill runs no command.

## Reference index

- `references/audit.md`: scoring rules, bands, report layout, a worked
  example.
- `references/layout-type-color.md`: safe areas, margins, system bars, text
  styles, semantic color, contrast ratios.
- `references/navigation-controls.md`: tab bars, push stacks, sheets, iPad
  split views, search, buttons, lists, menus, confirm versus undo.
- `references/input.md`: keyboards, content types, return keys, secure
  fields, hardware keyboard shortcuts, a sign-up form sample.
- `references/accessibility-icons-motion.md`: VoiceOver, accessibility
  sign-off, SF Symbols, the app icon, gestures, haptics, animation.
- `references/permissions-privacy.md`: when and how to ask, declined access,
  privacy screens, permission state test list.
- `references/system-surfaces.md`: widgets, App Clips, extensions, Live
  Activities, Handoff, universal links, Siri together with Shortcuts, drag-and-drop,
  Spotlight, notifications, SharePlay.
- `references/further-reading.md`: official Apple sources and 2 books.
