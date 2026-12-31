---
name: godot-dedicated-server
description: "Use when building dedicated servers — headless export, server architecture, lobby management, and deployment. Also covers host security (protocol and token handshake with SceneMultiplayer auth, no object decoding, no client relay, per-peer RPC rate limits, DTLS, kicks with a reason) and host operations (manual polling per tick, server and client in one process, WebSocket hosting for web clients, health log lines, matchmaker hand-off)"
---

# Dedicated Server in Godot

**Goal:** a Godot game server that runs with no display, is the only authority for lobby and match state, reads its settings at startup, rejects hostile clients, and runs unattended on a Linux host with auto-restart and logs.

Target engine: **Godot 4.7**, for this file and every reference. Each section gives its goal first; API and editor names are the 4.7 example. On another version keep the goal and check each name in that version's class reference. Samples here are GDScript; the references also carry C# (same API in PascalCase).

`Tested on Godot 4.7.2` marks a sample its authors ran. `proof: not run` marks one they did not: if your task uses it, run it yourself and report the result, never "works" on the strength of this skill.

**Related skills:** **godot-multiplayer-basics** (ENet setup, RPCs, authority model), **godot-multiplayer-sync** (state synchronization, interpolation), **godot-export-pipeline** (`export_presets.cfg`, command-line export), **godot-testing** (server and client in one test process), **godot-optimization** (server APIs when a server simulates many objects).

## How the parts fit

Autoloads, listed in this order so that each `_ready()` can read the ones above it:

| Autoload | Job | Shown in |
|---|---|---|
| `ServerConfig` | settings from file, environment, CLI | section 5 |
| `Boot` | picks server or client; the server opens its port | section 1 |
| `ServerMain` | tick rate and tick loop | section 2 |
| `AuthGate`, `Kicker` | handshake, kick with a reason | `host-security.md` 1, 6 |
| `LobbyManager` | player list, cap, ready states | section 3 |
| `MatchManager` | every match state and scene change | section 4 |

`Boot`, `ServerMain` and `LobbyManager` read their settings from `ServerConfig`, never from their own constant.

Role checks: before a peer exists, use the binary check of section 1. With no peer set, `multiplayer.is_server()` is `true` on a client too (seen on 4.7.2). Use it only after `Boot` has set the server peer or a client has connected; guard the `_ready()` of each autoload with the binary check.

## Order of work and proof

Build in the order of sections 1 to 6. Done when you have seen all of these:

1. **Boot:** with `--headless`, the output shows `[Config] port=...`, then `[Server] Started`; `--port 7778` wins over the file and the environment.
2. **Join:** one client connects and the server prints `[Lobby] Peer <id> joined (1/N)`.
3. **Cap:** with the lobby full, one more client is dropped and receives the reason `Lobby is full`.
4. **Cycle:** all players ready, then `[Match] Transitioning to` shows `COUNTDOWN`, `GAMEPLAY`, `RESULTS`, `LOBBY` in order, and ready states are reset.
5. **Harden:** a client with a bad token never reaches the lobby (section 6).
6. **Recover:** under systemd or Docker, kill the process; it restarts and its output is in the logs.

Server and client in one process (`references/host-operations.md`) proves steps 2 to 5 on one machine.

When blocked: after 2 tries at a step, each for a different cause, stop it. Report to whoever gave you the task: the step, the command, its exact output, what you tried, your recommendation. Ask once; with nobody to ask, record the question in your result and continue with the steps that do not depend on it. If the export cannot be made here (no editor, no export templates), prove steps 1 to 5 with `--headless` on the project and report the export as `not tested`; likewise step 6 without a systemd or Docker host.

## 1. Headless Export

Goal: a binary that starts with no display, GPU or audio device, and knows at startup that it is the server.

### --headless Flag

`--headless` is a runtime flag: on any exported binary, or the project, it turns off the display and audio drivers:

```
./my_game.x86_64 --headless
```

### Server Export Preset

It uses the normal template. In the editor:

1. Open **Project → Export**.
2. Add a preset for the Linux platform and name it `Linux Server`.
3. In the **Resources** tab, set the export mode to **Export as dedicated server**.
4. There, set client-only assets (shaders, high-res textures, audio) to **Strip Visuals** or **Remove**; a scene that uses a removed file does not load.

Without the editor: the preset is an entry in `export_presets.cfg`, and `--headless --export-release "Linux Server" <path>` builds it (**godot-export-pipeline**). Check: in the export, `OS.has_feature("dedicated_server")` is `true`.

### Feature Tags

Branch between server and client at startup:

```gdscript
# boot.gd - autoload named Boot, listed after ServerConfig
extends Node


func _ready() -> void:
    if OS.has_feature("dedicated_server") or DisplayServer.get_name() == "headless":
        RenderingServer.set_render_loop_enabled(false)
        _start_server()
    # else: client startup (menu, connect), see godot-multiplayer-basics.


func _start_server() -> void:
    var peer := ENetMultiplayerPeer.new()
    if peer.create_server(ServerConfig.port, ServerConfig.max_players + 1) != OK:  # 1 spare for the full-lobby kick
        push_error("[Server] cannot listen on %d" % ServerConfig.port)
        get_tree().quit(1)
        return
    multiplayer.multiplayer_peer = peer
```

| Tag | Set by | Notes |
|-----|--------|-------|
| `dedicated_server` | Dedicated server export mode | Most reliable way to detect a server binary |
| *(no tag)* | `--headless` CLI flag | Sets no feature tag; check `DisplayServer.get_name() == "headless"` |
| Custom `server` | Your export preset's Custom Features | Useful when sharing a binary between roles |

## 2. Server Architecture

Goal: all authoritative simulation runs on the server at a fixed rate, in `_physics_process` (it still runs when headless), and no server path touches a rendering node.

```gdscript
# server_main.gd - autoload named ServerMain, listed after Boot
extends Node

## Current server tick counter.
var server_tick: int = 0


func _ready() -> void:
    # This node does nothing on the client.
    if not OS.has_feature("dedicated_server") and DisplayServer.get_name() != "headless":
        set_process(false)
        set_physics_process(false)
        return

    # Before the first physics frame; ServerConfig: section 5.
    Engine.physics_ticks_per_second = get_node("/root/ServerConfig").tick_rate
    print("[Server] Started - tick rate: %d Hz" % Engine.physics_ticks_per_second)


func _physics_process(_delta: float) -> void:
    server_tick += 1
    # Authoritative simulation goes here. Never reference Camera, CanvasLayer
    # or any rendering node from this path.
```

### Server-Only Logic Separated from Client

Put server-only nodes in their own branch and disable it on clients. A script that also runs in the editor returns first on `Engine.is_editor_hint()`:

```gdscript
# world.gd
extends Node

@onready var server_systems: Node = $ServerSystems   # physics, AI, scoring
@onready var client_systems: Node = $ClientSystems   # camera, HUD, audio


func _ready() -> void:
    if Engine.is_editor_hint():
        return
    server_systems.set_process_mode(
        PROCESS_MODE_ALWAYS if multiplayer.is_server() else PROCESS_MODE_DISABLED
    )
    client_systems.set_process_mode(
        PROCESS_MODE_DISABLED if multiplayer.is_server() else PROCESS_MODE_ALWAYS
    )
```

## 3. Lobby System

Goal: the server alone holds who is in the lobby: a dictionary keyed by `peer_id`, capped at `ServerConfig.max_players`, every change sent to clients by RPC. When all players are ready it only emits `all_players_ready`; starting the match belongs to section 4.

The ready toggle, user names and kick text are an example. Keep the two rules (the server owns the state, clients only receive it) and shape the rest to the game.

> See [references/lobby-management.md](references/lobby-management.md) for the GDScript and C# lobby.

## 4. Match Flow

Goal: one state machine on the server, `MatchManager`, owns every transition and the scene change; clients only receive its state-change RPC. The sample states are `LOBBY`, `COUNTDOWN`, `GAMEPLAY`, `RESULTS`.

The states and timers (5 s countdown, 10 s results) are an example under the same two rules. You decide the states and durations the game needs; say in your result where you left the sample.

> See [references/match-flow.md](references/match-flow.md) for the GDScript and C# state machine.

## 5. Server Configuration

Goal: `ServerConfig` alone holds `port`, `max_players`, `tick_rate` and `log_level`, and they change without a new build.

Sources in this order, the last one wins: defaults, `user://server.cfg`, environment variables (`SERVER_PORT`, `SERVER_MAX_PLAYERS`, `SERVER_TICK_RATE`; the sample has none for the log level), CLI flags (`--port`, `--max-players`, `--tick-rate`, `--log-level`). A missing file or variable leaves the earlier value.

> See [references/server-config.md](references/server-config.md) for the GDScript and C# `ServerConfig` autoload.

## 6. Deployment

Goal: the server is safe to reach from the internet, restarts by itself and can be watched. In this order:

1. **Harden.** Read [references/host-security.md](references/host-security.md) before the server is reachable from the internet.
2. **Deploy.** A Linux host runs the exported binary and its PCK under Docker or systemd, which restarts it on failure and keeps its output. See [references/deployment.md](references/deployment.md) for the Dockerfile, the VPS steps, the systemd unit and the `journalctl` commands; its last note covers C# projects.
3. **Operate.** Read [references/host-operations.md](references/host-operations.md) when the server runs unattended, serves web players, or must be tested without a second process.

## 7. Checklist

Properties of the code and the host; "Order of work and proof" proves they work.

Export and boot:

- [ ] Export mode is **Export as dedicated server** (it sets the `dedicated_server` feature)
- [ ] Client-only assets are excluded from the server PCK
- [ ] `Boot` checks `dedicated_server` or the headless display, turns the render loop off and opens the port from `ServerConfig`
- [ ] Autoloads are in the order of "How the parts fit"; startup code uses the role check named there
- [ ] Server-only nodes are `PROCESS_MODE_DISABLED` on clients, client-only nodes on the server
- [ ] `Engine.is_editor_hint()` guard at the top of `_ready()` in every script that also runs in the editor

Configuration:

- [ ] `ServerConfig` is the first autoload and applies defaults, file, environment, CLI in this order
- [ ] A missing `server.cfg` leaves the defaults

Lobby and match:

- [ ] Lobby state lives only on the server; clients receive updates via RPC
- [ ] `player_list` size is checked against `max_players` before a peer is accepted
- [ ] A peer rejected for a full lobby is kicked with `Kicker.kick()` (host-security.md section 6): reason RPC first, then `disconnect_peer()`
- [ ] Only `MatchManager` changes the match state and the scene; `LobbyManager` only emits `all_players_ready`
- [ ] Ready states are reset when the state returns to `LOBBY`
- [ ] `MatchManager` runs `_physics_process` only on the server; its timers use that delta, not `Timer` nodes

Security ([references/host-security.md](references/host-security.md)):

- [ ] Handshake checks protocol and token before `peer_connected` fires
- [ ] `server_relay` and `allow_object_decoding` are `false`
- [ ] Every `any_peer` RPC is rate-limited per peer and checks its input
- [ ] `max_clients` is the match size plus the spare; DTLS is on if tokens cross the wire

Deployment:

- [ ] Dockerfile copies both the binary and the `.pck` file to the image
- [ ] UDP port is open in the VPS firewall
- [ ] systemd service has `Restart=on-failure`
- [ ] Logs go to the systemd journal: `journalctl -u <service> -f`
