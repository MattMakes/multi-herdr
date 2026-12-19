# Web page speed advisor grounded in transport and browser internals

Spec `spec-browser-network-performance` for the skill `browser-network-performance`.

An advisory skill that diagnoses why a web page or web app feels slow and recommends fixes. It reasons from round-trip cost first: name lookup, transport setup, encryption setup, then the request itself. It covers 6 areas: transport basics, protocol versions, the render pipeline and asset loading, layered caching, the 3 user-experience field metrics, and live data channels. It always ends a review with a 0 to 10 score, the failed checks and 1 concrete fix for each failed check.

## Purpose

Help a developer make a site load and respond faster by cutting round trips, unblocking first paint, caching well, choosing a suitable protocol and live transport, and meeting field-metric targets.

## Triggers

- The user says a site or page is slow, or asks why load time is high.
- The user asks about the field metrics for largest paint, input responsiveness or layout stability.
- The user asks whether to move to protocol version 2 or 3, or how they differ.
- The user asks about early-connection or early-fetch hints in page markup.
- The user asks about time to first byte, handshake cost or general network delay.
- The user asks what blocks first paint, or about the critical render sequence.
- The user asks how to design a cache policy, a caching header, or an offline cache in a background worker script.
- The user must pick between a two-way socket, one-way server event streams, or repeated held requests for live updates.
- The user wants to shrink script bundle size or image weight.

## Outputs

- A score from 0 to 10, derived from 8 yes-or-no diagnostic checks.
- A list of the checks that failed, each with a specific remedy.
- Targeted advice for the area the user asked about, with short illustrative markup, header or configuration examples written fresh for the user's case.
- A recommended live transport with its reconnect, keep-alive probe and buffering design when the user builds a live feature.

## Capabilities

- reads: Project files, server configuration and audit output that the user shares.

## Public contract

- config-key `Cache-Control`: Standard HTTP response header whose directives set cache lifetime and storage rules.
- constant `max-age`: Cache-Control directive giving freshness lifetime in seconds.
- constant `s-maxage`: Cache-Control directive that sets a separate lifetime for shared caches such as a CDN.
- constant `immutable`: Cache-Control directive telling the browser not to revalidate even on reload.
- constant `no-cache`: Cache-Control directive: store, but revalidate before each use.
- constant `no-store`: Cache-Control directive: never store the reply.
- constant `private`: Cache-Control directive limiting storage to the end user's browser.
- constant `stale-while-revalidate`: Cache-Control directive allowing a stale copy while a fresh copy loads in the background.
- config-key `ETag`: Response header carrying a content validator for conditional requests.
- config-key `Vary`: Response header naming the request headers that select a cached variant.
- config-key `Alt-Svc`: Response header that advertises an alternative protocol endpoint, used to announce HTTP/3.
- error-code `103`: HTTP Early Hints informational status sent before the final reply.
- error-code `304`: HTTP Not Modified status returned when a conditional request finds no change.
- constant `preconnect`: Link relation that opens a connection to an origin ahead of use.
- constant `dns-prefetch`: Link relation that resolves a host name ahead of use.
- constant `preload`: Link relation that fetches a needed asset early at high priority.
- constant `prefetch`: Link relation that fetches an asset for a likely next page at low priority.
- config-key `fetchpriority`: HTML attribute that raises or lowers an asset's fetch priority.
- config-key `font-display`: CSS font-face descriptor that controls text display while a font loads.
- function `scheduler.yield`: Browser API that yields the main thread so pending input can run.
- type `EventSource`: Browser API for one-way server-sent event streams.
- type `WebSocket`: Browser API for a two-way persistent socket.
- type `RTCPeerConnection`: Browser API for peer media and data connections.
- file-format `text/event-stream`: Media type of a server-sent event stream.
- constant `HttpOnly`: Cookie attribute that hides the cookie from page scripts.

## Behaviors

- b1. Given A user reports slow page loads and offers bandwidth upgrades as the remedy., when The skill explains the cause., then It states that delay per trip, not raw throughput, usually limits page speed, and steers the user toward fewer trips: early connections, caching and edge delivery.
- b2. Given A site or audit result is under review., when The skill scores it., then It asks 8 checks: first byte under 800 ms, largest paint under 2.5 s, interaction delay under 200 ms, layout shift under 0.1, static files fingerprinted by content and cached long, protocol version 2 or 3 on, render blockers kept small, and text compression on. All 8 passing gives 9 or 10. All 4 metric checks passing with 1 or more of the other 4 failing gives 5 or 6. Any metric check in the poor band gives 3 or less. It always reports the score, the failed checks and a fix for each.
- b3. Given A new secure connection must be opened., when The skill counts its cost., then It counts 1 trip for the transport handshake, 2 more for encryption version 1.2 or 1 more for version 1.3, and notes that version 1.3 can resume with no added trip for repeat visitors, with a replay risk that limits early data to safe, repeatable requests.
- b4. Given Critical first-view content is being sized., when The skill advises on payload size., then It explains that a fresh connection starts with about 10 segments, roughly 14 KB, in its first trip, and that the window doubles each trip after that. It advises fitting the markup plus inlined above-the-fold styles within that first window.
- b5. Given The site talks to several outside origins., when The skill recommends connection hints., then It suggests a lookup-only hint for third-party hosts, which saves about 20 to 120 ms each, and a full early-connection hint for only 2 to 4 origins the page will surely use soon. It adds the cross-origin attribute where the asset needs it, and advises merging origins where possible.
- b6. Given Host-level transport tuning would help, for example a larger start window, the model-based congestion algorithm, or the fast-open option., when The skill mentions it., then It describes the tuning as an operator change to plan, review and apply on the server. It explains the expected gain and risk, and it never runs a kernel or routing command and never asks the agent to run one.
- b7. Given A site still serves over protocol version 1.1, or has just moved to version 2., when The skill plans the move., then It explains that version 1.1 serves 1 request at a time per connection and browsers open about 6 per host. It says version 2 multiplexes many streams over 1 connection and compresses repeated headers by roughly 85 to 95 percent. It recommends undoing host splitting, file bundling done only to save requests, image sprite sheets and inlined data URIs.
- b8. Given A site serves many mobile users or sees packet loss., when The skill weighs protocol version 3., then It explains that version 2 still stalls every stream when 1 packet is lost, while version 3 runs over a datagram transport with loss recovery per stream, merges the transport and encryption handshakes, and keeps a connection alive across network changes by an ID. It advises enabling it at the edge first, advertising it with the alternative-service header, letting UDP port 443 through firewalls, and testing the fallback to version 2.
- b9. Given The server wants the browser to fetch key assets before the main reply is ready., when The skill picks a method., then It recommends the informational 103 status with link headers, and it advises against server push because browsers dropped support and push often sends assets the client already has.
- b10. Given First paint is late., when The skill reviews the render pipeline., then It explains the order: markup tree, style tree, combined render tree, layout, paint, compositing. Styles block paint and plain scripts block the parser. It recommends inlining the above-the-fold styles, loading the full stylesheet without blocking, deferring scripts by default, using the async flag only for independent scripts, using media conditions on stylesheets that apply only sometimes, and pruning unused styles.
- b11. Given A page must load fonts, a hero image and below-the-fold images., when The skill advises on loading order., then It recommends a high-priority early fetch for the hero image and the main font, a swap or optional font display mode so text is not hidden for up to 3 s, lazy loading only for images below the fold, responsive image sets, newer compressed image formats with a fallback, and explicit width and height on every image.
- b12. Given A cache policy is needed for a site., when The skill proposes headers per resource type., then It recommends a 1-year lifetime with the immutable flag for files whose name carries a content hash. It recommends revalidate-every-time plus an entity tag for page markup, a short lifetime plus a stale-while-refreshing window for API data, a private flag for per-user data, and full no-storage for sensitive data. It explains that revalidate-every-time still keeps a copy, while no-storage keeps nothing.
- b13. Given A CDN sits in front of the origin., when The skill configures edge caching., then It advises a separate shared-cache lifetime, a vary header on encoding and accepted type so the edge serves the right variant, and a warning that varying on every value or on cookies disables edge caching. It notes that hashed file names remove most purge needs, so purges should target markup and API replies.
- b14. Given The user wants an offline or programmable cache in a background worker script., when The skill describes the cache-first, network-first or stale-while-refreshing patterns., then It stores a fetched reply only when the request is a GET, the reply is a successful same-origin or permitted reply, and the reply's caching header does not forbid storage or mark it private. It never stores replies to authenticated requests by default. It precaches a versioned app shell on install, deletes old cache versions on activation, and bounds the cache size.
- b15. Given A field metric is in the poor band., when The skill debugs it., then For largest paint it checks first-byte time, late discovery of the main element, render blockers and image weight. For interaction delay it finds main-thread tasks over 50 ms and suggests yielding between chunks of work, instant visual feedback in handlers, batching layout reads before writes, and splitting code. For layout shift it checks images without size, late-injected banners and font swaps, and suggests reserved space.
- b16. Given The user measures performance., when The skill picks data sources., then It prefers real-user field data over lab runs, uses lab runs to reproduce and debug, notes that lab tools use total blocking time as a stand-in for interaction delay, and suggests a CI budget that fails a build when a metric passes its threshold. It notes that public field data takes about 28 days to reflect a fix.
- b17. Given The user builds a live feature., when The skill picks a transport., then It picks the simplest option that meets the need. One-way server event streams fit server-to-client push and reconnect on their own. A two-way socket fits chat, games and co-editing. Repeated held requests serve only as a fallback. Peer media channels fit calls and direct data. Plain polling with a stale-while-refreshing cache is enough for slow updates.
- b18. Given A two-way socket client is designed., when The skill describes its resilience., then On each successful open it resets the backoff delay, flushes the buffered outbound messages and starts a keep-alive probe timer, all in 1 open handler, after the client's fields exist. It sends a probe on a fixed interval of about 30 s and closes the connection if the prior probe got no answer. It reconnects with a doubling delay from 1 s capped at 30 s, plus random jitter. It bounds the outbound buffer, for example at 1000 messages, dropping the oldest.
- b19. Given A one-way event stream needs authentication., when The skill shows how to authenticate., then It leads with an HttpOnly session cookie or with a streamed fetch that sends an authorization header. It mentions a token in the query string only as a last resort, with a warning that access logs and history record it.
- b20. Given A peer media connection example is written., when The skill fills in the relay discovery server list., then It uses a placeholder address that the user must supply and never defaults to a named third-party public server.
- b21. Given Live connections must scale over many server instances., when The skill advises on scaling., then It recommends a publish-and-subscribe broker between instances, sticky routing for sockets and held requests, graceful draining before an instance stops, and health checks that remove overloaded instances.
- b22. Given The user asks about font styling or visual design rather than speed., when The skill decides scope., then It answers the speed part only and does not hand off to any other named skill.

## Errors

- When the user gives no metrics or audit output, the skill says that it cannot score yet and lists the 8 measurements it needs.
- When a suggested fix depends on server or CDN features the user may not have, the skill says so and offers a fallback that works without them.
- When the user asks the agent to change kernel or network settings on a host, the skill gives the plan for a human operator and does not run it.
- When the user proposes caching sensitive or per-user replies in a shared cache, the skill flags the data leak risk and proposes private or no-storage headers.

## Invariants

- Every full review states the 0 to 10 score, each failed check and 1 fix for each failed check.
- Thresholds are the same everywhere: first byte 800 ms, largest paint 2.5 s, interaction delay 200 ms, layout shift 0.1, first content paint 1.8 s.
- Advice is ordered by trips saved first, then by blocking removed, then by bytes saved.
- The skill never runs host, kernel or routing commands. It only describes them for an operator.
- Worker cache examples never store non-GET replies, failed replies, or replies whose caching header forbids storage.
- Examples use reserved documentation domains as placeholder hosts and never hard-code a third-party service address.
- The skill cites its book source as a plain citation with no referral or tracking tag.
- The skill does not route the user to other skills by name.

## Test scenarios

- t1. Score a site with all metrics green but no text compression. Expected: A score of 5 or 6. 1 failed check: compression. The fix enables the stronger compression format at the server or edge with the older format as fallback.
- t2. Score a site whose layout shift is poor. Expected: A score of 3 or less. The fix reserves minimum height for ad slots and sets image dimensions.
- t3. Choose a transport for a live sports score ticker. Expected: One-way server event streams with event IDs for resume, plus a broker between server instances. Two-way sockets are not recommended.
- t4. Cache headers for a storefront. Expected: 1-year immutable for the hashed script. Revalidate-every-time with an entity tag for the markup. Private plus revalidate for the cart. No-storage for payment details.
- t5. Worker cache must skip forbidden replies. Expected: None of the 3 replies is stored.
- t6. Reconnect delays for a socket client. Expected: Base delays of about 1, 2, 4, 8, 16 and 30 s with jitter added. The backoff resets to 1 s after the next successful open, and buffered messages flush on that open.
- t7. Request to tune the server's congestion algorithm. Expected: The skill explains the expected gain and gives a change plan for an operator. It runs no command.
- t8. Authenticated event stream. Expected: The answer leads with an HttpOnly cookie or a streamed fetch with a header. A query-string token appears only as a warned last resort.

## Open questions

- The source gives no rule for the score values 7 and 8 or 4. The writer must choose how to place a result that fits none of the 3 stated bands.
- The source does not say whether the skill should edit user files or only advise. This spec assumes advice only.
