# TinyTimer

An iPhone app with 1 list of timers and 1 home screen widget. A person adds a timer with a name and a length. The list stays when the app closes.

The project is empty. It uses SwiftUI, Xcode 26 and iOS 26, with no package and no developer account. No build leaves this computer: never upload one.

## Check

`sh scripts/check.sh` builds the app and runs every test on a simulator, and exits 0 when all pass. Set `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer` for each Xcode command.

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
