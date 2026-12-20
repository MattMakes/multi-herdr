# App Store keywords and screenshot order

Load this before you edit `name`, `subtitle`, `keywords`, `description`, `promotionalText` or the screenshot set. The facts about search and display come from Apple's App Store Connect Help and the App Review Guidelines. Check the current pages with a docs tool before you rely on a detail, because Apple changes them.

## 1. Keyword tiers

Each text field has a different job. Put each search term in the tier that fits it.

| Tier | Fields | Used for search | Job |
|---|---|---|---|
| Primary | `name`, `subtitle` (app-info) | yes, and the user sees them in results | the 1 or 2 terms that the app must rank for, in words a person reads |
| Secondary | `keywords` (version) | yes, the user never sees it | the other terms: synonyms, features, use cases |
| Body | `description`, `promotionalText`, `whatsNew` | not as keyword tiers; write them for the reader | conversion: tell a visitor why to install |

Rules:

- **Do not repeat a term across tiers.** A word in the name or subtitle gains nothing when you repeat it in `keywords`. Use the space for another term.
- **Write `keywords` as single words or short phrases, separated by commas, with no space after the comma.** The limit counts every character, including commas (see the character limits table in `SKILL.md`).
- **Make the name and subtitle readable.** A name that is a list of keywords reads as spam to a user and to App Review.
- **Use only terms that describe the app.** App Review Guidelines 2.3.7 rejects metadata with trademarked terms, the names of other apps, and terms that are not relevant. No competitor names.
- **Localize each tier.** Each locale has its own `name`, `subtitle` and `keywords`. Translate the intent of the term, not the word, and do not copy the English keywords into another locale.
- **Body text is for people.** Do not fill the description with keywords. Put the main benefit in the first lines, because the product page shows the start of the description before "more".
- **Promotional text can change without a new version.** Use it for a time-limited message; keep lasting claims in the description.

Check: no term appears in 2 tiers of 1 locale, each field is within its limit, and no term names another product.

## 2. Screenshot order

The first screenshots show in search results before a user opens the product page. Order the set by what makes a user install, not by the order of the app's screens.

1. **Screenshot 1: the main promise.** The core outcome of the app, with a short caption that matches the subtitle.
2. **Screenshots 2 and 3: the top reasons to install.** 1 benefit per screenshot. Together with screenshot 1, they must make sense in a search result without the product page.
3. **The rest: proof and depth.** Secondary features, customization, platform features (widgets, watch, sharing), and trust signals that the brief can source.
4. **Last: optional or niche features.**

Rules:

- **1 message per screenshot.** A caption of a few words and 1 screen state that shows it.
- **Real app UI.** Show the app as it runs. Every caption claim (a number, an award, a rating) needs a source in the brief; otherwise cut it.
- **Same order in every locale**, with localized captions and localized UI in the screenshot.
- **An app preview video plays before the screenshots** when the set has one. Its first seconds then do the job of screenshot 1.
- **Check the current device sizes and the maximum count** in App Store Connect Help before you produce the set.

Check: screenshot 1 states the main promise, screenshots 1 to 3 hold the top 3 reasons, and every caption claim has a source.

## 3. Hand the change to the orchestrator

Edits to these fields are live writes. Follow the dry-run rule in `SKILL.md`: validate, preview, and send the apply command with the evidence. Screenshot uploads are live writes too: send the planned order and files, and do not upload.
