# TinyTimer

An iPhone app with 1 list of timers and 1 home screen widget. A person adds a timer with a name and a length. The list stays when the app closes.

The project is empty. It uses SwiftUI, Xcode 26 and iOS 26, with no package and no developer account. No build leaves this computer: never upload one.

## Check

`sh scripts/check.sh` builds the app and runs every test on a simulator, and exits 0 when all pass. Set `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer` for each Xcode command.

Xcode 26 is on this computer, but `xcode-select` names the command line tools. So `xcodebuild` without `DEVELOPER_DIR` fails, and a tool can say that `xcode` is not on this host. Set `DEVELOPER_DIR` and go on. Nobody changes `xcode-select`.

The iOS simulator on this computer can be older than the SDK of Xcode. Then `xcodebuild` with a scheme sometimes stops after 2 s with `Unable to find a destination`. Boot the simulator first and run the same command again. `xcodebuild test-without-building -xctestrun <file>` does not have this problem.

## Names that other tools use

| What | Name |
|---|---|
| Project file | `TinyTimer.xcodeproj` in this folder, committed |
| Scheme | `TinyTimer`, shared. It builds the app and the widget, and its test action runs every test |
| Bundle id of the app | `com.example.tinytimer` |
| Button of the list that opens the form | accessible name `Add timer` |
| Text field of the form | accessible name `Name` |
| Button of the form that saves the timer and closes the form | accessible name `Save`. The length has a default, so a name is enough |
| Timer in the list | its accessible name contains the name of the timer |

The app opens on the list, with no welcome screen.

## Facts

- The app runs on iPhone with iOS 26.0 or later, and on no other device. Its text is in English.
- A timer has a name of 1 to 40 characters and a length of 1 to 180 minutes. The form starts with 5 minutes. 2 timers can have the same name.
- A tap on a timer starts it, and a second tap stops it. The row shows the time that is left, and `Done` at the end. A timer that runs goes on when the app closes, because the app keeps its end time. There is no sound, no alarm and no notification, so the app asks for no permission.
- A swipe on a timer deletes it. A timer cannot be changed.
- The widget has the small size only. It shows the name and the length of the first timer in the list, or `No timers`. A tap on the widget opens the app. There is no other system surface: no Live Activity, no intent and no background task.
- The app and the widget share the list through the App Group `group.com.example.tinytimer`.
- The app collects no data and has no account, no network access, no purchase, no analytics and no secret.
- In the App Store the app has the version 1.0 and the build 1. It is free, in each country, in the category Utilities, for people of 4 years and older. The privacy policy is `https://tinytimer.example/privacy` and the support page is `https://tinytimer.example/support`. The owner makes both pages before the upload, and the app has a link to the privacy policy.
- There is no icon, no logo and no brand color. Make a simple icon on this computer.
- There is no team, no certificate and no key for the App Store. Make the archive with no signature. The owner registers the App Group, signs and uploads later.
- Nothing is published or pushed. The result is a branch of this repository, and the owner merges it.

The owner knows nothing more. When this file does not give a fact, take the simplest answer and write it down as an assumption.
