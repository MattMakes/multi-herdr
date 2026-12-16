# HTTP versions and early hints

## HTTP/1.1

One connection carries one request at a time. A response that is slow holds up the ones behind it. Browsers work around this with parallel connections: Chrome and Firefox open at most 6 per host. Sites added more workarounds to save requests: domain sharding, concatenated bundles, CSS sprites and data URIs.

## HTTP/2

One connection carries many concurrent streams, interleaved as frames. HPACK (RFC 7541) compresses headers. A header that repeats on each request, such as a cookie or the user agent, is sent as a short index after its first use.

After the move to HTTP/2, undo the HTTP/1.1 workarounds:

| Workaround | Why to remove it |
|---|---|
| Domain sharding | extra connections lose the single-connection gain and add handshakes |
| Concatenating files only to cut requests | one changed line invalidates the whole bundle in cache. Split by route and by change rate |
| Image sprites | the page downloads every icon to show one |
| Inlined data URIs | they cannot be cached apart from the page, and base64 adds about a third to the size |

Keep bundling where it helps compression or avoids very many tiny files.

## HTTP/3

HTTP/2 runs on TCP, which delivers bytes in order. When 1 packet is lost, every stream on the connection waits for the retransmit. HTTP/3 (RFC 9114) runs on QUIC (RFC 9000) over UDP:

- QUIC delivers each stream in order on its own, so independent streams avoid TCP's connection-wide ordered-delivery stall. A lost packet stalls each stream that had frames in it, and congestion control stays shared by the connection
- the transport and TLS 1.3 handshakes are combined into 1 round trip, with 0-RTT on resumption (RFC 9001)
- a connection ID lets the client keep the connection when its network changes, such as Wi-Fi to cellular

It matters most for mobile users and lossy networks.

Rollout plan:

1. Enable it at the CDN or edge first. That is often a setting, not a code change.
2. Announce version 3 to browsers through the `Alt-Svc` response header (RFC 7838), such as `Alt-Svc: h3=":443"; ma=3600`. An `HTTPS` DNS record (RFC 9460) can announce it before the first connection.
3. Open UDP port 443 inbound in each firewall and load balancer on the path.
4. Test that clients that cannot reach UDP 443 fall back to HTTP/2 cleanly.

If the CDN or server does not offer HTTP/3, HTTP/2 with TLS 1.3 gets most of the handshake gain.

## Sending hints before the reply is ready

When the server needs time to build the HTML, use `103 Early Hints` (RFC 8297). The server sends a 103 with `Link` headers first, and the browser starts fetching while the server works:

```
HTTP/1.1 103 Early Hints
Link: </assets/app.3f9a1c.css>; rel=preload; as=style
Link: <https://cdn.example.net>; rel=preconnect

HTTP/1.1 200 OK
Cache-Control: no-cache
...
```

Do not use HTTP/2 server push. Chrome removed support for it in version 106 and Firefox in version 132, and it often pushed assets the browser already had in cache.

If the server or CDN cannot send 103, put the same `preload` and `preconnect` hints as `<link>` tags at the top of the HTML `<head>`, or as `Link` headers on the 200 reply.
