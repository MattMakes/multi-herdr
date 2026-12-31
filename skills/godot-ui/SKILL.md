---
name: godot-ui
description: Use when building user interfaces — Control nodes, themes, anchors, containers, and layout patterns. Fleet additions cover theme type variations, safe runtime StyleBox changes, theme-aware custom drawing and runtime theme swaps; RichTextLabel with escaped player text, link click and hover routing, custom RichTextEffect tags, reveal timing and capped auto-scrolling logs; weighted size flags, flow and aspect-ratio containers, width-driven grid columns, custom containers, 3D previews in SubViewportContainer, scroll timing and virtual lists for thousands of rows
---

# Godot UI: Control Nodes, Themes & Layout

**Goal:** a screen of `Control` nodes that lays out through containers and anchors (no hand-set positions), works fully by keyboard and gamepad, and takes its look from one `Theme`.

**Done when**, seen in the running scene: the output shows no UI error or warning; one control has focus when the screen opens, and every interactive control can be reached and activated without a mouse; the layout holds when the window is resized; every **[hard]** checklist item (section 10) holds.

**Order of work**, each step with its check:

1. Read the project's Godot version (`config/features` in `project.godot`) and language. Check: you can name both.
2. Build the tree from containers and anchors (sections 1-3). Check: nothing sets `position` or `size` of a container's child.
3. Assign one `Theme` at the screen root (section 4). Check: a child has its own `theme` only where a sub-section must differ.
4. Connect signals and wire focus (sections 5, 7). Check: every handler has a `connect` line or an editor connection.
5. Run the scene and walk the "done when" list.

**Version rule:** base examples target Godot 4.3+. Text tagged "N+" applies only at N or later; below N use the fallback beside it. The 3 fleet-addition references were written against 4.7. On an older project, or when an API fails to resolve, check it in the class reference of the project's version (editor Help, or the online docs with that version selected).

**When blocked:** if the scene cannot be run, or a "done when" fact still fails after 2 fix attempts, stop and report to whoever gave you the task: what passed, what you could not check and why. Ask that person a question once, with your recommendation; with nobody to ask, record it in your result and continue.

**You decide** layout shape, spacing, colors and motion: the reference scenes are wiring examples, not the required look. Where UI lives (`.tscn` or code) follows the project's convention; with none, put the tree in the scene file and keep scripts for wiring. Without the editor, do its steps in code: connect in `_ready()`, build a `Theme` as in section 1 of [theme-variations](references/theme-variations-and-runtime-styling.md). Use the project's language: examples are GDScript, and where a reference gives no C#, it is the same code in PascalCase.

> **Related skills:** **godot-responsive-ui** for multi-resolution scaling, **godot-hud-system** for in-game HUD patterns, **godot-dialogue-system** for dialogue UI presentation, **godot-tween-animation** for UI transition and animation effects. Load **godot-responsive-ui** when the UI must fit more than 1 resolution or aspect ratio, **godot-tween-animation** when a menu, panel or button animates, and **godot-input-handling** when focus navigation (section 5) or `gui_input` (section 7) needs input actions, gamepad mapping or rebinding.

---

## 1. Control Node Hierarchy

### How Control Differs from Node2D

`Control` is the base class for all UI nodes: it lives in a separate scene-tree branch from `Node2D`/`Node3D` with a fundamentally different layout model.

| Feature | `Node2D` | `Control` |
|---|---|---|
| Position model | World-space `position` (pixels from parent) | Anchor + offset relative to parent rect |
| Size | No intrinsic size | Has `size`, `minimum_size`, `custom_minimum_size` |
| Theme | None | Inherits and overrides `Theme` resources |
| Focus | Not applicable | Built-in focus system (`focus_mode`, `grab_focus()`) |
| Mouse events | Manual via `_input` | `gui_input`, `mouse_entered`, `mouse_exited` |
| Layout helpers | None | `Container` subclasses auto-arrange children |

### Control as Base Class

Every UI widget (`Button`, `Label`, `LineEdit`, etc.) extends `Control`. Key properties defined on `Control` itself:

- `anchor_left`, `anchor_top`, `anchor_right`, `anchor_bottom`: fractional values (0.0–1.0) relative to the parent rect
- `offset_left`, `offset_top`, `offset_right`, `offset_bottom`: pixel offsets applied after the anchor resolves
- `size_flags_horizontal`, `size_flags_vertical`: how the node participates in `Container` layout
- `theme`: a `Theme` resource; if `null`, walks up the tree to the nearest ancestor with one
- `focus_mode`: whether the node can receive keyboard/gamepad focus

Place UI nodes inside a `CanvasLayer` (or directly under the scene root's built-in canvas) so they render on top of the 3D/2D world, unaffected by `Camera` transforms.

---

## 2. Common Container Nodes

| Container | Purpose | When to Use |
|---|---|---|
| `VBoxContainer` | Stacks children vertically | Lists, option rows, vertical menus |
| `HBoxContainer` | Stacks children horizontally | Toolbars, stat rows, horizontal nav |
| `GridContainer` | Arranges children in a fixed-column grid | Inventory grids, key-binding tables |
| `MarginContainer` | Adds padding around a single child | Wrapping any node to give it breathing room |
| `PanelContainer` | Draws a `StyleBox` background, then lays out children | Card UI, dialog boxes, HUD panels |
| `ScrollContainer` | Makes its single child scrollable; clips overflow | Long lists, logs, scrollable settings |
| `TabContainer` | Stacks children as named tabs; shows one at a time | Settings screens, multi-section panels |

**Sizing tips:**
- Set `size_flags_horizontal = SIZE_EXPAND_FILL` on children that should fill available space.
- Use `custom_minimum_size` to prevent a child from collapsing to zero.
- `MarginContainer` reads margin from the theme property `margin_*`; override at runtime with `add_theme_constant_override("margin_left", 16)`.
- To cap a size (Godot 4.7+): `custom_maximum_size`, which wins over `custom_minimum_size`. Below 4.7 there is no such property.

---

## 3. Anchors & Margins

### How Anchor Presets Work

An anchor is a point on the **parent** rect expressed as a fraction (0 = top/left edge, 1 = bottom/right edge). Godot resolves the final pixel position of each edge as:

```
final_left   = parent_width  * anchor_left   + offset_left
final_top    = parent_height * anchor_top    + offset_top
final_right  = parent_width  * anchor_right  + offset_right
final_bottom = parent_height * anchor_bottom + offset_bottom
```

The editor exposes built-in presets:

| Preset | Anchor values | Use case |
|---|---|---|
| Full Rect | L=0, T=0, R=1, B=1 | Overlay / fill parent: most common for root UI |
| Center | L=0.5, T=0.5, R=0.5, B=0.5 | Fixed-size widget centred in parent |
| Top Left | L=0, T=0, R=0, B=0 | Fixed-size widget pinned to top-left corner |
| Top Right | L=1, T=0, R=1, B=0 | Fixed-size widget pinned to top-right corner |
| Bottom Center | L=0.5, T=1, R=0.5, B=1 | HUD element anchored to bottom centre |

### Setting Anchors in Code

`set_anchors_and_offsets_preset(Control.PRESET_*)` sets all 8 anchor and offset properties in one call: use it, then adjust `offset_*` for margins (negative on right/bottom).

The anchor-vs-offset rule (keep offsets at 0 and let anchors do the work) plus examples (full-rect fill, top-right HUD with 16 px margins, a half-screen side panel): [references/anchors-in-code.md](references/anchors-in-code.md)

---

## 4. Theme System

A `Theme` resource centralizes fonts, colors, and `StyleBox`es. Apply at the root and let inheritance do the work; use `theme_override_*` only for one-off tweaks. `StyleBoxFlat` covers most flat-design needs (`bg_color`, `border_color`, `corner_radius`, `border_width`); `StyleBoxTexture` for textures.

> See [references/theme-system.md](references/theme-system.md) for where to assign the Theme, StyleBoxFlat properties, font overrides, label outline and shadow, theme inheritance rules, and per-node `theme_override_*` methods.

---

## 5. Focus & Navigation

Focus modes (`FOCUS_NONE`, `FOCUS_CLICK`, `FOCUS_ALL`) gate keyboard/gamepad navigation. Wire chains with `focus_neighbor_top` / `_bottom` / `_left` / `_right`, or rely on automatic spatial detection. Call `grab_focus()` on the first interactive element when a menu opens.

> See [references/focus-and-navigation.md](references/focus-and-navigation.md) for focus mode details, `focus_neighbor` chain examples, gamepad/keyboard input handling, and grab_focus patterns.

---

## 6. Common UI Patterns

Three example scenes: a **main menu** (centered VBoxContainer with title + button list), a **settings screen with tabs** (`TabContainer` + child panels per category), and a **pause menu overlay** (full-rect `ColorRect` background + centered options panel, paused via `get_tree().paused = true`).

> See [references/ui-patterns.md](references/ui-patterns.md) for the full scene-tree fragments and GDScript wiring for each pattern.

A visual-only effect (shake, pulse) must not change the layout rect, or the container moves the siblings. On Godot 4.7+ use `offset_transform_*`. Below 4.7 it does not exist: tween something that leaves the rect alone, such as `modulate`, and check in the running scene that no sibling moves.

> **Version notes:** what 4.7 added or changed in `Control`, `PopupMenu`, `TextureRect`, `TabContainer`, `RichTextLabel` images and `GradientTexture2D` is in [references/ui-patterns.md](references/ui-patterns.md#godot-47-additions). Read it before you use an API tagged 4.7+, or when one fails to resolve.

---

## 7. Signals

`Button.pressed` for clicks, `Control.gui_input` for raw events on a node, `Control.mouse_entered` / `mouse_exited` for hover. Connect in `_ready()`, or in the editor (the Inspector's Node panel) when the project does it that way.

> See [references/signals.md](references/signals.md) for the signal catalog and the `connect` syntax in GDScript and C#.

---

## 8. FoldableContainer (Godot 4.5+)

`FoldableContainer` is a built-in accordion `Container` added in Godot 4.5: a toggle header plus collapsible children. Below 4.5, wire a `Button` to show/hide a `VBoxContainer`. Set `title`, set `folded` for the initial state, add children normally, and listen to `folding_changed(is_folded)`.

Construction, the key-properties table, and the toggle signal: [references/foldable-container.md](references/foldable-container.md)

---

## 9. Label Outline and Shadow

One `Label` can carry an outline and a shadow through theme overrides (`outline_size`, `font_outline_color`, `shadow_offset_x` / `_y`, `font_shadow_color`), so a duplicated node behind the text is not needed. Example, and how to stack more layers on 4.5+: [references/theme-system.md](references/theme-system.md#label-outline-and-shadow)

---

## 10. Checklist

**[hard]** items decide whether the UI is usable. The others are defaults: depart from one when the game needs it, and say why in your result.

- [ ] **[hard]** All interactive widgets (`Button`, `LineEdit`, `Slider`) have `focus_mode = FOCUS_ALL`. Why: otherwise keyboard and gamepad players cannot reach them
- [ ] **[hard]** `grab_focus()` called on the first interactive widget in `_ready()` for each screen. Why: without it nothing responds to a gamepad until a mouse click
- [ ] **[hard]** Containers (`VBoxContainer`, `HBoxContainer`, etc.) used for layout instead of manual `position` values. Why: a container resets its children's rects at every sort
- [ ] **[hard]** A StyleBox changed at runtime is `duplicate()`-d first. Why: the theme's StyleBox is shared, so a change shows on every control ([references/theme-variations-and-runtime-styling.md](references/theme-variations-and-runtime-styling.md), section 2)
- [ ] **[hard]** Player-written text reaches a `RichTextLabel` through `add_text()` or escaped BBCode, never as raw BBCode. Why: a player can otherwise insert tags ([references/rich-text-advanced.md](references/rich-text-advanced.md), section 1)
- [ ] **[hard]** A list of thousands of rows recycles a few row controls instead of making 1 node per row. Why: a `ScrollContainer` lays out and draws every child ([references/container-layout-advanced.md](references/container-layout-advanced.md), section 7)
- [ ] Root UI `Control` has anchor preset **Full Rect** (or appropriate preset for the layout)
- [ ] Decorative nodes (`Label`, `TextureRect`) have `focus_mode = FOCUS_NONE`
- [ ] Focus neighbours wired for non-linear layouts so gamepad navigation wraps correctly
- [ ] Pause menu root `Control` has `process_mode = PROCESS_MODE_ALWAYS`
- [ ] One `Theme` resource assigned at the screen root, not duplicated on every child
- [ ] `StyleBoxFlat` used instead of image assets for simple solid-colour panels
- [ ] `add_theme_*_override()` used for per-node overrides rather than assigning a whole new `Theme`
- [ ] `custom_minimum_size` set on widgets that must not collapse to zero
- [ ] Slider and volume code uses `linear_to_db` / `db_to_linear`, not raw linear values mapped to audio bus (example: settings screen in [references/ui-patterns.md](references/ui-patterns.md))
- [ ] Signals connected in `_ready()` (or via the editor); no polling of UI state in `_process`
- [ ] Tab order in `TabContainer` matches logical reading / navigation order
- [ ] If the project is on Godot 4.5+: accordion-style collapsible panels use `FoldableContainer` instead of manual Button + VBoxContainer wiring
- [ ] An outline plus a shadow on one `Label` uses theme overrides instead of a duplicated node (section 9)

## Fleet additions

Changes made to the copied source, to re-apply when the copy is refreshed: the opening block, the [hard] marks, the 4.7 notes and section 9 moved into references, C# blocks that only repeat the GDScript removed, and 3 added references:

- [references/theme-variations-and-runtime-styling.md](references/theme-variations-and-runtime-styling.md): type variations, duplicate-before-change StyleBoxes, theme-aware `_draw()`, runtime theme swaps, focus and hit-area rules.
- [references/rich-text-advanced.md](references/rich-text-advanced.md): player text without BBCode injection, link routing and hover, custom effect tags, reveal timing, log feeds.
- [references/container-layout-advanced.md](references/container-layout-advanced.md): stretch ratios, flow and aspect containers, responsive grid columns, custom containers, 3D previews, scroll timing, virtual lists, mouse filters.
