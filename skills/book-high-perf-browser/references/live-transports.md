# Live updates

## Choose the simplest transport that works

| Need | Transport |
|---|---|
| Updates every minute or slower | plain polling, with `stale-while-revalidate` on the reply |
| Server sends, client only listens (feeds, tickers, notifications) | Server-Sent Events (`EventSource`, `text/event-stream`). Reconnect is built in |
| Both sides send often (chat, multiplayer games, collaborative editing) | a two-way persistent socket |
| Audio, video or direct peer-to-peer data | WebRTC (`RTCPeerConnection`) |
| A network that blocks SSE and WebSocket | long polling, only as a fallback |

## Worked example: a live sports score ticker

Score changes go from the server to 40000 viewers, and no viewer sends anything back. Use SSE:

- data flows one way, so a two-way WebSocket adds work and gives nothing back
- give each event an `id:`. After a reconnect, the browser sends `Last-Event-ID`. That is only a cursor: the server must keep a bounded replay log of recent events per match, resend the events after that id, and send a fresh snapshot of the score when the id is older than the log holds
- put a pub/sub broker (for example Redis pub/sub or NATS) between the server instances, so that a score update reaches the viewers on every instance. Plain pub/sub keeps no history, so it does not replace the replay log

```
event: score
id: 18734
data: {"match":"m42","home":2,"away":1}

```

## Resilient WebSocket client

Rules:

- Do 3 things in a single `open` handler, set up once the constructor has created every field: reset the backoff, start the drain of the outbound buffer, start the heartbeat.
- Heartbeat: every 30 s, send a ping. If the previous ping got no pong, close the socket so that the reconnect logic runs.
- Reconnect after an unclean close with a delay of 1 s, doubling each time, with a ceiling of 30 s, and add a random jitter.
- Cap the outbound buffer (for example 1000 messages). Drop the oldest only for replaceable updates, where a newer message makes the old one useless, such as a cursor position. Reliable data, such as chat messages and edits, carries an id and stays in the buffer until the server acknowledges it. A lost acknowledgement makes the client send that id again, so the server records each applied id in the same transaction that applies the edit, and acknowledges a repeated id without applying it again. When the buffer is full of reliable data, stop accepting input and resync with the server instead of dropping.
- Bound the browser's own send buffer too. All sending goes through 1 drain: it sends unsent messages from the outbound buffer, oldest first, and stops while the socket's `bufferedAmount` is above a limit. The open handler starts it, and a short timer runs it again while unsent messages wait, because the socket fires no event when `bufferedAmount` falls.

Build the client in these steps:

1. Give the client these fields: the server address, an outbound buffer capped at 1000 messages, the current retry delay (starts at 1 s), the delay cap (30 s), a heartbeat timer, a drain timer, a flag that a ping is waiting for its pong, and a flag that the heartbeat closed the socket. Create every field before the first connection attempt.
2. To connect, open a socket to the server address (for example `wss://live.example.com/socket`) and attach 3 handlers: open, message and close.
3. Open handler: set the retry delay back to 1 s, mark every buffered message unsent (reliable messages that were sent but not acknowledged included), run the drain, clear the pong flag, stop any old heartbeat timer and start a new one that ticks every 30 s.
4. Message handler: when the message is `pong`, clear the pong flag and stop there. When it acknowledges an id, remove that message from the buffer and stop there. Pass every other message on to the application.
5. Close handler: stop the heartbeat timer and the drain timer. When the close was not clean, or the heartbeat closed the socket, schedule a reconnect. Then clear the heartbeat-closed flag.
6. Heartbeat tick: when the pong flag is still set, the last ping got no answer, so set the heartbeat-closed flag and close the socket. Otherwise set the pong flag and send `ping`.
7. Reconnect: wait the current delay plus a random jitter of up to 1 s, then connect again. Before the wait, double the stored delay, but never above the 30 s cap.
8. Send: every message goes into the buffer as unsent, and a reliable message stays there until acknowledged. When the socket is open, run the drain.
9. Drain: while the socket is open, `bufferedAmount` is under its limit and an unsent message remains, send the oldest unsent message and mark it sent. Remove a sent replaceable update from the buffer. When unsent messages remain at the end, start the drain timer if it is not running.
10. Buffer full: when a new message finds the buffer full, drop the oldest replaceable update, or, when it holds only reliable data, refuse the message and start a resync.

After 6 consecutive drops with no successful open, the base delays are 1 s, 2 s, 4 s, 8 s, 16 s and then 30 s (the cap), each with up to 1 s of jitter. The next successful open resets the delay to 1 s and drains the buffer.

## Authenticating an event stream

For a stream that is for logged-in staff and nobody else:

1. Best: an `HttpOnly`, `Secure`, `SameSite` session cookie. `EventSource` sends cookies on the same origin, and with `withCredentials: true` across origins.
2. Or: read the stream as a streamed HTTP response body, which can carry an `Authorization` header that `EventSource` cannot send.
3. Last resort only: a short-lived token in the query string. Warn that server and proxy access logs, browser history and `Referer` headers can record the URL, and so the token.

```js
const source = new EventSource("https://dash.example.com/events", { withCredentials: true });
source.addEventListener("metric", (e) => render(JSON.parse(e.data)));
```

## WebRTC server list

The ICE server list is the user's to supply. Show a placeholder, and never default to a public STUN or TURN service run by a third party.

```js
const peer = new RTCPeerConnection({
  iceServers: [
    { urls: ["stun:relay-a.example.net:3478"] },
    { urls: "turn:turn.example.net:3478", username: "<your-user>", credential: "<your-credential>" }
  ]
});
```

## Scaling over many instances

- A pub/sub broker between instances, so that a message published on one reaches clients on all.
- Sticky routing at the load balancer only when the application keeps state on the instance, such as a long-polling session held in memory. An open WebSocket stays on its backend without it, and stickiness does not bring a reconnecting client back to its old state.
- Graceful drain before an instance stops: stop new connections, tell clients to reconnect elsewhere, then close.
- Health checks that take an overloaded instance (connection count, memory, event loop lag) out of rotation.
