## What changes

The Chrome DevTools protocol client of `recreate` (`intakelib/recreate/cdp.py`) and `recreate browser`:

- The `horch browser endpoint` path passes `--chrome <installed Chrome>`, so horch never installs `chrome-headless-shell`. Without an installed Chrome, the client stops with `chrome_missing` and does not call horch.
- Each tab holds every `Document` request with `Fetch` before Chrome sends it. A request outside the origin allowlist fails with `BlockedByClient`, and `navigate` raises `origin_refused`. This covers redirect hops, script navigations and iframes. Subresources still load and count as excluded.
- A tab refuses `Input.*`, `Fetch.*` and any `userGesture` parameter. It closes any other page that appears in its browser context and reports `closed_pages`.
- A navigation ends on the `load` lifecycle event of its own frame and loader. A same-document navigation ends at once. The deadline holds while events queue.
- The socket is non-blocking. Writes, the handshake, discovery and replies share 1 deadline. `close()` does not wait for a blocked writer.
- Limits: a byte budget per event queue, at most 1024 fragments and 30 s per message, at most 10000 recorded requests, shortest-form frame lengths, valid close frames, an 8-digit `Content-Length` and a 16 KiB header.
- Replies need exactly 1 `result` object or 1 well-formed `error`. The JSON decoder refuses `NaN`, `Infinity` and duplicate keys.
- `--timeout` must be a finite number of seconds above 0. Diagnostics never print URL credentials. IPv6 origins compare in compressed form.
- The standalone Chrome has 1 record, `chrome.json`, with its PID, endpoint, start time and profile. Stop and reuse check the live process against that record before any signal. Start and stop hold a kernel `flock` on `start.lock`. Each of the 3 start attempts covers spawn, readiness and the record write.

## Why

The review of the client found that the default start could run a third-party installer and that Chrome could follow a redirect to a refused origin. It also found that `stop` could signal an unrelated process group. Further findings covered unbounded time and memory, loose protocol parsing and a lock that could expire a live owner.

## Gotchas

- `test_web_observe.py` needs its mock to send `Page.lifecycleEvent` `load` after `Page.navigate`. That change lands with the web observe fix.
- A standalone Chrome that an older client started has only `chrome.pid`, so `recreate browser stop` reports `false` for it. End that process by hand once.
- A Chrome started with `--disable-popup-blocking` can open a popup that sends 1 request before the client closes the page.
