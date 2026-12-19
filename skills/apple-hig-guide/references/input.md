# Text input and keyboards

## Keyboard and autofill

- Pick the keyboard that fits the data: `.emailAddress`, `.URL`,
  `.phonePad`, `.decimalPad`, `.numbersAndPunctuation`, `.webSearch`.
- Set `textContentType` so iOS can autofill: `.name`, `.fullStreetAddress`,
  `.telephoneNumber`, `.creditCardNumber`, `.username`, `.password`,
  `.newPassword`, `.oneTimeCode` (codes arriving by SMS).
- For email, username and verification-code fields: turn off
  auto-capitalization and autocorrection.
- Give each field a return key that names the next step with `submitLabel`.
  Choices: `.continue`, `.done`, `.go`, `.join`, `.next`, `.route`,
  `.search`, `.send`.
- On return, move focus to the following field. A toolbar above the
  keyboard can hold Previous and Next arrows plus a Done button.
- Keep the active field and the submit button above the keyboard. Animate
  any layout shift with the keyboard's own timing. In UIKit, read it from the
  keyboard notification (`keyboardAnimationDurationUserInfoKey`).

## Secure entry

- Use `SecureField` for secrets.
- Mark a sign-in password `.password` and a sign-up password `.newPassword`,
  so iCloud Keychain can fill or suggest a strong one.
- An optional eye button can toggle between `SecureField` and `TextField`.
- Samples use empty `@State` strings or placeholders. Never type a real
  password, token or key into an example.

## Hardware keyboard on iPad

- Command shortcuts: N (new), S (save), F (find), Z (undo), Shift-Z (redo),
  C / X / V (copy, cut, paste), comma (settings), W (close).
- Command-Delete removes the selection, after a confirmation.
- Escape cancels. Tab and Shift-Tab move between fields. Return submits
  where that makes sense.
- Declare shortcuts with `.keyboardShortcut` so they show in the list that
  appears when the user holds Command.

## Sample: sign-up form

```swift
struct SignUpForm: View {
    enum Field { case email, password, confirm }

    @State private var email: String = ""
    @State private var newPass: String = ""
    @State private var confirm: String = ""
    @FocusState private var focus: Field?

    var body: some SwiftUI.View {
        SwiftUI.Form {
            TextField(text: $email) { Text("Email address") }
                .keyboardType(UIKeyboardType.emailAddress)
                .textContentType(UITextContentType.username)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .submitLabel(.next)
                .focused($focus, equals: .email)
                .onSubmit { self.focus = Field.password }

            SecureField("Choose a password", text: $newPass)
                .textContentType(UITextContentType.newPassword)
                .submitLabel(.next)
                .focused($focus, equals: .password)
                .onSubmit { focus = .confirm }

            SecureField("Confirm Password", text: $confirm)
                .textContentType(.newPassword)
                .submitLabel(.done)
                .focused($focus, equals: .confirm)
                .onSubmit(createAccount)

            Button("Create Account", action: createAccount)
                .disabled(email.isEmpty || newPass.isEmpty || newPass != confirm)
        }
        .toolbar {
            ToolbarItemGroup(placement: ToolbarItemPlacement.keyboard) {
                Button(action: previous) { Text("Previous") }
                Button("Next", action: next)
                Spacer()
                Button("Done") { focus = nil }
            }
        }
    }

    private func previous() {
        switch focus {
        case .password: focus = .email
        case .confirm: focus = .password
        default: break
        }
    }

    private func next() {
        switch focus {
        case .email: focus = .password
        case .password: focus = .confirm
        default: focus = nil
        }
    }

    private func createAccount() {
        focus = nil
    }
}
```

The email field uses the `.username` content type because it is the account
identifier, which lets the keychain pair it with the new password.
