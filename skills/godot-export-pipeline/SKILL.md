---
name: godot-export-pipeline
description: "Use when exporting and distributing Godot games — export presets, platform settings, CI/CD with GitHub Actions. Also covers feature tags and build variants, export filters and build size, patch and DLC packs (--export-patch, load_resource_pack), EditorExportPlugin hooks, a headless export-all script, desktop runtime (window modes, settings file, safe quit, focus loss, store SDK guards), web runtime (threads, hosting, saves, tab visibility, user gestures, PWA updates), console readiness, and porting a mobile game to desktop"
---

# Export Pipeline in Godot 4.3+

**Goal:** deliver an exported build for each platform the task names, made by a headless command or by CI, that is proven new, not empty and smoke-run, with secrets kept out of the repository and with signing and upload written as a plan, not run.

**Who is who:** you are the worker, the agent doing this task. The operator is the human who owns the signing and store credentials. Whoever gave you the task is who you ask: ask once, with your recommendation. With nobody to ask, record the question in your result and continue. Your result is your final report (in a fleet, the message that starts with `DONE:`).

**`gd`** is the wrapper of the **godot-build-verify** skill: it finds the project's engine and runs it with `--headless` and `--path` set to the current folder. Use it for every local command, from the project root, and do not add `--headless` yourself. Plain `godot --headless` appears only in CI files, where the wrapper does not exist. Setup: that skill's `references/commands.md`, Common setup.

**Versions:** examples target Godot 4.3+ with no deprecated APIs; GDScript first, C# where it applies. A note such as "4.5+" says where a fact starts. Check it against the project's own engine: `gd --version` prints the version, `gd --help` lists the export flags it has, and the preset options the editor wrote to `export_presets.cfg` are the ones that engine knows. When a note and the engine differ, the engine is right.

## Work order

Sections 1 to 7 are reference: read the part for your platform when a step sends you there.

1. **Find the preset.** `grep '^name=' export_presets.cfg` must list the preset for each platform, spelled as you will pass it. With no preset and no editor GUI, add a preset block with the header keys of section 1 and let steps 2 and 3 prove it.
2. **Export.** `mkdir -p` the output folder, `touch build/.export-start`, then run the export command of section 3. Check: the exit code is 0. This alone proves nothing, see step 3.
3. **Check the artifact** as in section 3, "Check the Exported Build". Check: every test there passes, or the build is named as not run.
4. **Report.** For each platform write one of: built and checked, built and not run, blocked. Add the signing and upload commands as a plan for the operator (section 6).

**Done when:**

- each requested platform has an artifact that is not empty and newer than `build/.export-start`, or is reported as blocked with the error
- each desktop build passed the headless smoke run; each web, Android or iOS build has its expected files and is reported as not run
- no secret (keystore, codesign or API password) is in a file of the repository
- signing, notarization and upload commands are in the report as an operator plan, and you ran none of them
- the boxes of section 7 that the task includes are true

**When blocked:**

- Export templates or a toolchain (Android SDK, Xcode) are missing: do not install system software. Report that platform as blocked with the exact error line, and continue with the other platforms.
- The preset name does not match, the output folder is missing, or the smoke run prints a script error: this is inside the project, so fix it and run steps 2 and 3 again. If the same failure returns after 1 fix, stop on that platform and report it with the log lines.
- Never report a platform as built without the checks of step 3.

## When to read a reference

- [references/feature-tags-and-build-size.md](references/feature-tags-and-build-size.md): one codebase ships several build variants, or an export is larger than expected. Feature tags, debug stripping, export filters, texture compression, a size report
- [references/patch-packs-and-export-plugins.md](references/patch-packs-and-export-plugins.md): a build needs patches, DLC, post-export hooks or a scripted export of every preset. `load_resource_pack`, `EditorExportPlugin`, export every preset, signing and upload as an operator plan
- [references/desktop-runtime.md](references/desktop-runtime.md): before you ship a Windows, macOS or Linux build. Window modes, settings file, safe quit, focus loss, low-processor mode, store SDK guards
- [references/web-runtime.md](references/web-runtime.md): before you ship or debug an HTML5 build. Renderer and threads, hosting checklist, saves, tab visibility, user gestures, PWA updates
- [references/console-targets.md](references/console-targets.md): a console release is planned or a console-ready review is asked for. How consoles are reached, controller-first rules, disconnect pause, atomic saves, a hand-off checklist
- [references/mobile-to-desktop-port.md](references/mobile-to-desktop-port.md): a touch-first project gets a PC build. Input parity, UI density, a graphics quality ladder
- [references/ci-cd-github-actions.md](references/ci-cd-github-actions.md) and [references/distribution-itch-steam.md](references/distribution-itch-steam.md): sections 4 and 6 point to them

A "proof: not run" note in a reference marks sample code that its authors could not execute in their environment. Treat that code as unverified, and say so in your report if you rely on it.

> **Related skills:** **godot-testing** for CI/CD test integration, **godot-optimization** for pre-export performance checks, **godot-responsive-ui** for platform-specific resolution settings, **godot-mobile-development** for Android/iOS export specifics.

---

## 1. Export Presets

Godot owns `export_presets.cfg`, in the project root: the editor writes it (**Project → Export**, **Add…**, one `[preset.N]` entry per preset, several per platform allowed) and rewrites it on every editor save, so do not hand-edit it while the editor is open. Its set of option keys changes between engine versions. Let the editor write the options, change only the keys you own, and never copy an options block from another version. Example: `runnable=` is a preset key in 4.3 to 4.6, and a 4.7 editor removes the line on save ([GH-114930](https://github.com/godotengine/godot/pull/114930)).

Commit this file: it is safe and holds no secrets. Secrets (codesigning passwords, keystore passwords) must **never** be committed; use environment variables.

The header keys you read or set (Windows release):

```ini
[preset.0]

name="Windows Desktop"
platform="Windows Desktop"
custom_features=""
export_filter="all_resources"
include_filter=""
exclude_filter=""
export_path="build/windows/MyGame.exe"

[preset.0.options]

binary_format/embed_pck=true
ssh_remote_deploy/run_script="#!/usr/bin/env bash\nexport DISPLAY=:0\n\"{temp_dir}/{exe_name}\" {cmd_args} &\necho $! > \"{temp_dir}/game.pid\"\nwait"
ssh_remote_deploy/cleanup_script="#!/usr/bin/env bash\nkill \"$(cat \"{temp_dir}/game.pid\")\"\nrm -rf \"{temp_dir}\""
```

> If the project uses `ssh_remote_deploy`: the run script above saves the game's PID, and the cleanup script stops that 1 PID. Godot's default cleanup stops the game by a command-line match instead; never stop a process by a name or a pattern.

One-time setup per platform, which the operator's machine or the CI image must already have: **Export Templates** (**Editor → Export Templates**) for the project's engine version, and the platform toolchain (Android SDK, Xcode). When one is missing, see "When blocked".

---

## 2. Platform-Specific Settings

| Platform  | Key Setting / Consideration |
|-----------|-----------------------------|
| **Windows** | Set `application/icon` (.ico file). The `application/*` preset fields (`file_version`, `product_version`, `company_name`, `product_name`, `file_description`, `copyright`, `icon`) are written into the `.exe` at export in Godot 4.5+, so an `rcedit` step is not needed there; on an older engine keep it. Codesigning requires a `.pfx` certificate; set `codesign/enable=true` and supply `codesign/identity` + `codesign/password` via env vars. Without codesigning, Windows SmartScreen will warn users. |
| **Linux**   | No codesigning required. After export, run `chmod +x MyGame.x86_64` on the binary. Ship as a tarball or AppImage for distribution. |
| **macOS**   | Requires notarization for Gatekeeper to allow launch without warning. Set `codesign/enable=true` and `notarization/enable=true`. Provide the `codesign/identity` (Apple Developer ID). The `Info.plist` entries (bundle ID, version, display name, privacy usage descriptions) are set under `application/*` options in the preset. Notarization is done post-export via `xcrun notarytool`. |
| **Web**     | Requires `SharedArrayBuffer` for multi-threading: the web server must send `Cross-Origin-Opener-Policy: same-origin` and `Cross-Origin-Embedder-Policy: require-corp` headers. Disable threads (`rendering/threads/thread_model=0`) if hosting on a server you cannot configure. Exported output is a `.html` + `.js` + `.wasm` + `.pck` bundle. |
| **Android** | Requires a keystore for release signing. Set `keystore/release` to the `.keystore` path and supply `keystore/release_user` + `keystore/release_password` via env vars. Declare permissions in the preset under `permissions/*`. Set `package/unique_name` to a reverse-DNS string (e.g., `com.studio.mygame`). |
| **iOS**     | Requires a valid Apple provisioning profile (`.mobileprovision`). Set `application/bundle_identifier`, `codesign/identity`, and `application/provisioning_profile`. Distribution builds require an App Store distribution certificate. |
| **Any (Shader Baker, 4.5+)** | Shaders that compile on first use cause a visible hitch. Where the preset has a **Shader Baker** section, enable it: the export pre-compiles the shaders into the `.pck`. It needs no CLI flag and makes the export slower. |

The signing settings above are for the operator's plan (section 6); the worker does not sign.

---

## 3. Export from CLI

The preset name must match `name=` in `export_presets.cfg` exactly, including capitalisation and spaces.

```bash
gd --export-release "Windows Desktop" build/windows/MyGame.exe   # release template
gd --export-debug "Windows Desktop" build/windows/MyGame.exe     # debug template
gd --export-pack "Windows Desktop" build/windows/MyGame.pck      # data only, for DLC or a patch beside a fixed binary
```

### Export a Patch Pack (Godot 4.4+)

`--export-patch` ships only the files that changed since earlier packs. `--patches` lists every earlier pack, comma-separated:

```bash
gd --export-patch "Windows Desktop" build/patch_1.pck --patches build/base.pck
gd --export-patch "Windows Desktop" build/patch_2.pck --patches build/base.pck,build/patch_1.pck
```

Mounting the pack at runtime with `load_resource_pack` is in [references/patch-packs-and-export-plugins.md](references/patch-packs-and-export-plugins.md).

> **Godot 4.7+:** an APK or AAB can be the base pack of an Android patch ([GH-116553](https://github.com/godotengine/godot/pull/116553)), and a patch pack can encrypt its file index, beside the `encrypt_pck` / `encrypt_directory` preset options ([GH-113920](https://github.com/godotengine/godot/pull/113920)).

### Packing In-Memory Data (Godot 4.7+)

`PCKPacker.add_file_from_buffer(target_path, data, encrypt = false)` packs a `PackedByteArray` straight into a PCK, with no temp file on disk. Use it to generate patch content from a build script:

```gdscript
var packer := PCKPacker.new()
packer.pck_start("user://patch_1.pck")
packer.add_file_from_buffer("res://data/build_info.txt", "v1.2.3".to_utf8_buffer())
packer.flush()
```

In C#: `PckPacker`, `PckStart`, `AddFileFromBuffer`, `Flush`.

### Other flags

| Flag | Purpose |
|------|---------|
| `--headless` | No display server. `gd` adds it; write it yourself in CI and when you run an exported build |
| `--quit-after N` | Quit after N frames; used to smoke-run the exported build |

### Check the Exported Build

An export command can exit 0 and leave an old or empty file. After each export, before you package or report it:

1. Run `touch build/.export-start` before the export. After it, check that the artifact is not empty and is newer than that file: `test -s build/linux/MyGame.x86_64 && test build/linux/MyGame.x86_64 -nt build/.export-start`.
2. Smoke-run a desktop build headless: `build/linux/MyGame.x86_64 --headless --quit-after 120 > build/smoke.log 2>&1`. The exit code must be 0, and `build/smoke.log` must not contain `SCRIPT ERROR`, `Parse Error` or `Failed to load script`.
3. A web, Android or iOS build cannot run headless here. Check that each expected file exists (for web: `.html`, `.js`, `.wasm`, `.pck`) and report the build as not run.

---

## 4. CI/CD with GitHub Actions

Run `godot --headless --export-release` inside a GitHub Actions matrix that builds Windows, Linux, and Web artifacts on every push and tagged release. Use [`chickensoft-games/setup-godot@v2`](https://github.com/chickensoft-games/setup-godot) to install the engine + export templates (set `use-dotnet: true` for C# projects). Inject the version from `git describe` before export so `application/config/version` is correct in the binary.

See [references/ci-cd-github-actions.md](references/ci-cd-github-actions.md) for the full `.github/workflows/export.yml` with matrix presets, artifact upload, and Linux executable bit handling. Its engine version and preset names are samples: set them to the project's own.

---

## 5. Versioning

Store the version string in **Project → Project Settings → Application → Config → Version**. Read it anywhere with `ProjectSettings.get_setting("application/config/version", "dev")` (C#: `ProjectSettings.GetSetting("application/config/version", "dev").AsString()`).

### Auto-Versioning from Git Tags

Tag your release commit, then inject the version at export time. The CI workflow of section 4 does this via `sed`. To keep it in-engine, run this before the export step:

```gdscript
# tools/inject_version.gd - in CI, run: godot --headless --script tools/inject_version.gd
extends SceneTree

func _init() -> void:
    var git_output: Array = []
    var exit_code := OS.execute("git", ["describe", "--tags", "--always", "--dirty"], git_output)
    if exit_code != 0:
        push_error("inject_version: git describe failed")
        quit(1)
        return

    var version: String = (git_output[0] as String).strip_edges()
    ProjectSettings.set_setting("application/config/version", version)
    var err := ProjectSettings.save()
    if err != OK:
        push_error("inject_version: save failed: %d" % err)
    else:
        print("inject_version: set version to '%s'" % version)
    quit(err)
```

Use [Semantic Versioning](https://semver.org/) tags: `v1.2.3`. `git describe` then produces `v1.2.3-4-gabcdef` for commits after a tag, so each build traces to a commit.

---

## 6. Distribution: itch.io and Steam

**Who runs signing and upload:** the operator. The worker builds and checks the artifacts, and does not run `codesign`, `xcrun notarytool`, `butler push` or `steamcmd`, because those commands publish or use the operator's credentials. The worker writes them in its final report as a plan for the operator, as the last section of [references/patch-packs-and-export-plugins.md](references/patch-packs-and-export-plugins.md) shows.

**itch.io** takes one `butler push` per platform channel. **Steam** needs the Steamworks SDK (not redistributable, keep it out of public repos), the GodotSteam addon and depot configs pushed with `steamcmd`. The commands, the channel names, the `deploy-itch` CI job and the Steam parts are in [references/distribution-itch-steam.md](references/distribution-itch-steam.md).

---

## 7. Checklist

"Done when" at the top holds the checks of every task. These apply when the task includes them:

- [ ] `export_presets.cfg` committed to version control
- [ ] Linux binary marked executable after export (`chmod +x`)
- [ ] `application/config/version` in project.godot is populated at export time from a git tag
- [ ] Web export: hosting server sends `COOP` + `COEP` headers if threads are enabled
- [ ] Android release preset names a release keystore, not the debug keystore, with its passwords in env vars
- [ ] macOS signing and notarization commands are in the operator plan
- [ ] CI uploads artifacts per platform, so each platform build can be downloaded alone
- [ ] CI engine version and preset names equal the project's engine version and the `name=` values in `export_presets.cfg`
- [ ] itch.io channel names, the Butler API key as a CI secret, and Steam depot configs kept out of public repositories: as in the distribution reference
- [ ] Shader Baker enabled in the presets that have it (Godot 4.5+)
- [ ] Windows `.exe` metadata (version, icon, company name) set in the export preset (Godot 4.5+)
