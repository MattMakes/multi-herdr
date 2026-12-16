# Widgets, extensions and system integration

## Widgets

- Show content the user can take in at a glance, and keep it current.
- Refresh when something meaningful changes (a new departure time, a new
  score), not on a fast timer.
- No ads in widgets.
- Offer a small set of options, each with a sensible default.
- Show a placeholder (`.redacted(reason: .placeholder)`) while data loads.
- Tapping deep-links to the exact item, not just the app's first screen.

Home Screen sizes:

| Size | Holds |
|------|-------|
| Small | 1 tap target, only the key facts |
| Medium | 2-4 facts, a few tap targets |
| Large | a dashboard or grid of items |
| Extra large | iPad only |

Lock Screen sizes: circular, rectangular and inline. They render in
monochrome, so design without relying on color.

Example: next bus on the Lock Screen. Use the rectangular size (stop name,
line, minutes to arrival) or the inline size ("Bus 14 in 6 min"). Build the
timeline from the published schedule and reload it when the schedule or a
live delay changes, never every second. Tapping opens that stop's screen.
Show a redacted placeholder until the first data arrives.

## App Clips

- Stay under Apple's current size limit. The limit changes with the iOS
  version and the way the clip opens, so check it in the App Clip
  documentation.
- 1 task, which the user can finish inside the clip.
- Use Sign in with Apple and Apple Pay.
- Suggest the full app without blocking the task.

## Extensions

- Share extension: show a preview of what is being shared, and close without
  waiting for an upload. Hand long work to a background transfer.
- Action extension: edit the content in place, and always allow Cancel.

## Live Activities

- Update only when something actually changes.
- Design every Dynamic Island presentation (compact, minimal, expanded) and
  the Lock Screen view.
- Have a clear end. Run 8 hours at most.

## Siri and Shortcuts

- Siri: confirm significant actions, and make it easy to correct a mistake.
- Shortcuts (App Intents): expose common actions that need no UI. Name each
  one verb + object ("Log Water"). Give parameters sensible defaults. Return
  outputs that another shortcut can use.

## Handoff

Resume at the exact spot: same scroll position, same form contents. Do not
make the user sign in again. Provide a web page as fallback.

## Drag and drop

Show a clear drag preview, highlight targets that accept the drop, and use
standard data types.

## Universal links

- Publish an `apple-app-site-association` file on the web site to map paths
  to the app.
- Parse incoming URLs defensively. Open the matching screen.
- Show the content before asking the user to sign in.

## Spotlight

Index user content that is useful to find, and only that. Never index
sensitive data.

## Notifications and Focus

Time Sensitive notifications are only for urgent content the user opted in
to. Respect Focus modes.

## SharePlay

Keep everyone's state matched, list the people currently in the session, and
make leaving simple.
