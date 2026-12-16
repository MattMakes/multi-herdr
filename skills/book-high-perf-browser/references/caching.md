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
- Do not vary on headers with many values, such as `User-Agent`. Each value makes a new cache entry, and the hit rate falls to near zero.
- Keep a personalized reply `private` or `no-store` instead of storing it in a shared cache. For a small fixed set of public variants, such as a language or a test group, make the variant an explicit part of the cache key at the edge, with a bounded list of values.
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
- the request URL is on the worker's explicit list of public routes. A cookie-authenticated reply carries no `Authorization` header, so only this list keeps account data out of the cache
- the status is 200 to 299 but not 206, and the reply type is `basic` (same origin) or `cors`
- the reply has no `Vary: *`
- the reply's `Cache-Control` has neither `no-store` nor `private`
- the reply's `Cache-Control` has neither `no-cache` nor `must-revalidate`, unless the route's contract says that a stale copy may be shown offline

Also precache a versioned shell of public routes in `install`, under the same conditions, delete this worker's old versions in `activate`, and cap the number of entries.

Build a network-first worker in these steps:

1. Choose a cache prefix that is unique to this app on the origin, for example `shop-app-`, and a version label, for example `v12`. Derive 2 cache names from them: one for the app shell and one for replies stored at run time. Cap the run-time cache at about 60 entries.
2. List the shell files: the start page, the hashed script and style files, and an offline fallback page. Each must be a public route.
3. In the `install` event, fetch every shell file and check each reply against every storage condition above. When all pass, open the shell cache and store them. When one fails, fail the install, so the old worker stays in charge. Keep the event open until that work ends.
4. In the `activate` event, list every cache name and delete each one that starts with this worker's prefix and is neither the current shell cache nor the current run-time cache. Leave every other name, because other apps on the origin own them.
5. When the page makes a request, let a non-GET request, and a request to a route that is not public, go past the worker untouched. Answer a GET request to a public route as follows:
   1. Ask the network for the resource.
   2. Put a copy of the reply in the run-time cache only when every storage condition above holds. Store a clone, because the body of a reply can be read only once. Do not wait for the store before you answer, and catch its error, so a failed cache write cannot replace a good network reply.
   3. After each store, remove the oldest entries until the cache is back within its cap.
   4. Give the network reply to the page.
   5. When the network request fails, give the cached copy instead. When no copy exists and the request is a page navigation, give the offline page. For any other request with no copy, give the network error, so a script, image or API call fails as it would without the worker.
6. To test the `Cache-Control` conditions, lower-case the header value and look for each directive as a whole directive, so that `private="Set-Cookie"` counts too.

With this worker, a POST reply is not stored (method check), a 500 reply is not stored (status check), a 206 range reply is not stored (status check), a reply of a signed-in account page is not stored (public route check), and a GET 200 marked `no-store` is not stored (header check).
