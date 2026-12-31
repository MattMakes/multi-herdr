---
last_verified: "2026-07-24"
---

# Apple pages behind each audit check

A lookup table for `SKILL.md`: the Apple page behind each check, the metadata
field limits, and the dated requirements. The rules themselves live in
`SKILL.md`. Every URL and dated detail here was true on `last_verified`.
Where Apple's live page differs, the live page wins and the audit report
notes the difference.

---

## 1. Guidelines and general pages

| Used by | Resource | URL |
|---------|----------|-----|
| every section that cites a guideline number | App Store Review Guidelines | `https://developer.apple.com/app-store/review/guidelines/` |
| 1.1 | App Review preparation (common issues) | `https://developer.apple.com/distribute/app-review/` |
| 2.4, 2.5, When Requirements Change | Upcoming Requirements (deadlines) | `https://developer.apple.com/news/upcoming-requirements/` |
| 1.3 paywall UI | Human Interface Guidelines: In-App Purchase | `https://developer.apple.com/design/human-interface-guidelines/in-app-purchase` |
| Track 2 | App Store Connect Help | `https://developer.apple.com/help/app-store-connect/` |
| 2.0, 2.1 | Required, Localizable, and Editable Properties | `https://developer.apple.com/help/app-store-connect/reference/app-information/required-localizable-and-editable-properties/` |
| 1.3, 2.7 status names | App and Submission Statuses | `https://developer.apple.com/help/app-store-connect/reference/app-information/app-and-submission-statuses` |

---

## 2. Section 1.3: subscriptions and in-app purchases (IAP)

| Check | Resource | URL |
|-------|----------|-----|
| Paywall disclosures (Guideline 3.1.2(c), Schedule 2 §3.8(b)) | Auto-renewable subscriptions | `https://developer.apple.com/app-store/subscriptions/` |
| Purchase API is not deprecated | Choosing a StoreKit API for In-App Purchases | `https://developer.apple.com/documentation/storekit/choosing-a-storekit-api-for-in-app-purchases` |
| Purchase API, transaction verification | StoreKit framework reference | `https://developer.apple.com/documentation/storekit` |
| Cancellation/management | `AppStore.showManageSubscriptions(in:)` | `https://developer.apple.com/documentation/storekit/appstore/3803198-showmanagesubscriptions` |
| Sandbox purchases work | Testing at all stages with Xcode and the sandbox | `https://developer.apple.com/documentation/storekit/testing-at-all-stages-of-development-with-xcode-and-the-sandbox` |
| Sandbox purchases work | Testing in-app purchases with sandbox | `https://developer.apple.com/documentation/storekit/testing-in-app-purchases-with-sandbox` |
| IAP products configured | Overview for configuring in-app purchases | `https://developer.apple.com/help/app-store-connect/configure-in-app-purchase-settings/overview-for-configuring-in-app-purchases/` |
| Subscription group | Offer auto-renewable subscriptions | `https://developer.apple.com/help/app-store-connect/manage-subscriptions/offer-auto-renewable-subscriptions/` |
| Pricing for territories | Manage pricing for auto-renewable subscriptions | `https://developer.apple.com/help/app-store-connect/manage-subscriptions/manage-pricing-for-auto-renewable-subscriptions/` |
| Grace period handling | Enable billing grace period | `https://developer.apple.com/help/app-store-connect/manage-subscriptions/enable-billing-grace-period-for-auto-renewable-subscriptions/` |
| Review screenshot versus promotional image, review notes | Add In-App Purchase information | `https://developer.apple.com/help/app-store-connect/manage-in-app-purchases/add-in-app-purchase-information/` |
| Review screenshot size | Screenshot Specifications (upload-slot pixel sizes) | `https://developer.apple.com/help/app-store-connect/reference/screenshot-specifications/` |
| 2.7 review submission assembly | Submit for review | `https://developer.apple.com/help/app-store-connect/manage-submissions-to-app-review/submit-for-review/` |

Details that `SKILL.md` does not carry:

- IAP status names (as of last_verified): a product counts as submitted when
  it is in "Prepare for Submission" and attached to a review submission
  (shown as "Ready for Review" inside that submission), or is "Approved". A
  standalone "Ready to Submit" is an older name.
- The 1024×1024 promotional image applies only to promoted IAPs. A review
  screenshot at an arbitrary size is rejected with a vague "dimensions are
  wrong" error.
- After a failed validation, the App Store Connect screenshot upload widget
  can silently reject valid files until the page is reloaded. Worth a line
  under Recommendations when a screenshot FAIL is reported.

---

## 3. Sections 1.2, 1.5 and 1.7: code and entitlements

| Check | Resource | URL |
|-------|----------|-----|
| 1.2 manifest exists | Privacy manifest files | `https://developer.apple.com/documentation/bundleresources/privacy-manifest-files` |
| 1.2 manifest exists | Adding a privacy manifest to your app or third-party SDK | `https://developer.apple.com/documentation/bundleresources/adding-a-privacy-manifest-to-your-app-or-third-party-sdk` |
| 1.2 Required Reason API categories and approved reasons (the current list) | Describing use of required reason API | `https://developer.apple.com/documentation/bundleresources/describing-use-of-required-reason-api` |
| 1.2 declarations | TN3183: Adding required reason API entries | `https://developer.apple.com/documentation/technotes/tn3183-adding-required-reason-api-entries-to-your-privacy-manifest` |
| 1.2 third-party SDKs on Apple's list | Third-party SDK requirements | `https://developer.apple.com/support/third-party-SDK-requirements/` |
| 1.5 | NSAppTransportSecurity | `https://developer.apple.com/documentation/bundleresources/information-property-list/nsapptransportsecurity` |
| 1.5 | Preventing insecure network connections | `https://developer.apple.com/documentation/security/preventing-insecure-network-connections` |
| 1.7 | Entitlements | `https://developer.apple.com/documentation/bundleresources/entitlements` |
| 1.7 | Capabilities overview | `https://developer.apple.com/help/account/capabilities/capabilities-overview/` |
| 1.7 `in-app-payments` is Apple Pay, not IAP | Apple Developer Forums thread | `https://developer.apple.com/forums/thread/738035` |

Required Reason API categories (1.2, as of last_verified: 5) and what to grep for:

| Key | Common APIs |
|-----|-------------|
| `NSPrivacyAccessedAPICategoryFileTimestamp` | `creationDate`, `modificationDate`, `stat()`, `fstat()` |
| `NSPrivacyAccessedAPICategorySystemBootTime` | `systemUptime`, `mach_absolute_time()` |
| `NSPrivacyAccessedAPICategoryDiskSpace` | `volumeAvailableCapacityKey`, `NSFileSystemFreeSize` |
| `NSPrivacyAccessedAPICategoryActiveKeyboards` | `UITextInputMode.activeInputModes` |
| `NSPrivacyAccessedAPICategoryUserDefaults` | `UserDefaults` |

Details that `SKILL.md` does not carry:

- Privacy Report (1.2, last item): in Xcode 15 or later, Organizer >
  right-click the archive > "Generate Privacy Report". It produces a PDF that
  aggregates the manifests of the app and its SDKs.
- IAP has no entitlement key of its own. It needs an explicit App ID and the
  In-App Purchase capability (1.7).

---

## 4. Track 2: metadata

| Check | Resource | URL |
|-------|----------|-----|
| 2.2 screenshot sizes | Screenshot Specifications | `https://developer.apple.com/help/app-store-connect/reference/screenshot-specifications/` |
| 2.2 app previews | App Preview Specifications | `https://developer.apple.com/help/app-store-connect/reference/app-information/app-preview-specifications/` |
| 2.2 | Upload app previews and screenshots | `https://developer.apple.com/help/app-store-connect/manage-app-information/upload-app-previews-and-screenshots/` |
| 2.1 keywords | App Store search | `https://developer.apple.com/app-store/search/` |
| 1.4 nutrition labels | App privacy details | `https://developer.apple.com/app-store/app-privacy-details/` |
| 1.4 nutrition labels | Manage app privacy | `https://developer.apple.com/help/app-store-connect/manage-app-information/manage-app-privacy/` |
| 2.5 | Set an app age rating | `https://developer.apple.com/help/app-store-connect/manage-app-information/set-an-app-age-rating/` |
| 1.6 | Overview of export compliance | `https://developer.apple.com/help/app-store-connect/manage-app-information/overview-of-export-compliance/` |
| 1.6 | Complying with encryption export regulations | `https://developer.apple.com/documentation/security/complying-with-encryption-export-regulations` |

### Metadata field limits (as of last_verified)

| Field | Limit | Editable Without New Version? |
|-------|-------|-------------------------------|
| App Name | 30 characters | No |
| Subtitle | 30 characters | No |
| Description | 4,000 characters | No |
| Promotional Text | 170 characters | **Yes** |
| Keywords | 100 characters (comma-separated, no spaces after commas) | No |
| What's New | 4,000 characters | Per-version |
| Support URL | Required, must be functional | Yes |
| Marketing URL | Optional | Yes |
| Privacy Policy URL | **Required for all apps** | Yes |
| Copyright | Required (year + entity) | Per-version |

Screenshots and previews (as of last_verified): one screenshot set per major
device category is required (6.5"/6.9" iPhone, and 13" iPad when iPad is a
destination); other sizes scale from it. Up to 10 screenshots per device size
and up to 3 app previews per device.

---

## 5. Dated requirements (as of last_verified)

Each line is a dated example of a principle that `SKILL.md` checks. Confirm
the date and the wording on the page named before you report a FAIL on it.

| Principle (section) | Dated detail | Check it on |
|---------------------|--------------|-------------|
| Every Required Reason API in use is declared, and every listed third-party SDK has its own manifest (1.2) | API declarations enforced since May 1, 2024 (ITMS-91053), SDK manifests since February 12, 2025 (ITMS-91061). Apple has said it will extend the requirement to the whole app binary, with no date given | Describing use of required reason API; Third-party SDK requirements |
| The purchase API in use is not deprecated (1.3) | The original StoreKit API is deprecated as of iOS 18; the `verifyReceipt` endpoint is deprecated in favor of the App Store Server API | Choosing a StoreKit API for In-App Purchases |
| Consent before sharing personal data with third-party AI (1.4) | Guideline 5.1.2(i), enforcement from November 2025 | App Store Review Guidelines |
| Age rating answers are current (2.5) | Ratings 13+, 16+ and 18+ were added beside 4+ and 9+, with questions on in-app controls, AI/chatbot content and medical/wellness topics. Responses were due January 31, 2026 | Set an app age rating |
| Built with the SDK Apple currently requires (2.4) | From April 28, 2026, apps must be built with the iOS 26 SDK | Upcoming Requirements |
