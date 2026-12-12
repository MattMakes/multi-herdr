# WebSocketMultiplayerPeer Setup

Reference for `skills/godot-multiplayer-basics/SKILL.md`: a WebSocket peer for the high-level multiplayer API, GDScript + C#.

> ← Back to [SKILL.md](../SKILL.md)

---

## When to use WebSocket instead of ENet

- A web (HTML5) export must join the game. Browsers have no UDP, so `ENetMultiplayerPeer` does not work there. A browser can only be a WebSocket client: host the server on a desktop or headless build.
- The server sits behind an HTTP reverse proxy or must use `wss://` (TLS).

WebSocket runs over TCP. Every packet arrives reliably and in order, whatever transfer mode an `@rpc` names, so a lost packet delays all later packets. Prefer ENet when every peer is a native build.

RPCs, authority, `MultiplayerSpawner` and the four `MultiplayerAPI` signals work the same as with ENet. Only peer creation changes.

## API (Godot 4.x class reference)

| Call | Returns | Notes |
|------|---------|-------|
| `create_server(port, bind_address = "*", tls_server_options = null)` | `Error` | Pass `TLSOptions.server(key, cert)` for `wss://` |
| `create_client(url, tls_client_options = null)` | `Error` | The URL starts with `ws://` or `wss://`; `wss://` verifies the certificate against the host name |
| `handshake_timeout` | `float` | Seconds a peer may stay connecting before it is dropped (default `3.0`) |

## GDScript

```gdscript
# ws_network.gd
extends Node

const PORT := 9080

func host() -> Error:
	var peer := WebSocketMultiplayerPeer.new()
	var err := peer.create_server(PORT)
	if err != OK:
		return err
	multiplayer.multiplayer_peer = peer
	return OK

func join(address: String) -> Error:
	var peer := WebSocketMultiplayerPeer.new()
	var err := peer.create_client("ws://%s:%d" % [address, PORT])
	if err != OK:
		return err
	multiplayer.multiplayer_peer = peer
	return OK
```

## C#

```csharp
// WsNetwork.cs
using Godot;

public partial class WsNetwork : Node
{
    private const int Port = 9080;

    public Error Host()
    {
        var peer = new WebSocketMultiplayerPeer();
        Error err = peer.CreateServer(Port);
        if (err != Error.Ok) return err;
        Multiplayer.MultiplayerPeer = peer;
        return Error.Ok;
    }

    public Error Join(string address)
    {
        var peer = new WebSocketMultiplayerPeer();
        Error err = peer.CreateClient($"ws://{address}:{Port}");
        if (err != Error.Ok) return err;
        Multiplayer.MultiplayerPeer = peer;
        return Error.Ok;
    }
}
```

Connect `peer_connected`, `peer_disconnected`, `connected_to_server` and `connection_failed` as in [enet-setup.md](enet-setup.md).

## Pitfalls

| Pitfall | Fix |
|---------|-----|
| A web page served over `https://` cannot open `ws://` (mixed content) | Use `wss://` with a certificate, or serve the page over `http://` for local tests |
| `create_server` called in a web export | A browser cannot listen. Host on a native build |
| Android export cannot connect | Enable the `INTERNET` permission in the Android export preset |
| Movement stutters under packet loss | TCP delays every later packet after a loss. Use ENet for native-only games |
