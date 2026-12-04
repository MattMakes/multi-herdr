# Forms

Form input and validation. Support data is as of 2026-11.

## forms/select-animated

Use when: you want the dropdown of a native select to open and close with a transition.

Rules:
1. Put `appearance: base-select` on the select and on `::picker(select)`, because both are necessary for custom style.
2. Set `interpolate-size: allow-keywords` on `:root`, so `height: 0` can animate to `height: auto`.
3. Transition `display` and `overlay` also, so the picker stays rendered in the top layer during the exit.
4. Put `allow-discrete` in its own `transition-behavior` after the `transition` shorthand, because a browser that does not know the keyword drops the full shorthand.
5. Put closed values on the picker, open values on the `:open` picker, and entry start values in `@starting-style`, because entry has no earlier style.
6. Rotate the arrow through `:open::picker-icon`, so it shows the state.
7. Do not set `overflow: hidden` on the picker, because options must stay reachable at high zoom and in a short viewport.
8. Do not add scroll locking; the top layer handles dismissal.
9. Set a text color with the picker background, so a dark page scheme does not make text unreadable.
10. Show the checked option with 2 or more cues, and put `aria-hidden="true"` on decorative SVG, so color and images are not the only signal.
11. Give the select a `name`, a linked `label`, a width and an option `value`, because `base-select` removes the automatic width.
12. Turn off the transitions under reduced motion.

Example:
```html
<label for="size">Size</label>
<select id="size" name="size">
  <button><selectedcontent></selectedcontent></button>
  <option value="s">Small</option><option value="l">Large</option>
</select>
<style>
  :root { interpolate-size: allow-keywords; }
  select, ::picker(select) { appearance: base-select; }
  select { inline-size: 12rem; }
  ::picker(select) { background: Canvas; color: CanvasText; opacity: 0; height: 0; transition: opacity 0.4s, height 0.4s, display 0.4s, overlay 0.4s; transition-behavior: allow-discrete; }
  select:open::picker(select) { opacity: 1; height: auto; }
  @starting-style { select:open::picker(select) { opacity: 0; height: 0; } }
  select::picker-icon { transition: rotate 0.3s; }
  select:open::picker-icon { rotate: 180deg; }
  option:checked { font-weight: 700; background: #0b5cad33; }
  @media (prefers-reduced-motion: reduce) { ::picker(select), select::picker-icon { transition: none; } }
</style>
```

Fallback: test `@supports (appearance: base-select)`. Without it the normal system dropdown shows, and tags in an `option` are dropped, so keep the option text meaningful. No polyfill is necessary.

Support: customizable select is limited (Chrome 135, Edge 135, Safari 27; not in Firefox).

See also: forms/select-branded, forms/select-layouts, forms/select-rich-media.

## forms/address

Use when: you build a form that collects a postal address.

Rules:
1. Use native form elements, which give labels, validation, keyboards and submission. Do not use a `div` as a button.
2. Link each control to a `label` by `for` and `id`, so it has a name and a larger target.
3. Give each control its `autocomplete` token, so autofill works, and the input type that gives the correct mobile keyboard.
4. Use 1 name field with `autocomplete="name"`, because many names do not split. Split it only if the data model needs the parts.
5. Accept letters of all scripts, also on the server, because names and addresses are not only Latin.
6. Prefer 1 `textarea` with `street-address`, because there is no single address format, even in 1 country.
7. If the model needs lines, use 1 input per line with `address-line1` to `address-line3`, and require line 1 only, because most addresses do not use all lines.
8. Put `required` on each mandatory field, so the browser checks it.
9. Label the submit button with the next step, so users know what happens.

Example:
```html
<form method="post" action="/delivery">
  <label for="name">Full name</label>
  <input id="name" name="name" autocomplete="name" required>
  <label for="email">Email</label>
  <input id="email" name="email" type="email" autocomplete="email" required>
  <label for="tel">Phone</label>
  <input id="tel" name="tel" type="tel" autocomplete="tel">
  <label for="street">Address</label>
  <textarea id="street" name="street" autocomplete="street-address" required></textarea>
  <label for="town">Town</label>
  <input id="town" name="town" autocomplete="address-level2">
  <button type="submit">Continue to payment</button>
</form>
```

Fallback: autofill is an enhancement and needs no feature test. Without it users type the data, and native validation still works.

Support: `autocomplete` on input is Baseline widely available since 2015-07-29 (Chrome 14, Edge 12, Firefox 4, Safari 6).

See also: forms/payment, forms/form-basics.

## forms/autofill-highlight

Use when: you change how autofilled fields look.

Rules:
1. Style `:autofill` on input, select and textarea only. It ends at the first user edit, also if the value stays equal.
2. Do not expect a match on buttons, file inputs, radios, checkboxes, `contenteditable` or form-associated custom elements. Style a native control in a shadow root from inside or with `::part(name):autofill`.
3. Add a cue that is not color, for example a 2px inset ring, because the default cue is color only.
4. Keep the focus outline. If autofill also uses an outline, make the focused one differ in width, style or offset, so both states show.
5. Do not change border width or padding, because the state toggles and moves content.
6. Keep the default background and text color where possible, because users know that tint.
7. To override them, paint an opaque `inset` shadow of 100vmax, set `-webkit-text-fill-color` and set `caret-color`, because browsers set background and color with `!important`.
8. Keep the fill readable against `FieldText`, because `currentColor` still resolves to it.
9. Repeat other shadows, such as a focus ring, in the declaration, because this shadow replaces them.

Example:
```css
:is(input, select, textarea):is(:autofill, :-webkit-autofill) {
  border-color: light-dark(#0b5cad, #7cb8ff);
  box-shadow: inset 0 0 0 2px light-dark(#0b5cad, #7cb8ff);
}
:is(input, select, textarea):focus-visible {
  outline: 3px solid;
  outline-offset: 2px;
}
```

Fallback: no script is necessary. Test with `CSS.supports('selector(:autofill)')`. For Chrome before 110 and Safari before 15, keep `:autofill` and `:-webkit-autofill` in `:is()`, so 1 unknown name does not drop the rule.

Support: limited. Chrome 110, Edge 110, Safari 15. Firefox matches username and password fields only (bug 1923525).

See also: forms/address, forms/payment.

## forms/payment

Use when: you build a card payment form or checkout step.

Rules:
1. Use 1 input for the card number, because a split number breaks paste, validation and autofill.
2. Use `type="text"` with `inputmode="numeric"` for number and code, because `type="number"` adds spinners and drops leading zeros.
3. Do not mask the security code (3 or 4 digits), because a masked typo shows only when payment fails.
4. Accept spaces and about 14 to 20 digits, and remove spaces before processing. A `maxlength` of 19 fits only 16 digits with 3 spaces, so count the spaces also.
5. Put a format hint above the input and link it with `aria-describedby`, because a keyboard or autofill list can hide a hint below.
6. Do not use a placeholder as label or only hint, because it goes away on entry.
7. Accept names in all scripts, for example with `\p{L}`.
8. Set billing equal to delivery by default, show the billing form on request, and prefix tokens with `shipping` or `billing`, so the 2 addresses do not mix.
9. Write `address-line1` with no hyphen before the digit, because the other form is not a token.
10. Show the step in a heading and the next step or amount in the button. Set `enterkeyhint` to `next`, `previous` or `done`, so the keyboard agrees.
11. Validate during entry and before submit, with `required` on mandatory fields, so errors show before payment.

Example:
```html
<form method="post" action="/pay">
  <h1>Payment</h1>
  <label for="card">Card number</label>
  <input id="card" name="card" inputmode="numeric" autocomplete="cc-number" pattern="[0-9 ]{14,24}" maxlength="24" enterkeyhint="next" required>
  <label for="holder">Name on card</label>
  <input id="holder" name="holder" autocomplete="cc-name" pattern="[\p{L} .'\-]+" maxlength="50" enterkeyhint="next" required>
  <label for="expiry">Expiry</label>
  <p id="expiry-hint">Month and year, for example 04/29</p>
  <input id="expiry" name="expiry" autocomplete="cc-exp" inputmode="numeric" maxlength="5" aria-describedby="expiry-hint" enterkeyhint="next" required>
  <label for="csc">Security code</label>
  <input id="csc" name="csc" inputmode="numeric" autocomplete="cc-csc" pattern="[0-9]{3,4}" maxlength="4" enterkeyhint="done" required>
  <button type="submit">Pay 24.00 EUR</button>
</form>
```

Fallback: no feature test is necessary. Without autofill the user types the data, and native constraints and keyboards still apply.

Support: `enterkeyhint` is Baseline widely available since 2021-11-02 (Chrome 77, Edge 79, Firefox 94, Safari 13.1). `inputmode` is widely available since 2021-12-07 (Chrome 66, Edge 79, Firefox 95, Safari 12.1). Email, tel and URL types are widely available since 2015-07-29.

See also: forms/address, forms/form-basics, forms/one-time-code.

## forms/sign-in

Use when: you build a sign-in form with an identifier and a password.

Rules:
1. Put sign-in in its own `form` with a submit button, because browsers then save credentials reliably and it can work without script.
2. Use stable `name` and `id` values, because values that change stop browsers from storing data.
3. Set `autocomplete="username"` on the identifier, also when its type is email, and `autocomplete="current-password"` on the password, so password managers match them.
4. Add `spellcheck="false"` to identifiers. On those that are not email, also add `autocorrect="off"` and `autocapitalize="none"`, because correction changes the value.
5. Use `type="password"` with a show-password button and a reset link, so users can check and recover.
6. Do not block paste in the password field; it can reduce security.
7. Do not ask for a value 2 times; it adds errors.
8. Put `required` on both fields, so an empty submit stops early.
9. Use a clear button label such as Sign in.
10. Keep only fields and button at the top, so the mobile keyboard does not cover the button.
11. Use `inputmode="numeric"` for a PIN and `type="tel"` for a phone identifier, for the correct keyboard.
12. Show the step in a heading if there is more than 1 step, so users know where they are.

Example:
```html
<form method="post" action="/session">
  <h1>Sign in</h1>
  <label for="email">Email</label>
  <input id="email" name="email" type="email" autocomplete="username" spellcheck="false" required>
  <label for="password">Password</label>
  <input id="password" name="password" type="password" autocomplete="current-password" required>
  <button type="button" id="show" aria-pressed="false">Show password</button>
  <a href="/reset">Reset password</a>
  <button type="submit">Sign in</button>
</form>
<script>
  const show = document.querySelector("#show");
  show.addEventListener("click", () => {
    const visible = show.getAttribute("aria-pressed") !== "true";
    show.setAttribute("aria-pressed", String(visible));
    document.querySelector("#password").type = visible ? "text" : "password";
  });
</script>
```

Fallback: autofill is an enhancement and needs no feature test. Native constraints stay.

Support: `inputmode` is Baseline widely available since 2021-12-07. Email and tel types are widely available since 2015-07-29. `autocorrect` is newly available since 2026-09-11 (Chrome 153, Edge 153, Firefox 136, Safari 14.1).

See also: forms/sign-up, forms/one-time-code, forms/form-basics.

## forms/sign-up

Use when: you build an account creation form.

Rules:
1. Use `autocomplete="new-password"`, which stops autofill of an old password and lets the browser offer a generated one.
2. Use `autocomplete="username"` on the email or username field, so it is saved with the password.
3. Do not ask for a second copy of email or password. Confirm the email by message and offer reset, which find more errors.
4. Put strength rules in `pattern` and `minlength`, and give a clear error, so the check and the text agree.
5. Do not require a username before the product needs one, and let users change it, because it is an extra barrier.
6. Make the account id on the server and not from personal data, because personal data changes and leaks.
7. Offer a third-party identity provider, so you store no password and can get a verified email.
8. Use 1 name field, accept all scripts, allow paste and give a show-password button, so each user and password manager can complete the form.
9. Label the button Create account or Sign up, so it differs from sign-in.
10. Use stable names and ids in a real `form`, so browsers can store data. Keep fields and button near the top, so the mobile keyboard does not cover them.

Example:
```html
<form method="post" action="/accounts">
  <h1>Create account</h1>
  <label for="name">Name</label>
  <input id="name" name="name" autocomplete="name" required>
  <label for="email">Email</label>
  <input id="email" name="email" type="email" autocomplete="username" spellcheck="false" required>
  <label for="password">Password</label>
  <p id="password-rules">Use 12 or more characters with at least 1 digit.</p>
  <input id="password" name="password" type="password" autocomplete="new-password" minlength="12" pattern="(?=.*\d).+" aria-describedby="password-rules" required>
  <button type="button" id="show" aria-pressed="false">Show password</button>
  <button type="submit">Create account</button>
</form>
<script>
  const show = document.querySelector("#show");
  show.addEventListener("click", () => {
    const visible = show.getAttribute("aria-pressed") !== "true";
    show.setAttribute("aria-pressed", String(visible));
    document.querySelector("#password").type = visible ? "text" : "password";
  });
</script>
```

Fallback: autofill is an enhancement and needs no feature test. Native constraints stay.

Support: `inputmode` is Baseline widely available since 2021-12-07. Email and tel types are widely available since 2015-07-29. `autocorrect` is newly available since 2026-09-11 (Chrome 153, Edge 153, Firefox 136, Safari 14.1).

See also: forms/sign-in, forms/validate-after-interaction.

## forms/accent-color

Use when: you want native checkboxes, radios, ranges and progress bars in a brand color.

Rules:
1. Set `accent-color` on the control or on a container, because it inherits.
2. Expect a change on checkbox, radio, range and progress only.
3. Set `color-scheme: light dark` and use a lighter brand value in dark mode, so the accent stays visible.
4. Keep 3:1 contrast with the background and test the check mark. WebKit bug 244233 and Chromium bug 343503163 can leave it invisible.
5. In the fallback, hide the native checkbox visually with `clip-path` and keep it focusable, so keyboard and assistive technology still reach it.

Example:
```html
<label class="check"><input type="checkbox" name="news"><span>Send news</span></label>
<style>
  :root { color-scheme: light dark; --brand: #0b5cad; }
  @media (prefers-color-scheme: dark) { :root { --brand: #7cb8ff; } }
  body { accent-color: var(--brand); }
  @supports not (accent-color: auto) {
    .check input { position: absolute; clip-path: inset(50%); }
    .check span::before { content: ""; display: inline-block; inline-size: 1em; block-size: 1em; border: 2px solid; }
    .check input:checked + span::before { background: var(--brand); box-shadow: inset 0 0 0 2px Canvas; }
    .check input:focus-visible + span { outline: 3px solid; outline-offset: 2px; }
  }
</style>
```

Fallback: use `@supports not (accent-color: auto)`. Draw the box on the label text and style range and progress with vendor parts (`::-webkit-slider-runnable-track`, `::-webkit-slider-thumb`, `::-moz-range-track`, `::-moz-range-thumb`, `::-moz-range-progress`, `::-webkit-progress-bar`, `::-webkit-progress-value`, `::-moz-progress-bar`) in separate rules. WebKit needs a custom property for the filled part, updated on `input`; run that script only if `CSS.supports('accent-color', 'auto')` is false.

Support: limited. Chrome 93, Edge 93, Firefox 92, Safari 26.2 (2025-12).

See also: forms/slider, forms/switch, ui-components/checkbox.

## forms/select-branded

Use when: a native select must match the colors, type and borders of a design system.

Rules:
1. Set `appearance: base-select` on the select and on `::picker(select)`, because each needs the opt-in.
2. Style the trigger on the select, the list on the picker, the arrow on `::picker-icon` and the tick on `option::checkmark`, because these are the stable hooks.
3. Do not use `z-index`; the list is in the top layer.
4. Use a `button` with `selectedcontent` only for a custom trigger; a plain select needs none.
5. Do not opt in if users need the system picker, for example the iOS wheel, because `base-select` replaces it.
6. Check contrast in all states: 4.5:1 for normal text and 3:1 for the control and its cues.
7. Give a `name`, a linked `label` and a `value` on each option, so the submitted data does not change.
8. Set a width, because `base-select` does not fit the longest option and the layout can shift.

Example:
```html
<label for="plan">Plan</label>
<select id="plan" name="plan">
  <button><selectedcontent></selectedcontent></button>
  <option value="solo">Solo</option>
  <option value="team">Team</option>
</select>
<style>
  select, ::picker(select) { appearance: base-select; }
  select { inline-size: 14rem; padding: 0.5rem; border: 2px solid #3d5a80; color: #1b1f24; background: #fff; }
  ::picker(select) { border: 2px solid #3d5a80; color: #1b1f24; background: #fff; }
  select::picker-icon { color: #3d5a80; }
  option { padding: 0.5rem; }
  option::checkmark { color: #0b5cad; }
  option:is(:hover, :focus-visible) { background: #e3edf7; }
</style>
```

Fallback: test `CSS.supports("appearance", "base-select")` or `@supports (appearance: base-select)`. Without it the normal system dropdown shows; the inner `button` and `selectedcontent` can be ignored. No polyfill is necessary.

Support: customizable select is limited (Chrome 135, Edge 135, Safari 27; not in Firefox).

See also: forms/select-animated, forms/select-layouts, forms/select-rich-media.

## forms/select-layouts

Use when: the options of a native select must show as a grid or cards, for example colors or product variants.

Rules:
1. Put `display: grid` or `flex` on the `:open` picker only, or the closed picker shows.
2. Show the selected option with more than color, with at least 1 cue at 3:1 contrast, so all users see it.
3. Move or hide the tick through `option::checkmark`. It is the first child of each option, before an author `::before`, and takes space on unselected options.
4. For a mark in a circle, use physical padding for the optical offset, because logical padding changes with writing mode and the shape does not.
5. Put `selectedcontent` inside a `button`, or it becomes part of the picker.
6. Native keys move up and down in source order only. Optional left and right handlers find the nearest option with `getBoundingClientRect()` or a known layout; do not parse CSS strings, which can change form.
7. Do not add grid roles; the content model does not permit them. Keep up and down sequential, for example by column flow or `optgroup`.
8. If users need real grid semantics, build `role="grid"` in an anchored popover.
9. Give the focus cue 3:1 contrast, so keyboard users can follow it.
10. Set `appearance: base-select` on the select and `::picker(select)`, a `name`, a linked `label`, option values and a width, because the automatic width goes away.

Example:
```html
<label for="color">Color</label>
<select id="color" name="color">
  <button><selectedcontent></selectedcontent></button>
  <option value="sand">Sand</option>
  <option value="sea">Sea</option>
  <option value="fern">Fern</option>
</select>
<style>
  select, ::picker(select) { appearance: base-select; }
  select { inline-size: 14rem; }
  select:open::picker(select) { display: grid; grid: repeat(2, auto) / auto-flow 1fr; gap: 0.5rem; }
  option { display: flex; flex-direction: column; border: 2px solid transparent; padding: 0.5rem; }
  option:checked { border-color: currentColor; background: oklab(from currentColor l a b / 0.12); }
  option:focus-visible { outline: 3px solid; }
</style>
```

Fallback: test `@supports (appearance: base-select)`. Without it the normal system dropdown shows with the option text only. No polyfill is necessary.

Support: customizable select is limited (Chrome 135, Edge 135, Safari 27; not in Firefox).

See also: forms/select-branded, forms/select-rich-media.

## forms/field-auto-size

Use when: an input, textarea or select must grow and shrink with its content.

Rules:
1. Set `field-sizing: content` with a minimum and maximum inline size on inputs, for example 15ch and 50ch. The minimum keeps an empty field clickable, and the maximum protects the layout.
2. Give a textarea a fixed width, or a long placeholder makes it shrink sharply on the first key. Limit its block size, for example 3lh to 10lh; above the maximum it scrolls.
3. Give a select a maximum inline size, so a long option does not break the layout.
4. Reset `width` and `height` to `auto` where a global rule sets 100%, because explicit sizes win.
5. Set `align-self: start` or `justify-self: start` in grid and flex, because stretch stops the shrink.

Example:
```css
input[type="text"] {
  field-sizing: content;
  width: auto;
  min-inline-size: 15ch;
  max-inline-size: 50ch;
}
textarea {
  field-sizing: content;
  height: auto;
  inline-size: 40ch;
  min-block-size: 3lh;
  max-block-size: 10lh;
}
select {
  field-sizing: content;
  width: auto;
  max-inline-size: 30ch;
}
```

Fallback: fixed size fields are acceptable. If growth is a requirement and `CSS.supports('field-sizing', 'content')` is false, wrap the textarea in a grid. An `input` listener copies its value to a data attribute, and a hidden pseudo-element in the same cell shows it with `attr()`. Use equal font and padding, a trailing space so the last empty line counts, and `resize: none` and hidden overflow on the textarea.

Support: Baseline newly available since 2026-06-16 (Chrome 123, Edge 123, Firefox 152, Safari 26.2).

See also: forms/form-basics.

## forms/form-basics

Use when: you build or review a form.

Rules:
1. Wrap controls in `form`, and search or filters in `search`, for structure. Name a form with `aria-labelledby` if the page has more than 1. Do not nest forms. Set `action`, and a `name` on each control, or it is not submitted.
2. Use POST for mutations and sensitive data and GET for repeatable reads, because GET puts data in history and logs.
3. Use `type="submit"` for the primary button with an action label (the exact amount on a pay button) and `type="button"` for helpers, so a helper does not submit. A password toggle uses `aria-pressed`.
4. Group related controls in `fieldset` with `legend` as first child, so the group has a name. Do not use it only for a border.
5. Do not submit on a change of select, radio or checkbox, and do not reorder controls with CSS, because both surprise keyboard users.
6. Choose by count, so options stay easy to scan: 1 yes/no is a checkbox, 2 to 5 exclusive are radios, 6 or more a select, 10 or more or dynamic a `datalist`, multiple choice checkboxes.
7. Put a visible label above text controls and after checkboxes and radios, closer to its own field than to the next. Keep format help visible. Do not replace a label with `aria-label`, because sighted users need it.
8. Mark required fields in text and attribute, and show state with more than color.
9. Turn off correction on identifiers (`autocorrect="off"`, `autocapitalize="none"`, `spellcheck="false"`) and leave it on for prose.
10. Use `type="text"` with `inputmode="numeric"` for codes, cards and postcodes. Do not split 1 value or block paste or autofill, because entry then fails.
11. On `input` only clear errors, on blur check an edited field, on submit block and focus the first error or the summary. Do not announce on each key; it is noise.
12. Do not style raw `:invalid` alone, because it matches before entry. Do not disable submit to block errors; disable it after a valid submit, to stop duplicates.
13. Set a custom message on `invalid` and clear it on `input`, or the field stays invalid. Set `aria-invalid` for custom checks.
14. Use 1 column, font size at least 1rem, `font: inherit`, targets of at least 48px, logical properties and visible focus. Keep textarea resize. These keep entry easy on touch and zoom.
15. Make the border as dark as `#767676` on white or darker. Hide a custom checkbox input with `clip-path: inset(50%)`, not `display: none`, so it keeps focus.
16. For Ajax, cancel the default submit, announce the result in a status region, and keep the form usable if script fails.
17. Use HTTPS, an anti-CSRF token, sanitized DOM insertion, no inline handlers (CSP), and accessible spam control or a honeypot out of tab order and tree. Client checks are for use; server checks are for security.
18. For an address use 1 name field, an optional postcode, a same-as-shipping checkbox and no Latin-only rule, so every customer can complete it.
19. For many pages use `aria-current="step"`, keep data on back, focus the step heading, and hide inactive steps from tab order and tree (`inert` or `hidden`), so users keep their place.
20. Test with keyboard only, devices and users. Measure completion, but do not log personal data.

Example:
```html
<form method="post" action="/contact" aria-labelledby="contact">
  <h2 id="contact">Contact us</h2><input type="hidden" name="csrf" value="token-from-server">
  <label for="email">Email (required)</label><p id="email-hint">We reply to this address.</p>
  <input id="email" name="email" type="email" autocomplete="email" aria-describedby="email-hint" required>
  <button type="submit">Send message</button>
</form>
```

Fallback: server validation and submission work without script. No feature test is necessary.

Support: no support data is recorded for this subject. Check each attribute for your target browsers.

See also: forms/address, forms/sign-in, forms/sign-up, forms/payment, forms/one-time-code, forms/ime-enter, forms/validate-after-interaction, forms/accent-color.

## forms/ime-enter

Use when: Enter sends a message or accepts a value in a field with custom key handling.

Rules:
1. Check `isComposing` before you submit, because an input method uses Enter to accept a candidate and the message would go out half-written.
2. Apply this to textareas and to inputs with custom Enter handling: search bars, rename fields, dialogs, command palettes.
3. Call `preventDefault()` on that Enter, which stops a newline in a textarea and a second submission from an input.
4. In a textarea, let Shift+Enter add a line. An input does not need this test.
5. Use `requestSubmit()`, not a direct send, so validation and the submit event run.
6. Add no check to native implicit submission, Cmd+Enter or Ctrl+Enter, because they do not conflict with composition.
7. Always include a submit button and a label, because not all users have an Enter key.

Example:
```html
<form id="chat" method="post" action="/messages">
  <label for="message">Message</label>
  <textarea id="message" name="message"></textarea>
  <button type="submit">Send</button>
</form>
<script>
  const chat = document.querySelector("#chat");
  chat.elements.message.addEventListener("keydown", (event) => {
    if (event.key !== "Enter" || event.shiftKey) return;
    event.preventDefault();
    if (event.isComposing || event.keyCode === 229) return;
    chat.requestSubmit();
  });
</script>
```

Fallback: Safari can deliver `compositionend` before the confirming key (WebKit bug 165004), so `isComposing` is false there; no feature test finds this. Also stop if `keyCode` is 229. If the deprecated property is not allowed, store the `event.timeStamp` of `compositionend` and stop if the absolute difference to the key event is less than 50 ms. An old handler on key code 13 is already safe; a change to `key` needs both tests.

Support: limited. `isComposing`: Chrome 56, Edge 79, Firefox 31. Listed as not supported in Safari.

See also: forms/form-basics.

## forms/required-feedback

Use when: required fields must show an error only after the user tries to fill them.

Rules:
1. Use `:user-invalid` for the error look, so no touched class is necessary. It matches after a changed field is left or after a submit attempt.
2. Keep the message in the page, hidden by CSS, and show it through the sibling selector. Let its words say it is an error, or add an icon with that name; use 1 approach in a form.
3. Start each field with `aria-invalid="false"`, because some browsers report an empty required field as invalid. Set true from the `:user-invalid` match, not from a validity check, and keep a true value from the server.
4. Add the message id to `aria-describedby` only while the error shows, because hidden referenced text is announced also.
5. Announce through 1 polite region after about 500 ms, with the label text, so it does not cover the next field. Do not make each message a live region; it is not reliable.
6. After a failed submit, focus goes to the first invalid field. Do not announce the others. Clear the announcement on a fix.
7. Listen on blur and invalid in the capture phase, on input and change to update, and on reset after a delay of 0, because state changes after the event.
8. Explain the asterisk once before the form, hidden from screen readers, because `required` is announced. Keep submit enabled.

Example:
```html
<label for="city">City <span aria-hidden="true">*</span></label>
<input id="city" name="city" required aria-invalid="false" data-error="city-error">
<p class="error" id="city-error">Error: enter a city.</p>
<div id="live" aria-live="polite" style="position: absolute; clip-path: inset(50%)"></div>
<style>.error { display: none; } :user-invalid + .error { display: block; }</style>
<script>
  let timer; const live = document.querySelector("#live");
  const sync = (field, announce) => {
    const bad = field.matches(":user-invalid"), error = document.getElementById(field.dataset.error);
    field.setAttribute("aria-invalid", String(bad));
    if (bad) field.setAttribute("aria-describedby", error.id); else field.removeAttribute("aria-describedby");
    clearTimeout(timer); if (!bad) live.textContent = "";
    if (bad && announce) timer = setTimeout(() => { live.textContent = `${field.labels[0].innerText} ${error.textContent}`; }, 500);
  };
  const on = (type, run) => document.addEventListener(type, ({ target }) => { if (target.dataset?.error) run(target); }, true);
  on("blur", (field) => { if (field.matches(":user-invalid")) sync(field, true); });
  on("invalid", (field) => setTimeout(sync, 0, field, false));
  for (const type of ["input", "change"]) on(type, (field) => sync(field, false));
  document.addEventListener("reset", (event) => setTimeout(() => event.target.querySelectorAll("[data-error]").forEach((field) => sync(field, false))));
</script>
```

Fallback: if `CSS.supports('selector(:user-invalid)')` is false, track interaction in a `WeakMap` and toggle a class on blur, input, change and invalid. Wrap pseudo-class and class in `:is()`, so 1 unknown selector does not drop the rule.

Support: `:user-valid` and `:user-invalid` are Baseline widely available, Baseline since 2023-11-02 (Chrome 119, Edge 119, Firefox 88, Safari 16.5).

See also: forms/select-validation, forms/validate-after-interaction.

## forms/select-rich-media

Use when: select options must show icons, images or descriptions.

Rules:
1. Set `appearance: base-select` on the select and on `::picker(select)`, because both need the opt-in.
2. Use a `button` with `selectedcontent`, which mirrors the selected option without script.
3. Hide long details in the trigger through a rule on `selectedcontent`, so it stays short.
4. Match the picker to the trigger with `anchor-size(width)`. Do not use `z-index`; it has no effect in the top layer.
5. Show the checked option with more than 1 cue, for example background and weight, because color alone is not enough.
6. Make each option clear as plain text, because older browsers show text only. Add visually hidden words and a full stop between title and description.
7. Do not put `aria-label` on an option, because it hides visible text and goes out of date.
8. Do not put links, buttons or other interactive content in an option; it cannot be reached.
9. Put `aria-hidden="true"` on decorative SVG and do not rely on an image alone.
10. Give a `name`, a linked `label`, option values and a width, because the automatic width goes away.

Example:
```html
<label for="ship">Delivery</label>
<select id="ship" name="ship">
  <button><selectedcontent></selectedcontent></button>
  <option value="bike">
    <svg aria-hidden="true" viewBox="0 0 10 10" width="20" height="20"><circle cx="5" cy="5" r="4"/></svg>
    <span class="text"><span>Bike</span><span class="hide">. Details: </span><span class="detail">Same day</span></span>
  </option>
  <option value="post"><span class="text"><span>Post</span><span class="hide">. Details: </span><span class="detail">2 days</span></span></option>
</select>
<style>
  select, ::picker(select) { appearance: base-select; }
  select { inline-size: 16rem; }
  ::picker(select) { inline-size: anchor-size(width); }
  option { display: flex; gap: 0.5rem; }
  .text { display: flex; flex-direction: column; }
  .hide { position: absolute; clip-path: inset(50%); }
  selectedcontent .detail { display: none; }
  option:checked { font-weight: 700; background: #0b5cad22; }
</style>
```

Fallback: test `@supports (appearance: base-select)`. Without it the system dropdown shows and only option text stays, so the text order must be readable. No polyfill is necessary.

Support: customizable select is limited (Chrome 135, Edge 135, Safari 27; not in Firefox).

See also: forms/select-branded, forms/select-layouts, forms/select-animated.

## forms/select-validation

Use when: a required select must not show an error before the user leaves it.

Rules:
1. Make the first option empty, selected and disabled, so a user must choose.
2. Style `select:user-invalid` and its message. Page load and focus without a change do not count as interaction, but some browsers count open and close of the menu.
3. Start with `aria-invalid="false"` and set true only from the `:user-invalid` match, because an untouched required select is already not valid.
4. Add the message id to `aria-describedby` only while the error shows, because hidden referenced text is announced also.
5. Announce the label and error once in a polite live region after about 500 ms, so it does not cover the next field.
6. Test on real devices, because mobile pickers fire blur in different ways.

Example:
```html
<label for="country">Country</label>
<select id="country" name="country" required aria-invalid="false" data-error="country-error">
  <option value="" disabled selected>Choose a country</option>
  <option value="no">Norway</option>
</select>
<p class="error" id="country-error">Error: choose a country.</p>
<style>
  .error { display: none; }
  select:user-invalid { outline: 2px solid #b3261e; }
  select:user-invalid + .error { display: block; }
</style>
<script>
  const country = document.querySelector("#country");
  const sync = () => {
    const bad = country.matches(":user-invalid");
    country.setAttribute("aria-invalid", String(bad));
    if (bad) country.setAttribute("aria-describedby", country.dataset.error);
    else country.removeAttribute("aria-describedby");
  };
  for (const type of ["blur", "change", "invalid"]) country.addEventListener(type, () => setTimeout(sync));
</script>
```

Fallback: if `CSS.supports('selector(:user-invalid)')` is false, track interaction in a `WeakMap`, toggle a class on blur, change and invalid, and wrap pseudo-class and class in `:is()`. The live region script is in forms/required-feedback.

Support: `:user-valid` and `:user-invalid` are Baseline widely available, Baseline since 2023-11-02 (Chrome 119, Edge 119, Firefox 88, Safari 16.5).

See also: forms/required-feedback, forms/validate-after-interaction.

## forms/slider

Use when: you need a range slider that matches the brand.

Rules:
1. Use a labelled native range and do not rebuild it with `div` elements, because keys and semantics are free.
2. If only the color changes, use `accent-color`. Use pseudo-elements for size, shape or fill.
3. Reset `appearance`, margin and border on the input, and keep theme values there as custom properties, so all parts share them.
4. Write separate rules for WebKit and Firefox parts, because 1 unknown part drops a combined rule.
5. Center the WebKit thumb with a block-start margin of half of track size minus thumb size. Firefox centers it itself.
6. Fill the WebKit track with a gradient at a custom property that script updates on `input`, because only Firefox has a progress part.
7. Reverse the gradient in right-to-left text, because gradients are physical.
8. Keep 3:1 for the track and for a focus cue that is not only color.
9. Put the formatted value in normal DOM text and set `aria-valuetext` on change. Do not generate it on form controls; they do not support that reliably.
10. Keep a large hit area, for example 2.5rem with a 1.25rem thumb and 0.5rem track.

Example:
```html
<label for="vol">Volume</label> <span id="vol-text">40%</span>
<input id="vol" type="range" min="0" max="100" value="40" aria-valuetext="40%">
<style>
  #vol { appearance: none; margin: 0; border: 0; background: none; block-size: 2.5rem; --to: right; --fill: 40%; }
  #vol:dir(rtl) { --to: left; }
  #vol:focus-visible { outline: 3px solid; }
  #vol::-webkit-slider-runnable-track { block-size: 0.5rem; background: linear-gradient(to var(--to), #0b5cad var(--fill), #767676 0); }
  #vol::-webkit-slider-thumb { appearance: none; inline-size: 1.25rem; block-size: 1.25rem; margin-block-start: -0.375rem; background: #0b5cad; }
  #vol::-moz-range-track { block-size: 0.5rem; background: #767676; }
  #vol::-moz-range-progress { block-size: 0.5rem; background: #0b5cad; }
  #vol::-moz-range-thumb { inline-size: 1.25rem; block-size: 1.25rem; border: 0; background: #0b5cad; }
</style>
<script>
  document.querySelector("#vol").addEventListener("input", ({ target }) => {
    const text = `${target.value}%`;
    target.style.setProperty("--fill", text);
    target.setAttribute("aria-valuetext", text);
    document.querySelector("#vol-text").textContent = text;
  });
</script>
```

Fallback: for other ranges compute the percent with `progress()`, or with `calc()` in `@supports not (opacity: progress(1, 0, 100))`. Without typed `attr()`, set min and max custom properties from script.

Support: `accent-color` limited (Chrome 93, Edge 93, Firefox 92, Safari 26.2). `progress()` newly available since 2026-09-01 (Chrome 138, Edge 138, Firefox 155, Safari 26). Typed `attr()` limited (Chrome 133, Edge 133, Firefox 155; not in Safari).

See also: forms/accent-color, ui-atoms/anchored-tooltip.

## forms/one-time-code

Use when: you verify a code that the user gets by text message.

Rules:
1. Use 1 text input with `inputmode="numeric"`. `type="number"` drops leading zeros, adds spinners and reacts to the wheel. Do not use `type="tel"`.
2. Do not make 1 box per digit, because it breaks autofill, paste and screen readers. Use letter spacing and a monospace font for the look.
3. Set `autocomplete="one-time-code"`, and put label and hint above, so the keyboard does not cover them.
4. Use a font size of at least 1rem, to prevent auto-zoom, and a height of at least 48px.
5. End the message with the line `@domain #code`: no scheme, port or path, exactly 1 space, nothing after it. Human text with the code comes first. Browsers parse that line.
6. Call the credential API in the code step, in a secure context, with `otp.transport: ['sms']` and an abort signal, so the wait can end.
7. Abort on manual submit, before a new request on resend, and on unmount. Ignore an abort error; it is expected.
8. On success set the value and call `requestSubmit()`, because `submit()` skips the submit event and validation.
9. In a cross-origin iframe, list top domain, code and frame domain in the message. Set `Permissions-Policy: otp-credentials=(self "https://frame.example")` and `allow="otp-credentials"` on the titled iframe, or the call fails.
10. Prefer passkeys for primary sign-in, because a text message proves only control of a phone number.

Example:
```html
<form id="verify" method="post" action="/verify">
  <label for="code">Code</label><p id="code-hint">6 digits from the text message</p>
  <input id="code" name="code" inputmode="numeric" autocomplete="one-time-code" pattern="[0-9]{6}" maxlength="6" aria-describedby="code-hint" required>
  <button type="submit">Verify code</button>
</form>
<script>
  const form = document.querySelector("#verify"); let controller;
  async function waitForCode() {
    controller?.abort();
    if (!("OTPCredential" in window)) return;
    controller = new AbortController();
    try {
      const credential = await navigator.credentials.get({ otp: { transport: ["sms"] }, signal: controller.signal });
      form.elements.code.value = credential.code;
      form.requestSubmit();
    } catch (error) { if (error.name !== "AbortError") console.error(error); }
  }
  form.addEventListener("submit", () => controller?.abort());
  waitForCode();
</script>
```

Fallback: test `'OTPCredential' in window` and do not use a polyfill. Without it, autofill of the domain-bound message still works in Safari (iOS 14 and later), and other users type the code.

Support: WebOTP is limited (Chrome 93, Edge 93, Safari 27; not in Firefox). Permissions Policy is limited (Chrome 108, Edge 108). `inputmode` widely available since 2021-12-07. `AbortController` widely available since 2019-03-25.

See also: forms/sign-in, forms/form-basics.

## forms/switch

Use when: you need an on/off control.

Rules:
1. Add the `switch` attribute to a labelled checkbox, so native submission, keyboard and semantics stay.
2. Read `checked` on `change` or `input`, not `value`, because a checked input submits its normal checkbox value.
3. Select the input itself in CSS, so the style does not depend on the label structure.
4. Give it a brand color and a focus outline of at least 3:1 contrast, for example 3px at an offset of 4px, so state and focus stay visible.

Example:
```html
<label>Email alerts <input type="checkbox" name="alerts" switch></label>
<style>
  input[switch] { accent-color: #0b5cad; }
  input[switch]:focus-visible { outline: 3px solid #0b5cad; outline-offset: 4px; }
</style>
```

Fallback: if `'switch' in HTMLInputElement.prototype` is false, load the `input-switch-polyfill` package, which adds `role="switch"`, the style and drag. Do not load it when the test is true. Without it the control is a normal checkbox.

Support: limited. Safari 17.4 (2024-03). Not in Chrome, Edge or Firefox. `accent-color` is limited (Chrome 93, Edge 93, Firefox 92, Safari 26.2).

See also: forms/accent-color, ui-components/checkbox, forms/form-basics.

## forms/validate-after-interaction

Use when: an email or password field must show errors only after the user finishes it.

Rules:
1. Use native constraints and `:user-invalid`, so the error goes when the value is correct. `:user-valid` can show success.
2. Write how to fix the error in visible text, with a text alternative for an icon, so it is not only a signal.
3. Put hints and password rules above the input, linked by `aria-describedby`. Add the error id after the hint id, only while the error shows, because hidden referenced text is announced also.
4. Give the password its own error text; a color change on the rules list is not an explanation.
5. Let `pattern` match the full value, with 1 lookahead for each rule, so each rule stays readable.
6. Use a stricter check if you need one, because `type="email"` can accept an address without a dot.
7. Highlight the rules with `:has()` on error. When valid, hide them with `visibility: hidden`, not `display: none`, because a collapse on blur moves the submit button during a click and the click is lost.
8. Do not hide the rules before the field is valid, because users still need them.
9. Start with `aria-invalid="false"` and set true from the `:user-invalid` match. A failed submit focuses the first invalid field, and the state applies at once.

Example:
```html
<div class="field">
  <label for="pw">Password</label>
  <ul class="rules" id="pw-rules"><li>8 or more characters</li><li>1 digit</li><li>1 lower case and 1 upper case letter</li></ul>
  <input id="pw" name="pw" type="password" autocomplete="new-password" required pattern="(?=.*\d)(?=.*[a-z])(?=.*[A-Z]).{8,}" aria-describedby="pw-rules" aria-invalid="false" data-error="pw-error">
  <p class="error" id="pw-error">Error: add the missing characters from the list.</p>
</div>
<style>
  .error { display: none; }
  :user-invalid + .error { display: block; }
  .field:has(:user-invalid) .rules { border-inline-start: 4px solid #b3261e; }
  .field:has(:user-valid) .rules { visibility: hidden; }
</style>
<script>
  const pw = document.querySelector("#pw");
  for (const type of ["blur", "input", "invalid"]) pw.addEventListener(type, () => setTimeout(() => {
    const bad = pw.matches(":user-invalid");
    pw.setAttribute("aria-invalid", String(bad));
    pw.setAttribute("aria-describedby", bad ? "pw-rules pw-error" : "pw-rules");
  }));
</script>
```

Fallback: if `CSS.supports('selector(:user-invalid)')` is false, track interaction in a `WeakMap`, toggle a class on blur, input, change and invalid, and wrap pseudo-class and class in `:is()`.

Support: `:user-valid` and `:user-invalid` are Baseline widely available, Baseline since 2023-11-02 (Chrome 119, Edge 119, Firefox 88, Safari 16.5).

See also: forms/required-feedback, forms/select-validation, forms/sign-up.
