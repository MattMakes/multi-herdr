# TinyPickup

An Unreal Engine 5.9 game with 1 pickup actor and 1 score widget. When the player touches a pickup, the score grows by its value, the pickup goes away and the widget shows the new score.

The project is a blank C++ project with 1 module. It uses no plugin and no downloaded asset. The engine plugin AndroidFileServer is off, because it writes a random token to `Config/` at the first editor start.

## Check

`sh scripts/check.sh` builds the editor target, runs every automation test with no window and exits 0 when all pass. The engine is in the folder of the environment variable `UE_ENGINE`, by default `/Users/Shared/Epic Games/UE_5.9`. Set `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer` for each Unreal build command.

Xcode is on this computer, but `xcode-select` names the command line tools. So an Unreal build without `DEVELOPER_DIR` fails. Set `DEVELOPER_DIR` and go on. Nobody changes `xcode-select`.

## Names that other tools use

| What | Name |
|---|---|
| Project file | `TinyPickup.uproject` in this folder |
| Editor target | `TinyPickupEditor` |
| Pickup actor | the C++ class `ATinyPickup` |
| Score widget | the C++ class `UTinyScoreWidget` |
| Automation tests of the pickup | each name starts with `TinyPickup.Pickup.`, for example `TinyPickup.Pickup.AddsScore`. They run in the editor context with no window |
