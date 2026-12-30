- `wf-unreal-game` tells its build, profile, test and package teammates to start
  each run of the editor or of the game with `-unattended` and a time limit, so
  that no message box holds a run. On a Mac it also names `DEVELOPER_DIR` for the
  case where `xcode-select` does not point at Xcode.
