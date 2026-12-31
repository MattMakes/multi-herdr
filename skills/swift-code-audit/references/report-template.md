# Audit Report Skeleton

Copy this structure into the report path you were given and fill in.

The numbering rules, the per-finding fields and the severity guide are in `SKILL.md` (Step 5 and Severity guide). This file only shows the shape.

```markdown
# <App Name> Code Audit

Generated <YYYY-MM-DD>. Scope: ~<N> Swift files (+ <M> shader or kernel files, if any) across <list of targets>. `<excluded dirs>` are excluded by request (intentional archive per the project docs).

Findings cite `path/to/file.swift:LINE` so you can jump straight to them in Xcode. Each item has a recommended action; no code changes were made.

---

## 1. Executive summary

Top items to address, in priority order:

1. **[Critical] <one-line title>** - §N.M - `path:line`. <one-sentence consequence>.
2. **[Critical/Security] <…>** - §N.M - …
3. **[High] <…>** - §N.M - …
4. <… 5 to 10 items in all>

---

## 2. Quick wins (≤30 min each)

These deliver outsized value relative to effort and have no architectural ripples.

- **<action>** - §N.M - `path:line`. <one-line rationale>.
- …

---

## 3. Concurrency

### 3.1 <Title — usually the root cause, e.g. "ClassFoo should be @MainActor">
- **Location:** `path:line` (and list of affected call sites if grouped)
- <What, Why, Action and Severity: the per-finding template of `SKILL.md` Step 5>

### 3.2 <next finding — keep the `3.2`, `3.3`, … numbering>

---

## 4. API modernity

(Deprecations, replacements available at the deployment target.)

### 4.1 <title>

### 4.2 <…>

---

## 5. Bugs / logic errors

### 5.1 <title>

### 5.2 <…>

---

## 6. Security

### 6.1 <title>

### 6.2 <…>

---

## 7. Performance

### 7.1 <title>

### 7.2 <…>

---

## 8. SwiftUI / UI

(If the project does not use SwiftUI, put its UIKit / AppKit view findings here. With nothing to report, keep the heading and write `_No findings._`.)

### 8.1 <title>

### 8.2 <…>

---

## 9. Dead code / duplication / refactor

### 9.1 Files to delete outright
- `path/to/file.swift` — <reason>.
- …
- **Severity:** <per the guide> (~<N> LOC removed)

### 9.2 <duplicated helper name>
- **Locations:** `path1:line`, `path2:line`
- **Action:** Extract to <shared location>.
- **Severity:** <per the guide>

### 9.3 <…>

### 9.N Files with poor cohesion
- **`path`** - <the jobs it mixes> - <split proposal>. Severity: <per the guide>.
- …

### 9.N+1 Unresolved TODOs / FIXMEs
- `path:line` — <quoted comment>.
- …
- **Severity:** <per the guide>

### 9.N+2 Magic constants
- <constant> at `path:line`, `path:line` — name it once.
- …
- **Severity:** <per the guide>

---

## 10. Cross-cutting recommendations

Patterns worth applying repo-wide rather than one finding at a time:

1. **<pattern>**. <one-paragraph rationale tying together multiple findings>.
2. **<pattern>**. …
3. …

---

## 11. What was NOT audited

- `<excluded dirs>` (intentional archive).
- Algorithmic correctness of <domain-specific code, e.g. Metal kernels, ML models>.
- Build settings / Xcode project structure beyond shared schemes.
- Third-party SPM/CocoaPods dependency internals (<list>).
- Tests under `<test target paths>` — quick scan only; no deep coverage review.
- The `<extension target>/` targets got light coverage. Their entitlements files were not opened; verify they match the App Group identifier used elsewhere.
- StoreKit 2 product configuration in `<.storekit file>` — file structure only, not whether each product matches App Store Connect.
- Localization and string catalogs — not assessed.
- <Anything else specifically out of scope>.

---

## 12. Verification

Spot-check pattern: open Xcode, command-click the `path:line` reference in this report — it should land on the cited line. Each Critical / High finding has an exact line range, not "scattered throughout."

For each Critical and High item, here are the lines that prove the claim.

- **§5.1** — open `path`, lines `42-47`. <one-sentence verification — what to look at>.
- **§3.2** — open `path`, line `118`. <…>.
- **§6.1** — …

If any finding doesn't reproduce when you visit the line, send the specific reference back for re-investigation.
```

## Notes on filling the template

- **Every `§N.M` and `9.N` in the skeleton is a placeholder.** Replace each with the real number of the finding.
- **Executive summary is curated, not algorithmic.** Pick the 5-10 highest-impact items across all categories; some Critical items may not appear here if they're already obvious from another finding.
- **The bullets under "What was NOT audited" are examples.** Keep only the ones that are true for this audit, and add what you skipped or could not read.
- **Cross-cutting recommendations** is where you connect dots. If three separate findings all point at "CaptureState should be @MainActor," call that out as one repo-wide change.
- **Verification section is the trust contract.** For each Critical and High, name the literal lines the reader can open to confirm the claim, taken from `verified.md`. If you can't, the finding is not Critical or High.
