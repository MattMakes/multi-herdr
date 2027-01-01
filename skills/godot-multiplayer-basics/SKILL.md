---
name: godot-multiplayer-basics
description: "Use when implementing multiplayer — MultiplayerAPI, ENet/WebSocket peers, RPCs, and authority model. Also covers retrofitting multiplayer onto a single-player game (architecture choice, input and simulation split, offline peer, server-checked requests, late-join snapshot, persistent player identity), local multi-instance testing with a latency and loss relay, LAN discovery, UPnP for listen servers, and engine-version rules for peers"
---

# Multiplayer Basics in Godot 4.3+

**Goal:** add working client-server multiplayer to a Godot game (connection, RPCs, authority, spawning, join and disconnect), with every client request checked on the server.

**Done when:** every line of the checklist (section 9) that applies holds, and the latency test ran with a result for each of its gates.

**Order of work** for a new game. For an existing single-player game, follow the work order in [references/single-player-retrofit.md](references/single-player-retrofit.md) instead.

1. Peer setup (section 2). Check: host and client each log the connection.
2. Choose who moves the player (section 4). Check: the model is named in your result.
3. Spawning (section 5). Check: a node the server spawns appears on a client.
4. Join and disconnect (sections 6 and 7). Check: a second client joins; when it stops, its player is freed.
5. Test under latency (`references/local-testing-and-discovery.md`). Check: its gates table.

**Optional:** WebSocket only when a web export must join; LAN discovery and UPnP only when a player hosts (a listen server).

**When blocked or unsure:** if Godot cannot run, or a port still does not bind after 1 retry on another port, stop, report the command and its error line, and do not claim the netcode tested. For a design choice the task does not settle, ask whoever gave you the task, once, with your recommendation; with nobody to ask, record the question and your choice in your result and continue.

Examples are GDScript for Godot 4.3 or later; the C# of sections 3 and 4 is in `references/enet-setup.md`. Version facts and how to check them on your engine: `references/engine-version-notes.md`.

**Related skills:** See **godot-multiplayer-sync** for state synchronization and interpolation. See **godot-dedicated-server** for headless export and server deployment. See **godot-build-verify** for the `gd` wrapper that `references/local-testing-and-discovery.md` uses to start Godot instances.

---

## 1. Multiplayer Architecture

Godot uses a **client-server model** built on top of `MultiplayerAPI`. One peer acts as the server; all others are clients. Every peer has a unique integer ID assigned by the network layer:

| Peer ID | Role |
|---------|------|
| `1` | The server (always) |
| `2`+ | Connected clients — randomly generated unique IDs, **not** sequential |

**Multiplayer authority** is the concept of ownership over a node. Only the authoritative peer should read input and drive that node's state. By default the server (peer `1`) is the authority for every node. Call `set_multiplayer_authority(peer_id)` to transfer ownership to a client.

---

## 2. Setting Up ENetMultiplayerPeer

Both sides use the same three steps: create an `ENetMultiplayerPeer`, call `create_server(port, max_clients)` or `create_client(address, port)`, then assign it to `multiplayer.multiplayer_peer` and connect the `MultiplayerAPI` signals: the four in the reference below, plus `server_disconnected` on clients (section 7). **Check the `create_*` return value** - it returns an `Error`, and a silent `ERR_CANT_CREATE` (port already in use) otherwise looks exactly like a hang.

Full server and client implementations with every signal handler, in GDScript and C#: [references/enet-setup.md](references/enet-setup.md)

### WebSocket peers

A web (HTML5) export has no UDP, so it cannot use ENet. Use `WebSocketMultiplayerPeer` there: `create_server(port)` on a native host, `create_client("ws://host:port")` on each client. Everything else in this skill stays the same. WebSocket runs over TCP, so every RPC is delivered reliably and in order, whatever its transfer mode.

Setup in GDScript and C#, TLS (`wss://`) and the web-only pitfalls: [references/websocket-setup.md](references/websocket-setup.md)

---

## 3. RPCs

`@rpc` (GDScript) / `[Rpc]` (C#) marks a method as callable across the network. Choose the mode and transfer settings carefully — they affect both security and performance.

### RPC Modes

| Mode | Who may call it | Executes on |
|------|-----------------|-------------|
| `"authority"` (default) | Only the authority peer | The peer(s) it is sent to |
| `"any_peer"` | Any connected peer | The peer(s) it is sent to |

### Transfer Modes

| Mode | Delivery | Order | Use For |
|------|----------|-------|---------|
| `"reliable"` | Guaranteed | In-order | Chat, spawn events, important state |
| `"unreliable"` | Best-effort | Unordered | High-frequency position updates |
| `"unreliable_ordered"` | Best-effort | In-order per channel | Smooth movement streams |

```gdscript
# chat.gd
extends Node

# Any peer can call; server validates then broadcasts to all peers.
@rpc("any_peer", "reliable")
func send_chat_message(text: String) -> void:
	if not multiplayer.is_server():
		return
	var sender_id := multiplayer.get_remote_sender_id()
	_broadcast_chat.rpc(sender_id, text)


# Only the authority (server) can call this; runs on every peer.
@rpc("authority", "reliable", "call_local")
func _broadcast_chat(sender_id: int, text: String) -> void:
	print("[%d]: %s" % [sender_id, text])
```

An `unreliable_ordered` RPC on its own channel is `sync_position` in section 4. A server-checked client request is `request_open` in `references/single-player-retrofit.md`.

**Sending to specific peers:**

```gdscript
# Send to everyone (including self if call_local is set):
send_chat_message.rpc("Hello!")

# Send to one specific peer:
send_chat_message.rpc_id(target_peer_id, "Hello!")
```

---

## 4. Authority Model

Every node has exactly one authoritative peer — the peer that is permitted to send state updates for that node. Other peers should treat incoming state as read-only.

### Choose who moves the player

| Model | Who moves the body | Use when |
|-------|--------------------|----------|
| Client-owned | The owning client moves its body and sends the position (the example below) | Co-op among friends, where cheating does not matter |
| Server-owned | The client owns only an input node; the server moves the body ([single-player-retrofit.md](references/single-player-retrofit.md), "Input split") | Cheating matters (PvP, an economy) |

If the task names a model, use it. If not, you decide: take server-owned unless the game is clearly friends-only co-op, because a client-owned body accepts whatever position its client sends. Name the model in your result.

The spawn and join references give the whole player node to its peer (client-owned). For server-owned, the server keeps the body and only the input node goes to the peer.

```gdscript
# player.gd - client-owned movement. The server assigns authority during spawn (section 6).
extends CharacterBody2D


func _physics_process(delta: float) -> void:
	# Guard: authority-only input and movement.
	if not is_multiplayer_authority():
		return

	var direction := Input.get_vector("ui_left", "ui_right", "ui_up", "ui_down")
	velocity = direction * 200.0
	move_and_slide()

	sync_position.rpc(global_position)


# High-frequency sync; unreliable_ordered + a channel keeps this off other RPC traffic.
@rpc("authority", "unreliable_ordered", "call_local", 1)
func sync_position(pos: Vector2) -> void:
	if not is_multiplayer_authority():
		global_position = pos
```

`sync_position` is a hand-written RPC for one property. To replicate a set of properties, use `MultiplayerSynchronizer` (**godot-multiplayer-sync**, section 1).

**API summary:**

| Method | Returns | Notes |
|--------|---------|-------|
| `multiplayer.get_unique_id()` | `int` | This peer's ID |
| `get_multiplayer_authority()` | `int` | ID of the peer that owns this node |
| `is_multiplayer_authority()` | `bool` | True if this peer owns this node |
| `set_multiplayer_authority(id)` | `void` | Transfer ownership; call on the server |

---

## 5. Spawning Networked Objects

Use `MultiplayerSpawner` to replicate scene instances across peers. Only the server (the spawner's authority) creates replicated nodes; the spawner mirrors each one on every peer. It offers 2 ways, and both replicate:

1. **Auto spawn.** Register the scene with `add_spawnable_scene()` (or the inspector's Auto Spawn List). The server then calls `add_child(scene.instantiate())` on the node at `spawn_path`.
2. **Custom spawn.** Set `spawn_function` on every peer, and the server calls `spawner.spawn(data)`. The function builds the node from `data` and returns it; do not add it to the tree yourself. Use this when the node needs start data such as a position or a skin.

An `add_child` on a client, or under a node that no spawner watches, is not replicated.

> See [references/spawning-networked-objects.md](references/spawning-networked-objects.md) for `MultiplayerSpawner` scene setup and the spawn-on-server flow (GDScript + C#).

---

## 6. Player Join Flow

On `peer_connected` the server sends the new peer the initial state (1 RPC to that peer), spawns its player through the spawner at the next spawn position, sets its authority, and notifies every peer. On `peer_disconnected` it frees the player and notifies every peer.

Not covered: a lobby scene, a player limit and a start-match transition. Build them on top of this flow when the game needs them. The initial-state RPC is a stub; what to send in it is in [references/single-player-retrofit.md](references/single-player-retrofit.md), "Late join".

> See [references/player-join-flow.md](references/player-join-flow.md) for the GDScript and C# implementation.

---

## 7. Disconnect Handling

Listen for `peer_disconnected(id)` on the `multiplayer` API. On the server: free the disconnected peer's player node and remove it from tracking. On clients: handle `server_disconnected`, null the peer and return to the main menu.

> See [references/disconnect-handling.md](references/disconnect-handling.md) for server-side cleanup and the client fall-back (GDScript + C#), the default ENet timeout, and a GDScript sketch of a reconnect loop.

---

## 8. Common Pitfalls

| Pitfall | Symptom | Fix |
|---------|---------|-----|
| Calling an RPC on the wrong authority | `rpc_id` silently ignored; method never runs | Check `is_multiplayer_authority()` before sending; use `"any_peer"` only where intentional |
| Desync from unordered RPCs | Positions jitter or snap | Use `"unreliable_ordered"` for streams; use `"reliable"` for critical state changes |
| Reading input in `_process` vs `_physics_process` | Movement desyncs on different frame rates | Always move `CharacterBody2D` in `_physics_process`; send sync RPCs from there too |
| Not checking `is_multiplayer_authority()` before input | Every peer controls every player | Add an `if not is_multiplayer_authority(): return` guard at the top of input handling |
| Spawning without `MultiplayerSpawner` | Object appears on server, missing on clients | Spawn on the server through the spawner, in 1 of the 2 ways of section 5 |
| Forgetting `call_local` on authority RPCs | Server state diverges from its own node | Add `"call_local"` when the sender also needs to execute the RPC locally |
| Using `rpc()` before the peer is assigned | Crash or silent failure | Assign `multiplayer.multiplayer_peer` before calling any RPC |
| Not stripping `res://` scenes from exported builds | Clients can read server-only scripts | Use `export_exclude` or PCK encryption for sensitive server code |

---

## 9. Checklist

Always:

- [ ] Peer creation returns `OK` before the peer is assigned to `multiplayer.multiplayer_peer`
- [ ] Five signals connected: `peer_connected`, `peer_disconnected`, `connected_to_server`, `connection_failed`, and `server_disconnected` on clients
- [ ] The movement model is chosen and named (section 4)
- [ ] Every node that reads player input guards with `if not is_multiplayer_authority(): return`
- [ ] Input and state sync run in `_physics_process`, not `_process`
- [ ] RPC modes chosen deliberately: `"any_peer"` only for client → server calls; `"authority"` for server → client
- [ ] Unreliable RPCs used only for high-frequency updates (position, rotation); reliable for events (spawn, damage, chat)
- [ ] `MultiplayerSpawner` configured with all spawnable scenes before the first player joins
- [ ] `set_multiplayer_authority(peer_id)` called on the server after each player spawn: on the player node (client-owned), or on its input node only (server-owned)
- [ ] Every client request that changes shared state is checked on the server (`single-player-retrofit.md`)
- [ ] `peer_disconnected` handler frees the player node and removes it from tracking collections
- [ ] `server_disconnected` handler on clients returns to main menu and nulls `multiplayer.multiplayer_peer`
- [ ] `is_instance_valid()` checked before dereferencing any stored node reference in disconnect callbacks
- [ ] No `rpc()` calls made before `multiplayer.multiplayer_peer` is assigned
- [ ] Tested with 2 or more local instances through the latency relay, not only at 0 ms; each gate reported as passed, failed or not judged (`local-testing-and-discovery.md`)
- [ ] Server and every client are built with the same Godot version, and the handshake compares it (`engine-version-notes.md`)

Only if it applies:

- [ ] Web export: clients use `WebSocketMultiplayerPeer` and connect to a native host (section 2)
- [ ] Retrofit: the architecture is chosen first and the work order is followed (`single-player-retrofit.md`)
- [ ] A player hosts: LAN discovery or UPnP as in `local-testing-and-discovery.md`; UPnP is reported untested unless it ran against a real router

## More references

- [references/single-player-retrofit.md](references/single-player-retrofit.md) — architecture choice, input split, offline peer, server checks, late join, player identity
- [references/local-testing-and-discovery.md](references/local-testing-and-discovery.md) — multi-instance runs, a UDP latency relay, LAN discovery, UPnP
- [references/engine-version-notes.md](references/engine-version-notes.md) — same Godot version on all peers, `get_node_rpc_config` (4.5)
