# Permissions and privacy

Covers every protected resource: camera, microphone, photo library, contacts,
location, HealthKit, push notifications and App Tracking Transparency.

## Timing

- Request access on the tap that opens the feature which needs it. A request
  during first launch is wrong.
- Hold the notification request until the person has already benefited from
  the app at least once.

## Pre-alert explainer (optional)

Ahead of the system alert, the app may show its own short screen. It says in
plain words how the app will use the data and the place it is stored. It carries 2
buttons with the same size and weight: "Continue" (which shows the system
alert) and "Not Now".

The screen exists so people can decide with full information. It is not a
tool to raise the grant rate. Do not write copy aimed at that.

## Ask for less

- Single photo or contact: use `PHPickerViewController` (or SwiftUI
  `PhotosPicker`) and `CNContactPickerViewController`. They need no
  permission.
- App only saves photos: request add-only access.
- Photo library: support limited selection.
- Location: ask for when-in-use (`NSLocationWhenInUseUsageDescription`)
  first. Ask for always-on (`NSLocationAlwaysAndWhenInUseUsageDescription`)
  only later, if a feature truly needs it.

## Usage text

Pattern: `<App name> uses <resource> to <action> so you can <benefit>.`

Example: "Leafwise uses the camera to photograph a leaf so you can learn
which plant it is."

Avoid vague phrases ("to improve your experience") and technical words.

## After a refusal

- Keep the feature usable another way:
  - camera refused: let the person pick an existing picture from the library,
  - location refused: let the person type an address,
  - notifications refused: show an in-app inbox,
  - contacts refused: let the person type the details.
- iOS shows its system alert only once. Later, the app can offer a short note
  on enabling access in Settings. That note has an "Open Settings" button
  (`UIApplication.openSettingsURLString`) and a "Not Now" button of equal
  weight.
- Do not re-ask on a timer or unprompted. Show the explainer once more only
  if the person opens that same feature again.
- Never punish a refusal. The app must work without tracking.
- If the user asks for repeated prompts or a hidden decline, decline that
  part and offer the neutral flow above.

## Example: camera for a plant app

1. The person taps "Identify". Only then check camera status.
2. Status `notDetermined`: optionally show the explainer ("Continue" /
   "Not Now"), then the system alert.
3. Status `denied`: offer "Choose from Library" through `PhotosPicker`,
   plus a "Turn On Camera in Settings" button and an equal "Not Now".

## Privacy screens

- An in-app settings list: one row per permission, showing whether it is on.
- A plain-language summary of collected data, with the reason for each item.
- Actions to download a copy of personal data and to remove the account.
- App Store privacy "nutrition" labels, split into: tracking data, data tied
  to the person's identity, and data not tied to them. Keep them short and
  true, and revise them whenever collection changes.

## Permission states to test

- [ ] Never asked (`notDetermined`)
- [ ] Granted
- [ ] Denied
- [ ] Restricted (parental controls or device management)
- [ ] Limited (photos)
- [ ] Provisional (notifications)

The Simulator can reset permissions between runs, so each state can be
tested from a clean start.
