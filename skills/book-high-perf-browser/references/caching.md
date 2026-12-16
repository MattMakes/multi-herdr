# Caching

## Cache-Control by resource type

| Resource | Header | Why |
|---|---|---|
| File with a content hash in its name (JS, CSS, fonts, images) | `Cache-Control: public, max-age=31536000, immutable` | the name changes when the content changes, so the old copy never goes stale. `immutable` stops revalidation even on reload |
| HTML page | `Cache-Control: no-cache` plus an `ETag` | the browser keeps a copy but asks first. An unchanged page costs only a `304 Not Modified` |
| API data that many users read | `Cache-Control: max-age=30, stale-while-revalidate=600` | fresh for 30 s. For the next 600 s the cache answers immediately with the old copy and refreshes it in parallel |
| Data for one signed-in user | `Cache-Control: private, no-cache` | only the user's browser may keep it, and it checks before each use |
| Sensitive data (payment, health, secrets) | `Cache-Control: no-store` | no cache keeps any copy |

`no-cache` and `no-store` are easy to confuse. `no-cache` stores the reply and revalidates it before each use. `no-store` stores nothing.

### Worked example: a storefront

| Asset | Header |
|---|---|
| `/assets/checkout.8e4f2a.js` | `public, max-age=31536000, immutable` |
| product page HTML | `no-cache`, with an `ETag` |
| `/api/cart` for the signed-in user | `private, no-cache` |
| payment details reply | `no-store` |

If someone proposes to cache the cart or payment reply at the CDN, warn that a shared cache can serve one customer's data to another, and keep the headers above.

## CDN and shared caches

- Set a separate CDN lifetime with `s-maxage`, which browsers ignore. Example: `Cache-Control: public, s-maxage=900, max-age=120`.
- Send `Vary: Accept-Encoding` so that the edge stores Brotli and gzip copies apart. Add `Accept` when the server picks the image format from that header.
- Do not vary on headers with many values, such as `User-Agent`, or on `Cookie`. Each value makes a new cache entry, and the hit rate falls to near zero.
- Hashed file names mean deploys need no purge for static assets. Purge only HTML and API replies.
- If the CDN ignores `stale-while-revalidate`, use a short `s-maxage` and accept a few slower requests after expiry.

## Service worker caches

Common strategies:

| Strategy | Use for |
|---|---|
| Cache first | the versioned app shell and hashed assets |
| Network first | HTML and API data where freshness matters, with the cache as the offline fallback |
| Stale while revalidate | data where a slightly old copy is fine |

The worker may store a reply only when all of these hold:

- the request method is GET
- the reply is OK (status 200 to 299) and its type is `basic` (same origin) or `cors`
- the reply's `Cache-Control` has neither `no-store` nor `private`
- the request carries no `Authorization` header (by default, authenticated replies are not stored)

Also precache a versioned shell in `install`, delete old versions in `activate`, and cap the number of entries.

Build a network-first worker in these steps:

1. Choose a version label, for example `v12`. Derive 2 cache names from it: one for the app shell and one for replies stored at run time. Cap the run-time cache at about 60 entries.
2. List the shell files: the start page, the hashed script and style files, and an offline fallback page.
3. In the `install` event, open the shell cache and add every shell file. Keep the event open until that work ends.
4. In the `activate` event, list every cache name and delete each one that is neither the current shell cache nor the current run-time cache.
5. When the page makes a request, let a non-GET request go past the worker untouched. Answer a GET request as follows:
   1. Ask the network for the resource.
   2. Put a copy of the reply in the run-time cache only when every storage condition above holds. Store a clone, because the body of a reply can be read only once.
   3. After each store, remove the oldest entries until the cache is back within its cap.
   4. Give the network reply to the page.
   5. When the network request fails, give the cached copy instead. When no copy exists, give the offline page.
6. To test the `Cache-Control` condition, lower-case the header value and look for `no-store` or `private` as whole directives, so that `private="Set-Cookie"` counts too.

With this worker, a POST reply is not stored (method check), a 500 reply is not stored (`ok` check), and a GET 200 marked `no-store` is not stored (header check).
