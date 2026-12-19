# Navigation and controls

## Navigation structure

- Top level: a tab bar at the bottom with 2-5 tabs, each labelled with 1
  word. Each tab remembers its own history. Tapping the selected tab again
  pops back to its root. With 6 or more destinations, the overflow goes
  into a More tab.
- Drill-down: a push stack. The back button carries the previous screen's
  title. In SwiftUI use `NavigationStack`, not the deprecated
  `NavigationView`.
- Self-contained tasks (compose, add, edit): a sheet. Title it with the task
  ("New Event"). The user closes it by swiping down or with a Cancel / Done
  button.
- Large titles shrink into the bar as the list scrolls.
- Hamburger drawers, top tab strips and floating action buttons come from
  other platforms. Say so, and suggest the tab bar, toolbar or navigation bar
  button instead. If the user insists, build what they asked for.

## iPad and wide layouts

Use `NavigationSplitView`.

- 2 columns: a sidebar plus a detail area. Keep the system column width. Set
  `navigationSplitViewColumnWidth` only when sidebar text truncates.
- 3 columns: sidebar, list, detail.
- At compact width the columns collapse into one push stack.
- Until something is selected, the detail column holds a placeholder
  ("Select a note").
- The selection stays the same across rotation and size changes.

```swift
struct NotesSplit: View {
    @State private var folder: Folder.ID?
    @State private var note: Note.ID?
    let store: NotesStore

    var body: some View {
        NavigationSplitView {
            List(store.folders, selection: $folder) { Text($0.name) }
        } content: {
            List(store.notes(in: folder), selection: $note) { Text($0.title) }
        } detail: {
            if let note, let item = store.note(note) {
                NoteDetail(note: item)
            } else {
                ContentUnavailableView("Select a note", systemImage: "note.text")
            }
        }
    }
}
```

## Search

| Role of search | Placement |
|----------------|-----------|
| Central to the app | Always shown in the navigation bar |
| Secondary | Below the bar, may hide while scrolling |
| Filtering one list | Inline, just above the list |

Field states: idle, focused (Cancel appears), typing (results refresh
instantly or after a brief debounce), and results. Suggestions can mix
recent searches, popular searches, completions and scopes.

## Buttons and actions

- Actions for the whole screen go in the navigation bar or a bottom toolbar.
- Primary button: filled with the accent color. Secondary: bordered or plain
  text. Destructive: red.
- Put frequent actions in the lower part of the screen, where the thumb
  reaches.

## Lists

A row has an optional image at the leading edge, 1-3 lines of text, and at
most 1 trailing item, chosen from: a chevron, a value with a chevron, a
checkmark, a toggle, or a text button.

## Pickers and menus

- Picker row: displays the selected value. Tapping opens a list where a
  checkmark marks the chosen item.
- Pull-down menu: for a short set of choices that need no further input and
  fit without scrolling.
- Context menu: appears after a long press. Divider lines group related actions.
  Destructive actions go at the bottom, in red.
- Action sheet: only as many actions as fit without scrolling, Cancel at the
  bottom.

## Confirm or undo

Show a confirmation if any of these is true:

- there is no way back,
- many items go at once,
- unsaved edits would be thrown away, or
- money changes hands (a purchase).

Prefer undo (a toast or shake-to-undo) when the result can be recovered and
the user wants speed. Example: swiping to delete 1 draft is recoverable, so
offer undo and skip the alert. Keep an alert for deleting many drafts or for
permanent removal.

No confirmation is needed to send a message. Signing out usually needs none.

Alert shape:

- Title: a question ("Delete 12 Drafts?").
- Message: 1 short line on the consequence.
- Buttons: specific verbs ("Delete", "Keep Editing"), never a lone "OK".
- Color the destructive choice red.

```swift
.confirmationDialog("Delete 12 Drafts?", isPresented: $askDelete, titleVisibility: .visible) {
    Button("Delete Drafts", role: .destructive) { deleteSelected() }
    Button("Cancel", role: .cancel, action: {})
} message: {
    Text("This erases the 12 selected drafts for good.")
}
```
