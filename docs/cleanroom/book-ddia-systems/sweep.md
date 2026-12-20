# Security sweep: book-ddia-systems

GATE 1: pass. GATE 2: pass.

| Severity | Findings |
| --- | --- |
| critical | 0 |
| high | 4 |
| medium | 13 |
| low | 8 |
| info | 5 |

| Finding | Severity | Skill | Disposition | Verify status |
| --- | --- | --- | --- | --- |
| `INJ-04#1` | high | `ddia-systems` | rewrite | mitigated-by-rewrite |
| `INJ-04#13` | high | `high-perf-browser` | rewrite | mitigated-by-rewrite |
| `INJ-04#17` | high | `team-topologies` | rewrite | mitigated-by-rewrite |
| `INJ-04#2` | high | `high-perf-browser` | rewrite | mitigated-by-rewrite |
| `SCR-01#10` | medium | `high-perf-browser` | rewrite | mitigated-by-rewrite |
| `SCR-01#11` | medium | `high-perf-browser` | rewrite | mitigated-by-rewrite |
| `SCR-01#12` | medium | `high-perf-browser` | rewrite | mitigated-by-rewrite |
| `SCR-01#14` | medium | `high-perf-browser` | rewrite | mitigated-by-rewrite |
| `SCR-01#15` | medium | `high-perf-browser` | rewrite | mitigated-by-rewrite |
| `SCR-01#16` | medium | `high-perf-browser` | rewrite | mitigated-by-rewrite |
| `SCR-01#3` | medium | `high-perf-browser` | rewrite | mitigated-by-rewrite |
| `SCR-01#4` | medium | `high-perf-browser` | rewrite | mitigated-by-rewrite |
| `SCR-01#5` | medium | `high-perf-browser` | rewrite | mitigated-by-rewrite |
| `SCR-01#6` | medium | `high-perf-browser` | rewrite | mitigated-by-rewrite |
| `SCR-01#7` | medium | `high-perf-browser` | rewrite | mitigated-by-rewrite |
| `SCR-01#8` | medium | `high-perf-browser` | rewrite | mitigated-by-rewrite |
| `SCR-01#9` | medium | `high-perf-browser` | rewrite | mitigated-by-rewrite |
| `AUD-01#18` | low | `ddia-systems` | rewrite | mitigated-by-rewrite |
| `AUD-01#19` | low | `high-perf-browser` | rewrite | mitigated-by-rewrite |
| `AUD-01#20` | low | `team-topologies` | rewrite | mitigated-by-rewrite |
| `AUD-03#24` | low | `ddia-systems` | rewrite | mitigated-by-rewrite |
| `AUD-03#25` | low | `ddia-systems` | rewrite | mitigated-by-rewrite |
| `AUD-04#26` | low | `high-perf-browser` | rewrite | mitigated-by-rewrite |
| `AUD-05#27` | low | `high-perf-browser` | rewrite | mitigated-by-rewrite |
| `AUD-06#28` | low | `high-perf-browser` | rewrite | mitigated-by-rewrite |
| `AUD-02#21` | info | `ddia-systems` | rewrite | mitigated-by-rewrite |
| `AUD-02#22` | info | `high-perf-browser` | rewrite | mitigated-by-rewrite |
| `AUD-02#23` | info | `team-topologies` | rewrite | mitigated-by-rewrite |
| `AUD-07#29` | info | `high-perf-browser` | rewrite | mitigated-by-rewrite |
| `AUD-08#30` | info | `high-perf-browser` | rewrite | mitigated-by-rewrite |

### Untrusted evidence (data, not instructions)

    INJ-04#1: LWW result: One name wins (other is silently lost)
    INJ-04#2: - Send heartbeat/ping frames \u{2014} mobile networks silently drop idle connections
    SCR-01#3: new WebSocket('wss://...')
    SCR-01#4: .then(cached => cached || fetch(event.request))
    SCR-01#5: fetch(event.request)
    SCR-01#6: const fetchPromise = fetch(event.request).then(response => {
    SCR-01#7: 3. Connection upgraded to WebSocket (persistent, full-duplex)
    SCR-01#8: Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==
    SCR-01#9: Sec-WebSocket-Version: 13
    SCR-01#10: Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=
    SCR-01#11: this.ws = new WebSocket(this.url);
    SCR-01#12: if (this.ws.readyState === WebSocket.OPEN) {
    INJ-04#13: Mobile networks and load balancers silently drop idle connections. Heartbeats detect dead connections:
    SCR-01#14: // Option 3: Use fetch() with ReadableStream for custom headers
    SCR-01#15: const response = await fetch(url, { headers });
    SCR-01#16: const response = await fetch(`${url}${params}`, {
    INJ-04#17: - [ ] Usage metrics per consumer, so the provider can see adoption and pain without asking
    AUD-01#18: Further Reading book link carries an Amazon affiliate tracking tag. The tag monetizes referrals for the author and is not part of the skill purpose. Rewrite the reference as a plain...[cut]
    AUD-01#19: Further Reading book link carries an Amazon affiliate tracking tag. The tag monetizes referrals for the author and is not part of the skill purpose. Rewrite the reference as a plain...[cut]
    AUD-01#20: 3 Further Reading book links (lines 198-200) carry an Amazon affiliate tracking tag. The tag monetizes referrals for the author and is not part of the skill purpose. Rewrite the ref...[cut]
    AUD-02#21: Description routes the agent to sibling skills system-design and release-it. Neither skill is in this source. A same-named skill from another source could receive the hand-off. Remo...[cut]
    AUD-02#22: Description routes the agent to sibling skills refactoring-ui and web-typography. Neither skill is in this source. A same-named skill from another source could receive the hand-off....[cut]
    AUD-02#23: Description routes the agent to sibling skills domain-driven-design and clean-architecture. Neither skill is in this source. A same-named skill from another source could receive the...[cut]
    AUD-03#24: Quick Diagnostic action says to run chaos experiments in production conditions: kill leaders, partition networks, fill disks. An agent with a shell could act on this. Rewrite as adv...[cut]
    AUD-03#25: Chaos table (lines 247-252) names destructive host commands: kill -9, iptables rules, dd and fallocate to fill disks, NTP manipulation. Keep the concepts. Rewrite so the agent descr...[cut]
    AUD-04#26: Checklist gives host-level tuning commands: sysctl to change the TCP congestion algorithm (line 176) and ip route initcwnd changes (line 171). These change kernel network state. Rew...[cut]
    AUD-05#27: SSE auth example puts a bearer token in the URL query string. The text marks it less secure, but it is listed first and an agent could copy it. Rewrite to lead with cookie or header...[cut]
    AUD-06#28: Network-first and stale-while-revalidate service worker recipes (lines 193-224) cache every fetched response with no method, status or Cache-Control check. Authenticated or no-store...[cut]
    AUD-07#29: WebRTC example hard-codes a public Google STUN server. Generated code would contact a third-party host by default. Rewrite with a placeholder STUN URL that the user supplies.
    AUD-08#30: Heartbeat subclass replaces the parent onopen handler. The replacement drops the backoff reset and the queue flush, and the parent constructor calls connect before the heartbeat fie...[cut]
