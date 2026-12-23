- `horch cost` and the telemetry page price Opus 5.6, Sonnet 5.6, Haiku 5.5
  and `gpt-6.3-astra`. Before, their calls had no price. Haiku 5.5 and
  `gpt-6.3-astra` cost more for a long prompt, and each call is priced by its
  own prompt length.
- Sonnet 5.5 cache reads cost $0.10 per million tokens from 2026-10-07, not
  $0.20. A cost that telemetry already stored does not change.
- The aliases `opus`, `sonnet`, `haiku` and `astra` mean the newest model that
  has a price, for example in `horch cost --reprice opus`. Without a Codex
  model catalog, `astra` starts `gpt-6.3-astra`.
