---
name: design-system
description: Use when creating, extending, or auditing a design system in code - design tokens, CSS variables, a Tailwind or shadcn/ui theme, type, spacing and color scales, dark mode, component state specs, or a DESIGN.md that agents and people build from.
---

# Design System

Build one source of truth for visual decisions, wire it into the code, and prove it holds: every color pair passes contrast, every component state exists, and no component carries a raw value.

## When to use

- A project needs tokens, a theme, or a `DESIGN.md` before UI work starts.
- An existing UI has drifted: raw hex values, random spacing, missing states, a broken dark mode.
- You add a component and must spec its variants, sizes, and states.
- You move a theme between Tailwind v3, Tailwind v4, and shadcn/ui.

Not for: brand voice, positioning, or logo rules (use the `brand-identity` skill if available); page-level taste and layout critique (use `ui-taste` if available); animation choreography (use `motion-gsap` if available).

## Inputs

- The repository: framework, CSS entry points, `tailwind.config.*`, `components.json`, existing tokens, existing `DESIGN.md`.
- Brand inputs if any: brand guidelines, logo colors, fonts. Brand values override the reference palettes here.
- Product type, audience, density (marketing page vs dashboard), and the required modes (light, dark, or both).
- The accessibility target. Default: WCAG 2.2 AA.

If product type, required modes, or the accessibility target is missing and changes the result, ask with `horch tell orchestrator "[<role>] QUESTION: ..."`, state your default, and continue with the default for independent steps.

## Workflow

1. **Audit what exists.** Search for token sources: `:root` custom properties, `@theme` blocks, `tailwind.config.*` theme keys, `components.json`, CSS-in-JS theme objects, `DESIGN.md`. Count raw values in components (see the grep in step 8).
   Check: a written list of every token source with its path, and a decision "extend X" or "create new". Never create a second token system beside an existing one.

2. **Set the direction.** Choose a style, seed colors, and a font pairing that fit the product. Start from brand inputs; otherwise use `references/styles.md`, `references/palettes.md` (seed rows), and `references/font-pairings.md` as starting points, not as final answers.
   Check: one paragraph that names the style, the seed colors (1 primary and at most 1 accent, plus a seed per status), the heading and body fonts, the density, and the modes. Every choice has a one-line reason tied to the product.

3. **Generate the palette and define primitives** (layer 1). From the repository root, run `python3 -I skills/design-system/scripts/palette.py ramp --seed accent=<hex> ... --json palette.json --css palette.css` with 1 `--seed` per family. See `references/palette-generation.md` sections ramp, Output and Read warnings. For each warning on stderr, apply the fix that Read warnings gives (a darker seed, another seed or gray tint, a lower `--vividness`) and run the command again. Then see `references/tokens.md` section Primitive scales and `references/font-pairings.md` section Loading example.
   Check: the script exits 0; every ramp is monotonic; the 2 closest families differ by `closest_delta_e` of about 15 or more; all raw values live in one primitives block or file; no primitive name carries meaning (`accent-50`, not `brand-blue`).

4. **Define semantic tokens** (layer 2). Use the derived light and dark roles from `palette.json` as described in `references/tokens.md` section Semantic set. Edit a role only for a reason you can write down, such as a brand value.
   Check: follow `references/palette-generation.md` section check and `references/tokens.md` section Contrast check, including after a hand edit. `python3 -I skills/design-system/scripts/palette.py check palette.json` must exit 0. On exit 1, read each failing pair or missing token that it prints. Fix a hand-edited role, or change the seed and go back to step 3. Run the check again until it exits 0. Never ship a ramp that step 3 warned is not monotonic.

5. **Spec components** (layer 3). See `references/components.md` sections States and Spec template.
   Check: a state matrix per component with no empty cell. Component tokens point at semantic tokens only.

6. **Wire it into the code.** Emit CSS variables, map them into the Tailwind theme (v4 `@theme inline` or the v3 config), and align shadcn/ui variables. Load `references/shadcn-tailwind.md`.
   Check: the project builds; a utility such as `bg-primary text-primary-foreground` renders the token value; theme switching changes only semantic variables.

7. **Dark mode.** See `references/tokens.md` section Dark mode rules.
   Check: run `python3 -I skills/design-system/scripts/palette.py check palette.json --modes dark`; it must exit 0. Then follow `references/ux-guidelines.md` section Pre-delivery pass for screenshots. If no browser tool is available, take no screenshots: report the dark-mode screenshot item as unverified, not as passed.

8. **Verify the code obeys the system.** Run, adapting paths:
   `grep -rnE '#[0-9a-fA-F]{3,8}\b|rgba?\(|hsla?\(' src --include='*.tsx' --include='*.jsx' --include='*.vue' --include='*.svelte'`
   `grep -rnE '\b(p|m|gap|w|h|text|rounded)-\[[0-9.]+(px|rem)\]' src`
   Check: zero hits outside token files, or each remaining hit has a written reason. Follow `references/ux-guidelines.md` sections 1 and 4 and Pre-delivery pass for focus, reduced motion and responsive checks.

9. **Write or update `DESIGN.md` and its theme record.** See `references/design-md-template.md` section Template and `references/theme-spec-template.md` section Body sections, in this order.
   Check: every value in `DESIGN.md` matches the code; a reader can build a new screen from `DESIGN.md` alone; the record names a test that can fail for each contract.

## Review checklist

- [ ] One token source; no parallel system.
- [ ] Primitive, semantic, and component layers exist and reference downward only.
- [ ] `python3 -I skills/design-system/scripts/palette.py check palette.json` exits 0 in every mode (text 4.5:1, large text and UI 3:1).
- [ ] Every component has all applicable states, including focus-visible, disabled, loading, and error.
- [ ] Raw-value grep returns zero unexplained hits.
- [ ] Dark mode overrides semantic tokens only and was checked on its own.
- [ ] Reduced motion, keyboard focus, and the 4 breakpoints were checked.
- [ ] `DESIGN.md` exists, is complete, and matches the code; the theme record exists and holds the palette receipt.

For any UI review, use the priority order and Pre-delivery pass in `references/ux-guidelines.md`.

## Worker coordination

Follow the assigned brief and repository instructions. For a material ambiguity or a missing prerequisite, use `horch tell orchestrator` with a concise question, evidence, and the affected step. Continue independent work and block only the dependent action. Do not wait on an interactive human prompt or add approval checkpoints when the work is already authorized.
