# Palette generation

`scripts/palette.py` makes colour ramps from seed colours, derives the roles, and checks contrast. It uses python3 3.10 or later and the standard library only. Run it as `python3 -I skills/design-system/scripts/palette.py <command>`. Same input gives the same output, byte for byte.

## When to run each command

| Step | Command | Use |
|---|---|---|
| Pick colours | `ramp` | You have 1 or more seed colours (brand or a row of `palettes.md`) and need ramps and roles |
| Probe a pair | `contrast` | You need the ratio of 2 colours, for example a hand-picked brand pair |
| Verify | `palette.py check` | A token JSON file exists and every role pair must pass before you ship |
| Apply overrides | `palette.py derive` | A base palette exists and a theme supplies status fills, tints or contrast grounds |

## ramp

```
palette.py ramp --seed accent=#2563eb --seed danger=#dc2626 --seed success=#15803d \
  --seed warning=#b45309 --seed info=#0d9488 --css tokens.generated.css --json palette.json
```

From the repository root, run `python3 -I skills/design-system/scripts/palette.py ramp --seed accent=<hex> --seed danger=<hex> --seed success=<hex> --seed warning=<hex> --seed info=<hex> --json palette.json --css palette.css`.

| Input | Meaning |
|---|---|
| `--seed ID=HEX` | A family. The ids `accent`, `danger`, `success`, `warning`, `info` also derive roles. Other ids make ramps only. Hex has 3 or 6 digits. |
| `--neutral ID=HEX` | The neutral family. Default: a gray family named `neutral`. |
| `--pin ID:MODE:STOP=HEX:POLICY[:MAX_DELTA_E]` | A pin for a named family. Repeat the option for each pin. |
| `--gray-tint` | `none` (default), `warm`, `cool` or `from-seed`. Tints the neutral ramp. |
| `--vividness` | 0 to 100, default 50. 0 is gray, 50 is the seed's own weight, 100 is about 1.5 times. |
| `--modes` | `light`, `dark` or `both` (default). |
| `--stops` | One colour per tone stop, default `0,5,...,100` (21 stops). Use `0,10,...,100` (11 stops) for a compact ramp. |
| `--mute-keep` with `--mute-full-until` and `--mute-recover-at` | Optional. Dark ramps only. Keeps a share of chroma at dark stops so vivid hues do not glare. |
| `--json PATH`, `--css PATH` | Output files. With neither option, JSON goes to stdout. |

A tone determines starting lightness. Pin corrections can shift that lightness. Before pin corrections the dark ramp uses 15 percent less chroma.

### Output

- JSON key `families`: `<id>.<mode>.<stop>` is a hex colour. Primitive layer.
- JSON key `roles`: `light` and `dark` maps of semantic tokens, with shadcn names (`background`, `primary`, `primary-foreground`, `muted-foreground`, `destructive`, ...). Status roles add `<intent>-foreground`, `<intent>-muted` (pale fill), `<intent>-muted-foreground`, `<intent>-text` and `<intent>-border`. Intents: `destructive` (from `danger`), `success`, `warning`, `info`.
- JSON key `diagnostics`: per family and mode: `monotonic`, neighbouring `min_delta_e` and `max_delta_e`, `max_hue_drift` in degrees, `risks` (`blue-to-purple`, `yellow-to-brown`), `mapped_stops` and `pins`. Each pin records its requested and received hex and the ΔE between them.
- JSON key `contrast`: records for stop searches, including each token, mode, preferred and chosen stops, measured ground colors, truncated worst ratio, threshold, result and reason when a stop moves or fails (see [Contrast check in tokens.md](tokens.md#contrast-check)).
- JSON key `balance`: the 2 closest families (a small `closest_delta_e`, under about 15, means they look the same) and `chroma_ratio` (above about 2 means out of balance).
- JSON key `receipt`: method name and version, build id, `sha256` of `families` and `roles`, and the full normalized request. Store it in the theme record. Regenerating from the receipt gives the same `sha256`.
- CSS: `:root` holds light, `.dark` holds dark. Primitives are `--color-<id>-<stop>`, for example `--color-accent-50`. Roles are bare shadcn names.

### Read warnings

Warnings go to stderr, 1 per line.

- `light <intent> fill ... is under 3:1 against a surface`: the seed fails the fill boundary rule. The line names the first darker colour that passes. Use it as the seed and run again.
- `no stop reaches N:1`: a searched role has no passing stop. The ramp is too light or too dark for that ground. Change the seed or the gray tint.
- `ramp is not monotonic`: a ramp loses lightness order. Do not ship it. Lower `--vividness`.

## Derivation rules in short

See [Role derivation in tokens.md](tokens.md#role-derivation) for fixed stops, fill pins and contrast searches.

## contrast

`palette.py contrast <foreground> <background>` takes 3- or 6-digit hex colours and prints the ratio as described in [Contrast check in tokens.md](tokens.md#contrast-check).

## check

`palette.py check <file>` reads ramp JSON or per-mode role maps such as `{"light": {...}, "dark": {...}}`. Ramp JSON uses the modes and role families in its receipt. Files without a receipt require both modes and the full role set. Use `--modes light|dark|both` to select modes explicitly. The command prints each pair and names each missing mode or token. Any missing data or failing ratio makes it exit 1.

Run `python3 -I skills/design-system/scripts/palette.py check palette.json` from the repository root and verify it exits 0.

See [Contrast check in tokens.md](tokens.md#contrast-check) for required pairs across surfaces, compositing and component checks.

## Exact brand colours

For example, pass `--pin brand:light:50=#2563eb:pin-exact` to fix stop 50 of a family named `brand`. `pin-pull` moves the generated color 35 percent toward the pin in OKLCH. `pin-near` requires a non-negative last argument in ΔE units and keeps the result within that distance. Use at most one pin per family, mode and stop. Stop 0 is `#000000` and stop 100 is `#ffffff`, including pins.

Pin colors supply the source color for the ramp. Between pins the source hue follows the shorter arc. The policy correction blends between pins and fades outside their span over 25 tones. A nonmonotonic pinned ramp rejects its family, reports the family and mode, and makes the command exit 2. The JSON still includes families that generated successfully.

Role seeds get an exact light seed pin. Gray role seeds use a neutral ramp with their own tint. Neutral seeds other than pure black and white get exact pins in both modes. A chromatic dark seed pin requires passing content and surface contrast and a monotonic final ramp. An explicit pin at the seed stop takes precedence.

## derive

Supply overrides by mode to get merged role maps as described in [Role derivation in tokens.md](tokens.md#role-derivation).
