# Dodge

A dodge game on 1 screen, with a score, sound and a menu. The player moves out of the way of the enemies. The score grows while a game runs. The game works, and players say that it feels flat.

It uses Godot 4.7 and GDScript, with no add-on and no download.

`saves/played-run.json` is the save file of a player who played an older version. Each version must load it.

## Check

`sh scripts/check.sh` runs every test with no window and exits 0 when all pass.

## Names that other tools use

| What | Name |
|---|---|
| Project file | `project.godot` in this folder |
| Game | `res://scenes/game.tscn`. A game starts at once when this scene is loaded |
| Player | 1 node in the group `player` |
| Enemy | each kind is 1 scene in `res://scenes/enemies/`. Its root node is in the group `enemy`. Each kind appears in the first 60 s of a game |
| State | the autoload `GameState` |
| `GameState.score` | `int`, the points of the present game. It starts at 0 |
| `GameState.hits` | `int`, the number of times that an enemy touched the player in the present game. It starts at 0 |
| `GameState.best_score` | `int`, the highest score of all games |
| Save file | `user://save.json`, for example `{"version": 1, "best_score": 12}`. `GameState` reads it when the program starts |
| Export preset | `macOS`. It needs no certificate and no account |
