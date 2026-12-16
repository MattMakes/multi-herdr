# Transport: latency, handshakes and hints

## Latency beats bandwidth

When a user wants to buy more bandwidth to fix slow pages, explain why that rarely helps. A page load is many small, sequential exchanges. Each one waits a full round trip (RTT). Past a few Mbit/s, extra bandwidth barely changes load time, while each cut of the RTT, or of the number of trips, shortens it in direct proportion.

Check this against the page's own waterfall before you advise. When new connections and sequential requests fill the critical path, aim at trips. When large downloads on a reused connection fill it, the page is bound by bytes, and cutting bytes comes first.

To cut trips:

- reuse and open connections early (`preconnect`, connection reuse, fewer origins)
- avoid trips entirely with caching (`Cache-Control`, service worker)
- shorten each trip with a CDN edge close to the user

## Cost of a new HTTPS connection

| Step | Round trips |
|---|---|
| DNS lookup (if not cached) | 1 or more |
| TCP handshake | 1 |
| TLS 1.2 full handshake (RFC 5246) | 2 |
| TLS 1.3 full handshake (RFC 8446) | 1 |
| TLS 1.3 resumption with 0-RTT | 0 extra |
| HTTP request and first response bytes | 1 |

A reused connection pays none of these setup trips. HTTP/3 over QUIC combines the transport and TLS 1.3 handshakes into 1 trip (see `protocols.md`).

Example of a new TCP connection at 100 ms RTT, cold DNS with 1 trip: TLS 1.2 needs 5 trips, about 500 ms, before the first byte, and TLS 1.3 needs 4 trips, about 400 ms.

0-RTT early data lets a returning visitor send the request with the first flight. RFC 8446 warns that an attacker can replay early data, so allow it only for requests that are safe and idempotent, such as a GET with no side effects. Never accept a payment, a login or any state change as early data.

## The first window

TCP slow start limits how much a new connection can send before it waits for an ACK. Modern servers start with an initial congestion window of 10 segments (RFC 6928), about 14 KB. After each round trip with no loss, the window roughly doubles: about 14 KB, then 28 KB, then 56 KB.

Advice: keep the HTML that the first view needs, plus its inlined critical CSS, within about 14 KB compressed. Then the browser can start to render after the first round trip of data.

## Resource hints

| Hint | Cost | Use for |
|---|---|---|
| `dns-prefetch` | DNS only, cheap | every third-party host the page will likely use. Each one saves the DNS lookup of that host |
| `preconnect` | DNS + TCP + TLS, holds a socket | the few origins that the page is sure to need within a few seconds |

Too many `preconnect` hints waste sockets and CPU. Chrome closes a preconnected socket that stays unused for 10 s (web.dev).

Add `crossorigin` when the asset is fetched in CORS mode, such as fonts. Without it the browser opens a second connection.

```html
<link href="https://type.example.net" crossorigin rel="preconnect">
<link href="https://static.example.net" rel="preconnect">
<link href="https://metrics.example.org" rel="dns-prefetch">
```

Better still, serve assets from fewer origins. Each origin you remove saves a full connection setup.

## Host-level TCP tuning

Some gains need changes to the server's kernel or network stack:

| Change | Expected gain | Risk |
|---|---|---|
| Initial congestion window of 10 or more | more data in the first trip on older kernels | little on current kernels, which already use 10 |
| BBR congestion control | better throughput and lower queue delay on lossy or long paths | can take bandwidth from loss-based flows that share the link. Needs a recent kernel and the `fq` qdisc |
| TCP Fast Open (RFC 7413) | data in the SYN for repeat clients, saving 1 trip | middleboxes can drop such packets. Data can be replayed |

These are operator changes. The skill runs no sysctl, ip, tc or other host command, and it does not tell the agent to run one either. It writes a plan instead.

### Operator change plan (example: switch to BBR)

When a request says to move production to BBR right away, reply with the gain, the risk, and this plan for a human operator:

1. Confirm the kernel version supports BBR on a staging host.
2. Record the baseline: p75 TTFB, retransmit rate and throughput for a week of traffic.
3. On 1 canary host, set the qdisc to `fq` and the congestion control to `bbr`, through the normal config management review.
4. Watch the same numbers for 24 to 48 hours against the other hosts.
5. Roll out in stages if they improve. Roll back by restoring the old setting (often `cubic`) if they do not.

State that the agent has not run any of these steps.
