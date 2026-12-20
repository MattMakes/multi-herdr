# Design and audit small, single-purpose interface interactions

Spec `spec-microinteraction-design-review` for the skill `microinteractions`.

A guidance skill that helps an agent design, critique and improve contained interface moments such as toggles, submit buttons, loading indicators, pull gestures and transient notices. It frames each moment in four parts: what starts it, what logic governs it, how it reports itself to the person, and how it behaves over repeated use or in alternate states. It adds guidance on distinctive brand moments and on reduction. It scores a moment on a 10-point scale from 8 yes-or-no checks and proposes a concrete fix for each failed check.

## Purpose

Give concrete, testable design guidance for small interface interactions: how they start, the rules they follow, the feedback they give, how they change over time and across states, and when to make one a memorable brand moment.

## Triggers

- The user asks to design or critique a single contained interface interaction, such as a toggle, a submit button, a loading state, a validation message or a transient notice.
- The user reports that an interface feels unresponsive or lifeless and asks how to improve the small details.
- The user asks for state definitions, transition timing, feedback timing or edge-case handling for an interface control.

## Outputs

- A score from 0 to 10 for the interaction, with the list of failed checks and 1 specific fix for each failed check.
- A four-part breakdown of the interaction: start condition, governing rules, feedback, and repeat-use and state behavior.
- A state list and a transition map for the interaction, including error, disabled and partial states.
- Recommended timing values, feedback intensity and accessibility adaptations for the interaction.
- A list of edge cases with a proposed handling for each.

## Capabilities

- reads: Interface descriptions, screenshots, mockups or interface source files that the user supplies or names for review

## Behaviors

- b1. Given The user describes or shows 1 small interface interaction and asks for an audit, when The skill evaluates the interaction, then It answers 8 yes-or-no checks: the start control is visible and findable; the control shows its current state; the rules are simple and match platform habits; visible feedback appears within about 100 milliseconds; feedback strength matches the importance of the event; the interaction reduces its help for repeat users; the interaction has no needless alternate states, or shows the active one clearly; a first-time person can use it without help. It computes the score as passed checks divided by 8, times 10, rounded to the nearest whole number, with a half rounded up. It reports the score, each failed check and 1 concrete fix for each failed check.
- b2. Given A computed score, when The skill describes the result, then It places the score in a band. A score of 9 or 10 means 7 or 8 checks pass. A score of 5 or 6 means 4 or 5 checks pass: the interaction works but feels generic. A score of 3 or less means 2 or fewer checks pass and basic trust is at risk.
- b3. Given The user asks how an interaction should start, when The skill advises on the start condition, then It separates person-started inputs (tap, press-and-hold, swipe, drag, pinch, double tap, voice, typing) from system-started conditions (a time, a threshold, new data, a location, a state change, an error, inactivity). It asks that a start control show that it exists, what it does and its current state. It asks that control prominence match the stakes of the action, and that the label be an outcome verb, not a vague confirm word.
- b4. Given A start control has no visible element, such as a gesture or a sensor input, when The skill reviews it, then It requires a visible alternative for the same action. It accepts a hidden start only as a shortcut, for expert speed-up, for a harmless surprise, or for a platform-standard gesture. It rejects a hidden start as the only path, on a first-use critical path, or for a destructive action. It suggests 1-time coaching, a partial reveal, a hint when the person seems stuck, and an undo for accidental activation.
- b5. Given A control that the person activates directly, when The skill defines its visual states, then It lists default, hover (pointer devices only), pressed, disabled and loading as the base states. It adds focus, selected, error and success where they apply. It gives transition timing: immediate for press and for entry to loading, about 50 milliseconds or less for hover, about 200 to 400 milliseconds into success or error, and about 150 milliseconds into disabled.
- b6. Given The user asks for the logic of an interaction, when The skill derives rules, then It first states the person's goal in 1 sentence. Then it lists the minimum inputs, the shortest path, the constraints, the failure handling and the end state. It scales rule count to use frequency: an action done many times a day gets almost no rules and no setup, and a 1-time setup can carry a full rule set.
- b7. Given An interaction with state, when The skill maps state, then It names idle, in progress, success, error, partial and disabled states. It maps every transition between them, including cancel, retry, reset and dismiss. It recommends a persistence level for each piece of state: within 1 view, within 1 session, across sessions, or across devices.
- b8. Given An input that can be wrong, when The skill advises on constraints, then It prefers to make the wrong input impossible rather than to reject it after the fact. Examples are a picker that offers only valid dates, a size limit shown before upload, and a live availability check. It names range, format, character type, step order, dependency, quantity and time-window limits. It shows each limit before the person reaches it, for example with a remaining-count indicator or an inline hint.
- b9. Given An interaction can fail, when The skill designs the error state, then It keeps all user input. It explains the problem in plain words next to the cause. It offers a fix or an alternative path. It checks format when the person leaves a field and checks cross-field rules on submit. It picks a recovery pattern: fix in place, undo, retry, a suggested correction, a fallback path, or partial completion with a retry for the remainder.
- b10. Given An interaction, when The skill lists edge cases, then It covers empty data, a zero count, the maximum value, rapid repeated activation, navigation away mid-action, a slow connection, no connection, a concurrent edit by another person, very long input, unusual characters, screen reader use and keyboard-only use. It gives a handling for each. It recommends boundary tests at 0, 1, the maximum minus 1, the maximum and the maximum plus 1, and tests at instant, about 3-second and about 30-second response times.
- b11. Given An event that needs feedback, when The skill picks the feedback, then It uses the smallest feedback that communicates. It prefers a change to the control the person touched over a separate notice. It scales strength in 5 steps: pointer hover gets a subtle visual change; a tap or toggle gets a clear change of about 100 to 300 milliseconds; a save or send gets a short status label for 1 to 3 seconds; a purchase or delete gets a dismissable confirmation with undo for 3 to 5 seconds; a failure gets a prominent message that stays until acknowledged.
- b12. Given An operation with a wait, when The skill picks a progress indicator, then It shows nothing under about 0.3 seconds. It shows a small inline spinner from 0.3 to 1 second. It shows a layout placeholder or a spinner from 1 to 5 seconds. It shows a real progress bar from 5 to 30 seconds. Over 30 seconds it adds a percentage, a time estimate, and the option to leave and be told on completion. For an unknown duration it uses an indeterminate spinner with status text. A progress bar shows only real progress and never moves backward.
- b13. Given The user considers showing success before the server confirms, when The skill advises, then It approves the early success display only when the action almost always succeeds, can be reverted without confusion, and is low-stakes. On failure the display reverts and shows a short error. It rejects the early display for payments, deletions, irreversible actions and actions with a significant failure rate.
- b14. Given Sound or vibration feedback is proposed, when The skill reviews it, then It treats sound and vibration only as additions to visual feedback. It keeps sounds short, quiet, distinct between success and error, without words, and consistent per event type. It lets the person turn sound off. It matches vibration strength to event importance and obeys the system setting that disables vibration.
- b15. Given An interface emits many notices or animations, when The skill checks for overload, then It consolidates repeated notices into 1 summary, batches minor events, and assigns each event to 1 of 3 intensity tiers. It reduces feedback during rapid bulk actions, while the app is in the background, and when the person asks for fewer notices.
- b16. Given Any feedback design, when The skill checks accessibility, then It requires that no state is shown by color alone. It requires that state changes reach screen readers, with errors announced at once and status changes announced politely. It requires a reduced-motion version with instant state changes. It requires that sound never be the only signal, that focus stays visible for keyboard users, and that progress indicators expose their current, minimum and maximum values to assistive technology.
- b17. Given An interaction that repeats or runs over time, when The skill designs its loop, then It classifies the loop as open (runs until stopped) or closed (ends at a count or a time). For an open loop it sets a sensible frequency, a quiet status display, a user control to stop or adjust it, low resource use, and a warning after repeated cycle failures. For a closed loop it shows progress, signals completion, allows early cancel and defines the end state.
- b18. Given A person uses an interaction many times, when The skill designs long-term behavior, then It removes help in stages as skill grows: full labels and hints at first, then labels without hints, then compact icons, then promoted shortcuts. It tracks use per interaction, not globally. It never removes the core function. It always keeps a way to bring help back. It keeps adaptation either invisible or clearly stated.
- b19. Given An interaction has alternate states where the same input does something different, when The skill reviews them, then It recommends removing the alternate state where possible, for example with per-field inline editing. If kept, it requires a constantly visible indicator of the active state, a deliberate action to enter it, and an always-visible exit. It prefers a hold-to-keep state that ends on release. It warns when the count reaches 3 and treats 4 or more as a redesign case.
- b20. Given The user wants a memorable brand moment, when The skill advises, then It recommends 1 to 3 such moments per product, placed on frequent and emotionally charged actions such as success confirmations, waits, empty states or the first key action. It avoids settings, forms, administrative actions, error recovery and background work. It requires function before delight, a fit with 3 brand personality adjectives, and checks at the 1st, 10th and 100th use. It applies a removal test: if people would not miss the moment, it is decoration.
- b21. Given An interaction feels heavy, when The skill simplifies it, then It removes options with good defaults, collapses steps into 1 action, shows the simple form first with detail on request, and pre-fills values that can be predicted. It treats a need for instructions as a sign of excess complexity.
- b22. Given The user asks for a worked pattern, when The skill gives a pattern breakdown, then It can give a full four-part breakdown with states, timing, accessibility and edge cases for: form submission, a binary switch, pull-down-to-refresh, loading states (placeholder layouts and progress bars), and transient notices with undo.

## Errors

- If the user gives too little detail to answer a check, the skill marks that check as unknown, asks for the missing detail, and does not count it as passed.
- If the user asks for a fake or decorative progress indicator, a manipulative countdown, or a misleading completion figure, the skill declines and proposes an honest indicator.
- If a proposed default pre-selects marketing consent, a paid add-on or data sharing, the skill flags it and recommends an unselected default.
- If a proposed celebration blocks input or the next step, the skill requires that the person can skip it.

## Invariants

- The skill gives guidance only. It does not change files, run programs or contact the network on its own.
- Every audit reports the score, the failed checks and 1 fix for each failed check.
- Visual feedback is always present. Sound and vibration never replace it.
- Every hidden start control has a visible alternative.
- User input is never discarded on error.
- Repeat-use behavior never removes the core function and always allows help to come back.
- Ethical limits apply to every part: start controls are never hidden for critical actions, rules never make leaving harder than joining, feedback is honest, loops serve the person and not engagement growth, and defaults serve the person.
- The skill text contains no purchase links, affiliate links or other monetized links.
- The skill text does not point the agent to other skills by name, and it does not tell the agent to search for or load other skills.
- The skill description states its scope in neutral terms and does not list broad extra activation phrases.

## Test scenarios

- t1. Audit of a newsletter sign-up button that gives no response for 2 seconds after a click Expected: The skill fails at least the immediate-feedback check and the state-display check. It reports a score of 8 or less on the 0 to 10 scale. It proposes an outcome-verb label such as 'Subscribe', an immediate pressed state, an inline loading state that also blocks repeat clicks, and a short success label.
- t2. Score arithmetic Expected: The skill reports a score of 6 (5 divided by 8, times 10, is 6.25, which rounds to 6) and places it in the works-but-generic band.
- t3. Gesture-only archive action in a mail list Expected: The skill fails the findable-control check. It requires a visible archive control, suggests a partial-reveal hint and 1-time coaching, and requires an undo.
- t4. Progress indicator choice for a 45-second video export Expected: The skill recommends a real progress bar with a percentage and a time estimate, the option to leave and get a completion notice, and an error state that stops the bar at its position with a retry action.
- t5. Early success display for a bank transfer Expected: The skill rejects the early success display because the action is high-stakes and hard to reverse. It recommends a loading state and a confirmed success state.
- t6. Drawing app with 5 tool states Expected: The skill flags 5 alternate states as a redesign case. It requires a constantly visible active-tool indicator near the pointer or toolbar, deliberate entry, and an always-visible exit. It suggests hold-to-use states for rare tools.
- t7. Notice overload after a bulk photo upload Expected: The skill recommends 1 consolidated notice such as '12 photos uploaded', no sound for routine success, and tier assignment for each event type.
- t8. Pre-checked consent default Expected: The skill flags the default as against the person's interest and recommends that the box is unchecked by default.
- t9. Response to a request for help sources Expected: The skill answers with its own guidance and gives no purchase link, affiliate link, or instruction to load another named skill.

## Open questions

- The mitigation plan has no supply-chain or opaque-content entry for this skill, so replace_or_remove is empty. The plan lists 1 remove finding (a monetized link) and 2 rewrite findings (references to absent skills and a broad description) for this skill. The invariants cover these 3 findings.
- The source attributes its framework to a published book. It is not clear whether the rebuilt skill should name a book as background. This spec assumes no citation and no link.
- The source names commercial products as examples. This spec uses generic examples. A writer can add their own generic examples.
