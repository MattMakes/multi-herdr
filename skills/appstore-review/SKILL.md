---
name: appstore-review
version: "1.2.0"
description: "App Store review readiness audit for iOS apps. Scans the codebase, entitlements, Info.plist, privacy manifests, paywall/subscription UI, and metadata for anything that could trigger a warning or rejection during App Store review. Invoke explicitly when preparing a submission. Do NOT trigger automatically."
agents:
  - claude-code
tags:
  - ios
  - app-store
  - review
  - submission
  - privacy-manifest
  - storekit
trigger: manual
last_verified: "2026-07-24"
---

# App Store Review Readiness Audit

## Purpose
Goal: tell the owner of an iOS app what to fix before submitting to Apple, by
auditing two tracks (**code/entitlements** and **submission metadata**) and
delivering one summary table.

**Reference file**: `references/appstore-review-ref.md`. Open it only to look
up the Apple URL behind a check, a field limit or a dated detail.

---

## How to Run the Audit

Execute every section below **in order**. For each checkbox item, inspect
the relevant files/config and give it one status with a one-line explanation.
At the end, produce the summary in Output Format.

**Statuses:**
- **FAIL:** Apple documents it as a rejection or upload block (for example,
  its section cites a guideline or error code) and this run's evidence shows a
  violation.
- **WARN:** a risk or best practice, not a documented rejection cause. Items
  marked *(style)* or *(quality)* are WARN at most, never FAIL.
- **PASS:** evidence from this run shows the item is met.
- **UNVERIFIED:** an item marked *(runtime)* needs the running app, a network
  request, Xcode Organizer, or App Store Connect. Report it PASS or FAIL only
  with evidence you produced in this run (simulator output, an HTTP response,
  read-only App Store Connect output). Otherwise report **UNVERIFIED** and say
  what would verify it. Never count an UNVERIFIED item as passing.
- **N/A:** the feature is absent (no purchases, no login, no face APIs).
  State the evidence ("no StoreKit import found").

**Effort and blockers:**
- Fetch public URLs (support, privacy policy, terms). Build or run the app
  only when it launches in a simulator without setup; else UNVERIFIED.
- Query App Store Connect only with a read-only tool already installed and
  signed in (for example `asc`). Do not set one up.
- A command or fetch fails: retry once, then UNVERIFIED with the error.
- Several app targets: audit the one the task names, else the main app
  target, and state the choice.
- No iOS app project found: stop and report that instead of the table.
- Other questions: ask whoever gave you the task, once, with your
  recommendation. With nobody to ask, record it under Recommendations and
  continue.

This audit is read-only. It never changes App Store Connect and never submits.

Do NOT skip sections. Do NOT ask which sections to run: run them all.

**Done when:** every section from 1.1 to 2.7 has a table row; every FAIL, WARN
and UNVERIFIED item is listed under the table; every N/A states its evidence;
the closing statement matches the counts.

---

## Track 1 - Code & Entitlements Audit

### 1.1 App Completeness (Guideline 2.1)

- [ ] App launches without crashing on a clean install *(runtime)*
- [ ] No placeholder or Lorem Ipsum text anywhere in the UI (search UI source files, `.swift` in a Swift app, and asset catalogs)
- [ ] No TODO/FIXME/HACK comments that mark user-facing work as unfinished *(style)*
- [ ] All navigation paths are functional: no dead-end screens or unimplemented buttons *(runtime)*
- [ ] All URLs (support, privacy policy, terms) are valid and load correctly *(runtime)*
- [ ] Login/onboarding flows complete without errors *(runtime)*
- [ ] Deep links and universal links resolve correctly (if applicable) *(runtime)*
- [ ] App works in airplane mode or gracefully handles no-network state *(runtime)*

### 1.2 Privacy Manifest (ITMS-91053 / ITMS-91061)

Upload errors: ITMS-91053 = a Required Reason API in use is not declared.
ITMS-91061 = a third-party SDK on Apple's list has no privacy manifest.

- [ ] `PrivacyInfo.xcprivacy` exists in the app target
- [ ] Usage is checked in every Required Reason API category on Apple's current list (as of last_verified, 5; keys and grep targets: reference file, section 3)
- [ ] Every used Required Reason API has a matching declaration with an approved reason code
- [ ] `NSPrivacyCollectedDataTypes` accurately reflects all data the app collects
- [ ] `NSPrivacyTracking` is set correctly (`true` only if using IDFA, the advertising identifier, with App Tracking Transparency, ATT)
- [ ] Third-party SDKs on Apple's list include their own privacy manifests
- [ ] Generate a Privacy Report via Xcode Organizer to cross-check declarations *(runtime)*

### 1.3 Subscription & IAP Compliance (Guideline 3.1.1 / 3.1.2)

IAP = in-app purchase.

**Paywall UI: required disclosures (Guideline 3.1.2(c) + Schedule 2 §3.8(b) of the Apple Developer Program License Agreement, ADPLA):**
- [ ] Subscription name and duration displayed
- [ ] Full renewal price is the **most prominent pricing element** (not monthly equivalent)
- [ ] Free trial duration and post-trial price shown (if applicable)
- [ ] Tappable, functional links to Terms of Use and to Privacy Policy
- [ ] "Restore Purchases" button/mechanism is accessible (Guideline 3.1.1)
- [ ] No dark patterns: fake urgency, hidden annual pricing, a pre-selected expensive option without clear disclosure
- [ ] Auto-renewal language present (e.g., "Subscriptions auto-renew unless canceled at least 24 hours before the end of the current period")
- [ ] Cancellation/management instructions present (or use `AppStore.showManageSubscriptions(in:)`)

**StoreKit implementation:**
- [ ] The purchase API in use is not deprecated (as of last_verified: StoreKit 2 is current; StoreKit 1 / `SKPaymentQueue` is deprecated)
- [ ] Transactions are verified (JWS, the signed transaction format, is checked, or RevenueCat handles it)
- [ ] Entitlements update correctly after purchase, restore, and subscription expiry *(runtime)*
- [ ] Grace period handling implemented (if enabled in App Store Connect)
- [ ] Sandbox purchases work correctly in the app *(runtime)*

**App Store Connect configuration** *(runtime: every item)*:
- [ ] Each IAP product is attached to a review submission or approved (status names as of last_verified: reference file, section 2)
- [ ] IAP **App Review screenshot** is a raw capture of the actual purchase UI at a currently accepted device screenshot size (see 2.2), **not** 1024×1024 (that is the adjacent **promotional image** field, rejected as a review screenshot)
- [ ] Each IAP has a review screenshot (one capture of a purchase sheet showing several SKUs serves each of them)
- [ ] Per-IAP review notes: how to reach the purchase in-app, what it unlocks, the restore mechanism, and a note if no account is required
- [ ] Subscription group configured correctly
- [ ] Pricing set for all required territories

Which products must ride along with the version: Section 2.7.

### 1.4 Privacy & Data Handling (Guideline 5.1)

- [ ] Privacy Policy URL is set in App Store Connect and is accessible *(runtime)*
- [ ] Privacy Policy URL is also accessible from within the app
- [ ] App Privacy nutrition labels in App Store Connect match actual data collection *(runtime)*
- [ ] If app uses IDFA: ATT prompt is implemented (`ATTrackingManager.requestTrackingAuthorization`)
- [ ] If app uses third-party AI: explicit consent for data sharing (Guideline 5.1.2(i))
- [ ] Account deletion option provided if the app has account creation (Guideline 5.1.1(v))

**Pre-permission priming copy (Guideline 5.1.1(iv)):**
- [ ] Grep onboarding/priming views for buttons shown **before** a system permission prompt labeled "Enable …", "Allow …", or "Turn On …". They must use neutral wording ("Continue"/"Next"); a button that pre-answers the system prompt is a 5.1.1(iv) rejection

Note: only the button label must be neutral; explanatory body copy is fine.
Post-denial screens that point to Settings are exempt ("Open Settings").

### 1.4b Face & Biometric Data (Guideline 2.1 / 5.1)

If the app uses Vision / face-detection APIs **at all**, even purely on-device with
zero collection, expect Apple's six-question face-data questionnaire during review. Its areas:
collection and use, sharing (and with whom), retention, deletion, storage
(on-device or server), and where the privacy policy discloses it (Apple asks
you to quote the text).

- [ ] Privacy policy has an explicit, quotable **"Face data"** section covering those areas. Generic "photos" language does **not** satisfy the reviewer
- [ ] That section lists **every** face-detection call site in the binary. Apple checks claims against actual API usage (an overlooked export-time detection is enough to fail)
- [ ] No faceprint / face-recognition APIs or, if present, ADPLA §3.3.3(C)/(K) compliance is documented
- [ ] Third-party AI processors' retention claims match the processor's **own documented** policy. Claim zero retention only with a contractual Zero Data Retention (ZDR) agreement in place
- [ ] Pre-drafted answers to the six questions are kept with the submission metadata (the App Store Connect reply box caps at 4,000 characters: excerpt long policy quotes)

### 1.5 App Transport Security

- [ ] No `NSAllowsArbitraryLoads = YES` in Info.plist (unless justified)
- [ ] All network connections use HTTPS / TLS 1.2+
- [ ] If domain exceptions exist via `NSExceptionDomains`, each has a documented justification

### 1.6 Export Compliance

- [ ] `ITSAppUsesNonExemptEncryption` is set in Info.plist
- [ ] If only standard HTTPS (URLSession), value is `NO` (exempt)
- [ ] If custom encryption is used, value is `YES` and CCATS/ERN documentation (the US export classification paperwork) exists

### 1.7 Entitlements & Capabilities

- [ ] Only required entitlements are present (an unused capability is a WARN)
- [ ] App ID is explicit (non-wildcard), which IAP requires
- [ ] In-App Purchase capability is enabled in Signing & Capabilities
- [ ] Push Notification entitlement present only if push is implemented
- [ ] No `com.apple.developer.in-app-payments` unless Apple Pay is used (this is NOT the IAP entitlement)

**Platform destinations (drive screenshot demands, see 2.2):**
- [ ] `TARGETED_DEVICE_FAMILY` matches product intent (`1` for iPhone-only; the Xcode template default `"1,2"` declares iPad and triggers iPad screenshot demands)
- [ ] `SUPPORTS_XR_DESIGNED_FOR_IPHONE_IPAD`, Mac Catalyst, and other designed-for destinations are deliberately set, not left at template defaults

Note: review may still run the app on an iPad in compatibility mode.

### 1.8 Code Quality Flags

- [ ] No `print()` statements in production code (use `os.Logger`) *(style)*
- [ ] No force-unwraps (`!`) outside of tests *(style)*
- [ ] No hardcoded API keys, secrets, or tokens in source
- [ ] No references to internal/debug URLs, test servers, or staging endpoints
- [ ] No `#if DEBUG` blocks that expose test UI in release builds

---

## Track 2 - Submission Metadata Checklist

Where the metadata comes from:
- Look first for metadata files checked into the project (store-listing text,
  screenshots). They are evidence: name the file and note that it is the
  project's copy, not App Store Connect.
- Anything visible only in App Store Connect is *(runtime)*: every item of
  2.0, 2.5 and 2.7, and each item of 2.1, 2.2 and 2.6 that no checked-in file
  covers. Sections 2.3 and 2.4 are read from the project.

### 2.0 One-Time App Information Gates

These app-level settings silently block **Add for Review** until complete.

- [ ] **Content Rights Information** declared on the App Information page (third-party content, yes/no: typically "no" for user-generated-only content, "yes" for external/web content)
- [ ] All required App Information fields complete before the first **Add for Review**

### 2.1 App Store Connect Metadata

- [ ] App Name: ≤30 characters, no keyword stuffing
- [ ] Subtitle: ≤30 characters
- [ ] Description: no placeholder text
- [ ] Description: hook in first line, benefits over features *(quality)*
- [ ] Keywords: ≤100 characters, comma-separated, no spaces after commas, no duplicates of title words
- [ ] Promotional Text: set (editable without new version) *(quality)*
- [ ] What's New: written in plain language, user-benefit framing *(quality)*
- [ ] Support URL: set and loads correctly *(runtime)*
- [ ] Privacy Policy URL: set and loads correctly *(runtime)*
- [ ] If app has subscriptions: Terms of Use (EULA) link in App Description OR custom EULA set in App Store Connect
- [ ] Same: Privacy Policy link in App Description
- [ ] Same: auto-renewal language in App Description (price, duration, cancellation)
- [ ] Copyright: set with current year and correct entity name
- [ ] Primary Category and optional Secondary Category set appropriately

### 2.2 Screenshots & Previews

- [ ] At least one iPhone screenshot set at an exact size Apple currently accepts as an upload slot (as of last_verified: 6.9" = 1320×2868 or 6.5" = 1284×2778; other real device sizes such as 6.3" are **not** upload slots)
- [ ] iPad screenshots if universal app
- [ ] Screenshot demands beyond iPhone (iPad, visionOS): re-audit the declared destinations in Section 1.7
- [ ] Screenshots are in JPEG or PNG format
- [ ] App previews ≤30 seconds, H.264 or ProRes 422 (if used)
- [ ] Screenshots show actual app UI: no placeholder, fake or misleading images

### 2.3 App Icon

- [ ] 1024x1024 App Store icon provided
- [ ] Icon does not contain transparency or alpha channel
- [ ] Icon is not a duplicate of another app's icon
- [ ] In-app icon matches App Store icon

### 2.4 Version & Build

- [ ] Version number bumped appropriately (semantic versioning)
- [ ] Build number incremented from last upload
- [ ] Both app target AND extension targets (if any) have matching version/build
- [ ] Built with the SDK version Apple currently requires (reference file, section 5)

### 2.5 Age Rating

- [ ] Age rating questionnaire completed in App Store Connect
- [ ] Rating reflects actual content (especially AI/chatbot content if applicable)
- [ ] Answers are current: they cover the expanded ratings (13+/16+/18+) and their questions

### 2.6 Review Notes

- [ ] If app has login: demo credentials provided in review notes
- [ ] If app has special flows (subscriptions, hardware): instructions provided
- [ ] If app uses on-device AI: note about device/OS requirements
- [ ] If app has subscriptions: review notes say where the in-app subscription disclosures are (paywall, settings)
- [ ] Contact information for the reviewer is current

### 2.7 Review Submission Assembly (Guideline 2.1(b))

App Store Connect groups a version and its IAPs into a single **review
submission**. Breaking these rules causes 2.1(b) App Completeness rejections:

- The **first-ever IAP of an app MUST be attached to the SAME review submission as the app version.** A version submitted alone while products sit in "Prepare for Submission" is rejected under 2.1(b), and Apple's remedy is submitting the IAPs **plus a new binary**.
- **One review submission per platform at a time.** While a version is Waiting for Review / In Review, IAPs sent for review land in a **separate draft submission** that does **not** ride along, and no UI path attaches them: you wait for a rejection or approval.

Checks:
- [ ] All IAP products referenced by the binary are **attached to the same review submission as the version** (not merely in a "ready" state)
- [ ] First-ever IAP: confirmed **inside the version's submission BEFORE** clicking **Add for Review** on the version

Note, for Recommendations: a version in review without its IAPs should expect
2.1(b): prepare a new build number. An approved version with unapproved IAPs
ships a paywall that cannot load products: hold manual release.

---

## Output Format

One row per section. The row's status is the worst item status in this order:
FAIL, UNVERIFIED, WARN, PASS. N/A items do not count; a row is N/A only when
all of its items are. Name the failing and unverified items in Notes.

```
## App Store Review Audit - [App Name]
Date: [YYYY-MM-DD]

### Results
| # | Check | Status | Notes |
|---|-------|--------|-------|
| 1.1 | App Completeness | PASS/WARN/FAIL/UNVERIFIED/N/A | ... |
| ... | ... | ... | ... |

### Critical Issues (FAIL: must fix before submission)
- [list]

### Warnings (WARN: should fix, risk of rejection)
- [list]

### Unverified (UNVERIFIED: needs runtime or App Store Connect evidence)
- [list, with what would verify each]

### Recommendations
- [list]
```

If there are zero FAIL items and zero UNVERIFIED items, state: "No blocking issues found."
If there are zero FAIL items but some UNVERIFIED items, state: "No blocking issues found in the checks that could be verified." Then list the UNVERIFIED items.

---

## When Requirements Change

"As of last_verified" means true on the front-matter `last_verified` date.
Where Apple's live page (URL in the reference file) differs from this skill,
the live page wins and the report notes the difference. If you cannot fetch
the page, use the skill's value and say so in Notes.

Apple publishes enforcement deadlines at
`https://developer.apple.com/news/upcoming-requirements/`. If the task
mentions a deadline or new requirement, check that page, then section 5 of
the reference file.
