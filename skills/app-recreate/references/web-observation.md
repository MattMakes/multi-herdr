# Web observation

`recreate browser` drives 1 shared headless Chrome. Each worker opens its own
isolated browser context and 1 tab, and disposes only that context.

## Commands

- `recreate browser probe [--endpoint URL] [--timeout S]` prints the endpoint
  source and the Chrome version.
- `recreate browser session-check --allow-origin ORIGIN [--allow-origin ...]
  --url URL [--endpoint URL] [--timeout S]` loads 1 allowed URL in an
  isolated tab and prints the recorded requests. `ORIGIN` is
  `scheme://host[:port]`. Requests outside the list are counted as excluded,
  not recorded. Credentials are removed from recorded URLs.
- `recreate browser stop` stops the standalone Chrome that `recreate`
  started. It never stops the Chrome of `horch`.

Exit 0 done, 1 browser or protocol failure, 2 caller mistake (a refused
endpoint, origin or option).

## Endpoint

The order is: `--endpoint`, then `APP_RECREATE_CDP_ENDPOINT`, then
`horch browser endpoint`, then a standalone Chrome. The address must be
loopback. `APP_RECREATE_CHROME` names the Chrome program for the standalone
case.

## Limits

`session-check` records request methods and URLs only. `recreate` does not yet
capture DOM, storage, scripts or traffic bodies, decode source maps, import a
HAR file or a bundle, run scenarios against a page, or serve a stand-in
backend. `acquire` does not accept a live web origin.
