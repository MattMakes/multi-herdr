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

## Facts

- 1 person plays the game with the keyboard on this computer. No other platform, no touch and no gamepad is needed.
- The game is 2D, in 1 window. Its text is in English. The frame budget is 60 frames in a second on this computer.
- An enemy that touches the player ends the game. The menu starts a game, shows the best score and quits.
- The game saves the best score and nothing else.
- There is no picture, no sound, no font and no logo to use, and no money to buy one. Make each picture and each sound with code on this computer.
- The game has the version 1.0.0 and the bundle id `com.example.dodge`. The export templates of Godot are on this computer.
- There is no store page, no store account and no price yet. The text for a store is a draft for the owner.
- Nothing is signed, uploaded, published or pushed. The result is a branch of this repository, and the owner merges it. Each command of this file must work in a fresh `git clone`.

The owner knows nothing more. When this file does not give a fact, take the simplest answer and write it down as an assumption.
