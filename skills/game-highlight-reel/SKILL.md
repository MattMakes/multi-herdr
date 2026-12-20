---
name: game-highlight-reel
description: "Use when a ticket or the operator asks for a highlight reel, trailer, sizzle reel, gameplay video, Steam store video or social clip of a Godot game. Symptoms: 'make a reel', 'record gameplay', 'capture the game with --write-movie', 'cut a trailer', 'the take has the wrong window size', 'the capture is frozen or black', 'the recording changed the save', 'the videos are not committed'. Holds the 3-cut formula (external, steam, steam-optimized), a capture script with a window lock, a save guard, a time limit and a PID file, an assembly script at -14 LUFS, and the contact sheet, length and loudness checks."
---

# Game highlight reel

One reel per game, in 3 cuts that share 1 title clip and 1 gameplay edit.
Record takes with Godot Movie Maker, edit them, assemble the cuts, check them,
commit the videos.

`<skill-dir>` means the directory where this SKILL.md sits. Run the scripts
from there. Do not copy them. Both print their usage with `--help`. They need
only `ffmpeg` and `ffprobe` on PATH, Python 3 and Godot 4. All were run on
Godot 4.7.2 (macOS); the Linux save path is not run.

## The 3 cuts

| Cut | File | Structure | Where it goes |
| --- | --- | --- | --- |
| external | `<slug>-reel-external.mp4` | intro about 5 s, title 3.9 s, gameplay 28 to 34 s, end card with call to action 7.0 s | YouTube, social, press |
| steam | `<slug>-reel-steam.mp4` | intro, title 3.9 s, gameplay, logo hold 3.0 s | store page |
| steam-optimized | `<slug>-reel-steam-optimized.mp4` | title 2.5 s, gameplay, logo hold 3.0 s | store page, first trailer slot |

The store cuts have no call to action: the wishlist button is below the
player. The first trailer opens on the game, not on a logo, because the store
plays it muted and viewers decide in the first seconds.

## Parts

Put these in `<project>/highlight-reel/src/`:

| Part | Content |
| --- | --- |
| `intro.mp4` | The studio intro. Do not edit it. |
| `title.mp4` | The real title screen with its music, at least 4.3 s. |
| `gameplay.mp4` | The edit, 28 to 34 s, with game music and effects. |
| `end-cta.mp4` or `.png` | End card for the external cut. A PNG is held. |
| `end-hold.mp4` or `.png` | Logo hold for the store cuts. A PNG is held. |
| `end_audio.wav` | Theme or sting, at least 7.0 s. |

If the studio has no intro or the game has no title screen, send `QUESTION:`.
Do not guess brand art. With no intro, `--only steam-optimized` still works.

## Workflow

1. **Choose 1 type of fun.** Read the design docs. Pick 1 of Sensation,
   Fantasy, Narrative, Challenge, Fellowship, Discovery, Expression,
   Submission. Check: `highlight-reel/BRIEF.md` names it and says why.
2. **Write the shot list** in `BRIEF.md`: a hook of 2 to 3 s (the strongest
   readable action), 4 to 7 beats of 3 to 6 s that grow in scale, then a peak.
   Check: each shot sells that 1 type of fun and shows the player act and the
   game answer. No menus, debug text, endings, late bosses or full upgrade trees.
3. **Prepare the state.** Drive the play with a scripted driver and a fixed
   seed, so a take repeats. Staging rules:
   `godot-visual-verification` (`references/fixed-seed-capture.md`) and
   `video-capture` (`references/app-engine-capture.md`).
   Check: 2 runs with 1 seed show the same play.
4. **Guard the save.** Never record over the player's save. `capture.sh` runs
   the game with a private `HOME`, so `user://` is empty and separate. To start
   from a seeded save, run 1 short take, put the save copy in the `user://`
   folder under that home, and pass the same `--home` again. If the game has
   its own save variable or argument, pass it after `--`. A game that writes to
   an absolute path escapes the guard: stop and send `QUESTION:`.
   The `user://` folder under that home, for a project with no custom user
   dir:
   - macOS: `<home>/Library/Application Support/Godot/app_userdata/<project name>`
   - Linux: `<home>/xdg/data/godot/app_userdata/<project name>`. `capture.sh`
     sets `XDG_DATA_HOME`, `XDG_CONFIG_HOME` and `XDG_CACHE_HOME` under the
     home, so a Linux game cannot reach the real `~/.local/share` either.
     A Linux capture needs a running X11 or Wayland display; the Linux path
     is not run yet, so read the `save data:` line and list that folder after
     the first take.
   Check: the checksum of the player's save is the same before and after.
5. **Import the project** (`godot-build-verify`, step 4).
   Check: `.godot/` exists and `override.cfg` does not.
6. **Dry run.** Check: exit 0, and the printed command is the one you want.

   ```sh
   bash "<skill-dir>/scripts/capture.sh" --project <project> \
     --out <scratch>/take1.avi --seconds 12 --dry-run -- <game args>
   ```

7. **Record 1 take.** Run the same command without `--dry-run`. Use a
   background shell when the take is long. Follow the Capture rules below
   (window lock, window size, frame size, time limit, stop, real window, AVI
   limit). On a non-zero exit, match the symptom in the Faults table, fix it
   and record again. Check: exit 0, and the `size` and `frames` lines are as
   requested.
8. **Look at the take** with a contact sheet. Check: no black, frozen or
   covered frames, and the audio is the game's audio.

   ```sh
   ffmpeg -v error -y -i take1.avi -vf "fps=2,scale=384:-1,tile=6x4" -frames:v 1 take1.png
   ```

9. **Edit the gameplay.** Cut on action, on the music beat where possible. It
   must read with the sound off. Add no captions. Pixel art: scale with
   `flags=neighbor`. Write the edit as a script, so a new take costs 1 command.
   Check: `ffprobe` gives 28 to 34 s.
10. **Plan the assembly.** Check: exit 0 and the expected lengths.

    ```sh
    python3 "<skill-dir>/scripts/assemble_reel.py" <project>/highlight-reel --slug <slug> --dry-run
    ```

11. **Assemble.** Run it again without `--dry-run` (add `--pixel-art` for pixel
    art). It takes 1 to 4 minutes. Check: exit 0 and `fails` is empty for each
    cut. It checks the size, the loudness (-14 LUFS, within 1 LU), the true
    peak (at most -1.0 dBTP) and equal audio and video lengths (within 0.1 s).
12. **Look at each `<slug>-reel-<cut>-contact.png`** and at 1 full-size frame
    from each beat. Check: the list in step 2 holds. For a film with a
    `timeline.json`, also use `video-qa`.
13. **Commit the videos.** An uncommitted reel is not done. If
    `.gitattributes` has an LFS rule, or the project uses LFS, run
    `git lfs track "highlight-reel/**/*.mp4"` and commit `.gitattributes`
    first. If it does not use LFS and a file is over the size limit of the
    host, send `QUESTION:`. Commit the 3 cuts, the contact sheets, `src/`, the
    edit script and `BRIEF.md`.
    Check: `git status --short highlight-reel` prints nothing, and
    `git lfs ls-files` lists the videos when the project uses LFS.
14. **Delete the raw takes** after the reel is approved. Takes are large.
    Check: the scratch folder is gone, and `BRIEF.md` says how to capture each
    clip again.

## Capture rules

- **1 window at a time.** macOS does not draw a covered window. `capture.sh`
  holds the lock `/tmp/game-reel-window.lock` for 1 take and releases it at
  exit. All workers on the machine use the same lock, and so does the capture
  script of `godot-visual-verification`. Never remove a lock another worker
  owns: read `pid` in it, then ask. After a hard kill, check that this PID is
  dead before you remove the lock.
- **Window size.** A window override in `project.godot` beats `--resolution`.
  `capture.sh` writes a temporary `override.cfg` (windowed, the size, always on
  top, no border) and removes it at exit. Never commit it. A title bar can make
  the window lower than you asked, so the border is off. A game that sets its
  own window size at start still wins: turn that off with a game argument.
- **Frame size.** With stretch mode `viewport`, Godot records the base
  viewport. Pass that as `--size`, then upscale in the edit.
- **Time limit.** `--quit-after` counts frames: seconds times fps. Do not use
  `timeout`: macOS does not have it. `--max-wall` stops a hung Godot.
- **Stop a take** with the PID of `capture.sh`, or the PID in `<take>.pid`.
  Never stop a process by a name or a pattern.
- **Real window.** Headless Godot draws nothing. In a sandbox that cannot open
  a window, report `BLOCKED:`.
- **AVI limit.** Keep a take short, and well under 4 GB.

## Faults

| Symptom | Fix |
| --- | --- |
| `override.cfg exists` | Find its owner. Move it away, then put it back. |
| Exit 3, lock busy | Read `pid` in the lock folder. Wait, or raise `--lock-wait`. |
| Exit 1, wrong size | See "Window size" and "Frame size". |
| Exit 1, `SCRIPT ERROR` | Read `<take>.avi.log`. Fix the driver. |
| Too few frames | The game called `quit()` early. Fix the driver. |
| Loudness fails | Raise or lower the source audio. Do not change the target. |

## Related skills

- `make-videos`: devblog episodes from git history. `video-produce`: films.
- `godot-release-and-store`: store assets and trailers beyond this reel.
