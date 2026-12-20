---
name: web-platform-guides
description: Use when building or fixing web UI or front-end code with native HTML, CSS or browser APIs - dialogs, popovers, forms, layout, scroll effects, accessibility, performance, security, PWA, WebAssembly - or when you must decide whether the platform already does what a library or custom script would.
---

# Web Platform Guides

Short guides on native HTML, CSS and browser APIs. Use the platform before a library or custom script, and give each feature a fallback that matches its support.

## When to use

- You are about to write a widget, effect or helper that the browser may already provide.
- You add or fix a form, overlay, layout, scroll effect, focus path or loading strategy.
- You review front-end code for old patterns or missing fallbacks.
- Not for: browser extensions, server code, or look and visual taste (use `ui-taste` if available). `visual-design.md` says how to build an effect with the platform: the API, the fallback and the support. Whether the effect, color or type fits the design is the call of `ui-taste`.

## Find a guide

The guides are local files. There is no command-line tool and no network step.

1. Search the index in `references/index.md` for your need. It has 1 row for each guide: `id`, `Use when`, file.
2. Search the files when the index has no clear row:

   ```sh
   rg -n -i '^use when:.*<word>' references/
   rg -n '<element, property or API name>' references/
   ```

3. Print 1 guide by its id, not the whole file. Replace `<id>` and `<file>`:

   ```sh
   rg -n -A50 '^## <id>$' references/<file>
   ```

   Stop at the next `## ` heading.

Paths are relative to this skill folder. If no guide fits, say so and work from current platform documentation.

| File | Covers |
| --- | --- |
| `ui-behaviors.md` | interaction behaviors |
| `ui-components.md` | composed components |
| `ui-atoms.md` | single controls and small parts |
| `forms.md` | form input and validation |
| `css.md` | CSS features and layout |
| `visual-design.md` | visual effects |
| `html.md` | HTML elements and attributes |
| `accessibility.md` | assistive technology and keyboard use |
| `user-experience.md` | flows and feedback |
| `performance.md` | loading and runtime speed |
| `security.md` | browser security |
| `js.md` | JavaScript language and APIs |
| `built-in-ai.md` | on-device AI APIs |
| `webmcp.md` | page tools for agents |
| `pwa.md` | installable and offline apps |
| `privacy.md` | user data and permissions |
| `wasm.md` | WebAssembly |

## Apply a guide

A guide has `Use when`, `Rules`, `Example`, `Fallback`, `Support` and `See also`. Some guides have no example.

1. Check that `Use when` matches your case. If it does not, search again.
2. Follow the numbered rules. Adapt the example to the project's names, framework and style; do not paste it unread.
3. Add the fallback with its feature test whenever the project's target browsers do not all support the feature. Detect the feature, never the browser name.
4. Check support before you ship. The data in the guides is dated 2026-11. When today is more than 6 months after that date, treat every `Support` line as unverified and verify each feature you ship. Otherwise, if `Support` says the feature is not widely available, verify its current status for the project's target browsers, and say what you checked. If you cannot verify it, keep the fallback and report the support as unverified.
5. Test the result in a browser, including the fallback path.

## Precedence

- On platform API use and browser support, these guides win.
- On look, `ui-taste` and the direction contract win.
- For a scroll effect, a CSS scroll timeline (`animation-timeline`) is the first choice. Use GSAP (the skill `motion-gsap`, if available) only for what CSS cannot do.

## Edit a guide

After you add, rename or change a guide, or its `Use when` line, run `python3 -I scripts/check_index.py` from this skill folder. It exits 1 when `references/index.md` and the guides differ. Update the index row until it exits 0.

## Out of scope

Browser extensions: manifests, content scripts, service workers of an extension and `chrome.*` APIs are not covered.
