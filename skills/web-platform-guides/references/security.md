# Security guides

## security/overview

Use when: you harden or audit the browser side of a web application.
Rules:
1. Work in order: clean code, report-only policies, enforcement. A new app can enforce at once with reports; a large live site collects reports for days to weeks first. Enforced CSP and Trusted Types give the most value.
2. List what exists before you write policy: headers, inline code, third-party origins and unversioned scripts, popups, embeds both ways, device features, cross-site callers. Unlisted ones break.
3. Serve HTTPS only. Grow HSTS from about 300 s to `max-age=31536000; includeSubDomains; preload`, because a wrong long value locks users out.
4. Write untrusted data with `textContent`, created elements or `setHTML()`. Keep it out of `innerHTML`, `outerHTML`, `document.write`, `eval`, string timers, `script.src` and `setHTMLUnsafe`, because they can run script.
5. Name the session cookie with the `__Host-` prefix and set `Secure; HttpOnly; SameSite=Lax; Path=/` and no `Domain`, to stop script and subdomain access (`__Secure-` if that cannot work). In a third-party frame use `SameSite=None; Secure; Partitioned`.
6. Never framed: `frame-ancestors 'none'` and `X-Frame-Options: DENY`. Own frames: `'self'` and `SAMEORIGIN`. Partners: list them and omit `X-Frame-Options`, because it has no allowlist. Omit both only on public widgets.
7. Compare message origins with exact values, validate the payload, and name the target origin. Never send sensitive data to `*`, because any window can receive it.
8. Check WebSocket `Origin` against an allowlist in the handshake and answer 403 if missing or wrong, because CORS does not apply and cookies are sent. Do not depend on `Sec-Fetch-*` there. Use `wss://`.
9. Put no token in a WebSocket URL or `Sec-WebSocket-Protocol`, because they leak into logs. Use a hardened cookie or a first message with a short timeout. A `__Host-` cookie does not reach another subdomain. In Node `ws`, use no-server mode, so no second listener skips the check, and handle socket errors.
10. Define `Reporting-Endpoints`, also `default`, and use `'report-sample'`. Filter noise and remove personal data and tokens, because reports hold URLs.
11. Build CSP on a fresh 16-byte random nonce for each response plus `'strict-dynamic'`. Use hashes (SHA-256, 384 or 512) for static HTML and not host allowlists, because those are easy to bypass.
12. Pass the nonce to the template engine. Never add it by regular expression, because injected scripts get it too. Old browsers may get `https:` and `'unsafe-inline'` beside the strict tokens; new ones ignore them.
13. Use COOP `same-origin-allow-popups`; use `same-origin` only after a check of login and payment popups, because it cuts them off. Use CORP `same-origin` for the app, `same-site` for subdomains, `cross-origin` for public assets only.
14. Isolate only for `SharedArrayBuffer`: COOP `same-origin` with COEP `require-corp` or `credentialless`, because each subresource must then opt in by CORP or CORS, and frames by CORP and COEP. `Document-Isolation-Policy: isolate-and-credentialless` or `isolate-and-require-corp` keeps popup references.
15. Reject cross-site requests by `Sec-Fetch-*` before authentication, except GET navigations that are not `object` or `embed`. Permit a missing header (old browsers), send `Vary`, exempt webhooks and SSO, and drop `same-site` if a subdomain is not trusted.
16. Always send `nosniff`, `Referrer-Policy: strict-origin-when-cross-origin`, and a `Permissions-Policy` that turns off unused features, to shrink the attack surface. A frame needs both the header and `allow`.
17. Use SRI only for immutable versioned assets, with `crossorigin="anonymous"` and CORS, because a changed file is blocked.
18. Return a checked specific origin for CORS and answer preflights. CORS gives access and is not a defense; `*` fails with credentials.
19. Send `Clear-Site-Data: "cookies", "storage", "cache"` at logout, so no session data stays.

Example:

```js
import { randomBytes } from 'node:crypto';

export function securityHeaders(req, res, next) {
  const nonce = randomBytes(16).toString('base64');
  res.locals.nonce = nonce;
  res.setHeader('Reporting-Endpoints', 'default="/reports", csp="/reports"');
  res.setHeader('Content-Security-Policy', `script-src 'nonce-${nonce}' 'strict-dynamic' 'report-sample'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; require-trusted-types-for 'script'; report-to csp`);
  next();
}
```
Fallback: unknown headers are ignored. Test `window.trustedTypes` before you make a policy.
Support: `Document-Isolation-Policy`: Limited as of 2026-11, Chrome 137, Edge 137 (2025-05). No other date given.
See also: `security/trusted-types`, `security/sanitize-untrusted-html`, `security/validate-origins`, `security/secure-external-subresources`, `security/restrict-outbound-connections`, `security/local-network-access`

## security/client-side-encryption

Use when: the browser must encrypt data for a recipient so that the server cannot read it.
Rules:
1. Use `MLKEM768-X25519` by default, because it is a hybrid. Use `ML-KEM-768` for pure FIPS 203 and `ML-KEM-1024` for Category 5. Other names, such as `X-Wing`, throw `NotSupportedError`.
2. Expect these sizes in bytes (public, seed, capsule) when you check input: hybrid 1216, 32, 1120; ML-KEM-768 1184, 64, 1088; ML-KEM-1024 1568, 64, 1568.
3. Make the private key not extractable and store the `CryptoKey` in IndexedDB, so script cannot read its bytes. Never export it only to store it.
4. Use `raw-public`, `raw-seed` and `raw-secret`, because the new algorithms reject `raw`. The hybrid has no `spki` or `pkcs8`.
5. Import a public key only with `encapsulateKey` or `encapsulateBits`, and a private key only with the decapsulate usage, because other usages fail. `getPublicKey()` gives the public part of a private key.
6. Encapsulate anew for each message and send capsule, IV and ciphertext, so that no shared key repeats.
7. Name the AEAD as the shared key algorithm. Use `HKDF` with `deriveKey` and a specific `info` for context binding or several keys.
8. Use 12 new random IV bytes for each encryption, because a repeat with the same key breaks the cipher.
9. Give `AES-GCM` `length: 256` and `ChaCha20-Poly1305` no `length`, because it has none. Select ChaCha without AES hardware, AES for compatibility or FIPS 140.
10. Bind metadata with `additionalData`, so that a change makes `decrypt` reject with `OperationError`.
11. Get the recipient key by a trusted channel, and add signatures if the sender matters, because encryption does not authenticate the sender.

Example (it stops before encapsulation; read the result fields of `encapsulateKey()` in current documentation):

```js
const suite = 'MLKEM768-X25519';

export const supported = () =>
  SubtleCrypto.supports?.('encapsulateKey', suite, 'ChaCha20-Poly1305') === true;

export const makeRecipientKeys = () =>
  crypto.subtle.generateKey({ name: suite }, false, ['encapsulateKey', 'decapsulateKey']);

export async function seal(sharedKey, plaintext, additionalData) {
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const algorithm = { name: 'ChaCha20-Poly1305', iv, additionalData };
  return { iv, ciphertext: await crypto.subtle.encrypt(algorithm, sharedKey, plaintext) };
}
```
Fallback: test `SubtleCrypto.supports('encapsulateKey', 'MLKEM768-X25519', 'ChaCha20-Poly1305')` on the constructor. A probe of `encrypt` needs an IV. Else: ephemeral `X25519`, 256 bits by `deriveBits`, `HKDF` SHA-256, `AES-GCM` 256, with the ephemeral `raw` public key as capsule; `ECDH` P-256 before X25519. Name the suite in each record and bind capsule and recipient key in `info`. Do not infer the suite from key length.
Support: Web Crypto: Baseline Widely available, since 2017-09-19. X25519 `deriveBits`: Baseline Newly available since 2025-02-06 (Chrome 133, Edge 133, Firefox 130, Safari 17). KEM dates: not given. As of 2026-11.
See also: `security/digital-signatures`

## security/digital-signatures

Use when: you sign data in the browser or verify a signed artifact.
Rules:
1. Use `ML-DSA-65` by default, 44 for small size, 87 for Category 5. Draft names such as `Dilithium` throw `NotSupportedError`.
2. Expect these sizes in bytes (public, signature) when you check input: 44: 1312, 2420. 65: 1952, 3309. 87: 2592, 4627. The private seed has 32 bytes, `pkcs8` has 54.
3. Generate with `sign` and `verify`, import a public key only with `verify` and a private key only with `sign`, because other usages fail. Keep the private key not extractable, so script cannot read it.
4. Use `raw-public`, `raw-seed`, `spki`, `pkcs8` or `jwk` (`kty` `AKP`), because `raw` and `raw-private` are rejected.
5. Give ML-DSA and Ed25519 no `hash`, because they take none.
6. Bind each signature to its purpose with `context` of 0 to 255 bytes, so it cannot be reused elsewhere. A longer value rejects with `OperationError`. Verify needs the same bytes; none equals empty.

Example:

```js
const post = SubtleCrypto.supports?.('sign', 'ML-DSA-65') === true;
const name = post ? 'ML-DSA-65' : 'Ed25519';

export const makeKeys = () => crypto.subtle.generateKey({ name }, false, ['sign', 'verify']);

function frame(payload, context) {
  if (context.length > 255) throw new RangeError('context is over 255 bytes');
  if (post) return payload;
  const framed = new Uint8Array(1 + context.length + payload.length);
  framed[0] = context.length;
  framed.set(context, 1);
  framed.set(payload, 1 + context.length);
  return framed;
}

const params = (context) => (post ? { name, context } : { name });

export const sign = (key, payload, context) =>
  crypto.subtle.sign(params(context), key, frame(payload, context));

export const verify = (key, signature, payload, context) =>
  crypto.subtle.verify(params(context), key, signature, frame(payload, context));
```
Fallback: test the static `SubtleCrypto.supports('sign', 'ML-DSA-65')`. Else `Ed25519`, or `ECDSA` P-256 with SHA-256, with `raw` public keys. Classic algorithms ignore `context` silently, so prepend 1 length byte and the context on both sides. Record the suite with each signature, because the verifier can run in a different browser.
Support: Web Crypto: Baseline Widely available since 2017-09-19. Ed25519: Baseline Newly available since 2025-05-29 (Chrome 137, Edge 137, Firefox 129, Safari 17). ML-DSA dates: not given. As of 2026-11.
See also: `security/client-side-encryption`

## security/local-network-access

Use when: a public site connects to a LAN device or to a service on the user's machine.
Rules:
1. Expect a prompt only toward a more private space: public to local, or public or local to loopback. Local is private IPv4, link-local, `fc00::/7` and `.local`; loopback is `127.0.0.0/8`, `::1` and `localhost`.
2. Serve the page by HTTPS, because plain HTTP pages are refused.
3. Query the permission first: `granted` connects, `prompt` explains and connects on a click, `denied` shows how to change site settings. Listen for `change`, because the user can change it.
4. Do not start the first request at page load or from a service or shared worker, because the user has no context for the prompt.
5. Set `targetAddressSpace` on HTTP requests from an HTTPS page, because it exempts them from mixed content blocking. A resolved address in another space fails with `TypeError`.
6. Use `ws://` from HTTPS only for private or loopback IP literals, `localhost` and `.local`, and `wss://` for other names. `WebSocket` takes no options object.
7. Give `WebTransport` no option, because `ready` waits for the permission. Use `serverCertificateHashes` for a device certificate.
8. Delegate to cross-origin frames with `allow="local-network; loopback-network"` and the policy header on the top-level response, because both are checked.
9. Do not add the old private network preflight headers, because they are obsolete. Normal CORS headers are still necessary.
10. Test with the browser flag `--ip-address-space-overrides` or changed site settings, because a page on localhost makes no prompt.

Example:

```js
async function permissionState() {
  try {
    return (await navigator.permissions.query({ name: 'local-network' })).state;
  } catch {
    return 'prompt';
  }
}

export function connectOnClick(button, status, url) {
  button.addEventListener('click', async () => {
    if ((await permissionState()) === 'denied') {
      status.textContent = 'Allow local network access in the site settings.';
      return;
    }
    try {
      const response = await fetch(url, { mode: 'cors', targetAddressSpace: 'local' });
      status.textContent = response.ok ? 'Connected' : `Device error ${response.status}`;
    } catch {
      status.textContent = 'No answer. Check that the device is on and in this network.';
    }
  });
}
```
Fallback: the `try`/`catch` around the query is the feature test; treat an unknown name as `prompt`. Never query `local-network-access`, because it crashes old versions and `catch` cannot stop that. Handle fetch, socket and transport errors with useful advice.
Support: Limited as of 2026-11. Chrome 145, Edge 145 (2026-02). None: Firefox, Safari.
See also: `security/overview`, `security/restrict-outbound-connections`

## security/passkeys-overview

Use when: you start passkey work and need the common requirements.
Rules:
1. Use HTTPS, or `http://localhost` in development, because WebAuthn needs a secure context.
2. Make the RP ID equal to the domain, a registrable parent of it, or permitted by `/.well-known/webauthn` (related origins). A mismatch gives `SecurityError`.
3. Read the RP ID in the client from server data, never from `window.location.hostname`, because subdomains then get different IDs.
4. Use the AAGUID only as a hint for provider name and icon, never for a security decision, because it is not attested.
5. Use a proven server library, because verification is easy to get wrong: SimpleWebAuthn (JS), py_webauthn (Python), java-webauthn-server or WebAuthn4J (Java), fido2-net-lib (.NET), go-webauthn (Go), webauthn-ruby (Ruby), web-auth/webauthn-framework (PHP). On the client use the native API.
6. Give each ceremony 2 endpoints, options and verify, so the server owns the challenge.

Example:

```js
export async function postJSON(url, body = {}) {
  const response = await fetch(url, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });
  if (!response.ok) throw Object.assign(new Error(`HTTP ${response.status}`), { status: response.status });
  return response.json();
}

export async function signIn() {
  const options = await postJSON('/passkey/login/options');
  const publicKey = PublicKeyCredential.parseRequestOptionsFromJSON(options);
  const credential = await navigator.credentials.get({ publicKey });
  return postJSON('/passkey/login/verify', credential.toJSON());
}
```
Fallback: test `'PublicKeyCredential' in window`, then each method with `typeof`. Package `webauthn-polyfills` adds capabilities and JSON methods, including `toJSON()`. Bundle it or host it; from a CDN pin the exact version and add integrity. Signal methods have no polyfill.
Support: as of 2026-11. `getClientCapabilities()`: Baseline Newly available since 2025-02-06 (Chrome 133, Edge 133, Firefox 135, Safari 17.4). JSON parse methods: Baseline Newly available since 2025-03-31 (Chrome 129, Edge 129, Firefox 119, Safari 18.4). Signal methods: Limited, Chrome 132, Edge 132 (2025-01), Safari 26 (2025-09), none in Firefox.
See also: `security/passkey-registration`, `security/passkey-conditional-create`, `security/passkey-authentication`, `security/passkey-management`, `security/passkey-reauthentication`, `security/quick-sign-ins`

## security/passkey-registration

Use when: a signed-in user creates a passkey.
Rules:
1. Store id, user id, public key, type, device type (single or multi), backed-up flag, AAGUID, provider icon, name, transports, last used, registered time and counter, because later flows need them.
2. Send a fixed `rp.id`, a random challenge bound to the session, an opaque user id, algorithms -7 and -257, `excludeCredentials` with ids and transports, `residentKey: "required"` and `requireResidentKey: true`, so the passkey is discoverable and not a duplicate.
3. Set `userVerification` to `preferred`, or `required` for regulated uses. With `preferred`, turn off the library option that requires verification, or valid devices fail.
4. Set `authenticatorAttachment: "platform"` for promotion after login and omit it on the settings page, so that security keys work. 1 endpoint with a flag can do both.
5. Verify challenge, origin, RP ID and the user-present flag on the server, because the client is not trusted.
6. Hide the create button if `passkeyPlatformAuthenticator` or `conditionalGet` is absent, because the flow would fail.
7. Handle create errors apart from verify errors: `InvalidStateError` exists already, `NotAllowedError` cancel or timeout, `AbortError` abort, `SecurityError` configuration. Do not signal after a cancelled create, because nothing was made.
8. If the server rejects the credential, call `signalUnknownCredential` with `publicKey.rp.id` and the Base64URL id. After a network failure, check with the server first, because it can have stored the credential.

Example (`postJSON` throws an error with `status`):

```js
export async function createPasskey(postJSON) {
  const caps = await window.PublicKeyCredential?.getClientCapabilities?.();
  if (!caps?.passkeyPlatformAuthenticator || !caps.conditionalGet) return 'unsupported';
  const options = await postJSON('/passkey/create/options');
  const publicKey = PublicKeyCredential.parseCreationOptionsFromJSON(options);
  let credential;
  try {
    credential = await navigator.credentials.create({ publicKey });
  } catch (error) {
    if (error.name === 'InvalidStateError') return 'exists';
    if (error.name === 'NotAllowedError' || error.name === 'AbortError') return 'cancelled';
    throw error;
  }
  try {
    await postJSON('/passkey/create/verify', credential.toJSON());
    return 'created';
  } catch (error) {
    if (error.status === 400) {
      await PublicKeyCredential.signalUnknownCredential?.({ rpId: publicKey.rp.id, credentialId: credential.id });
    }
    throw error;
  }
}
```
Fallback: test `typeof window.PublicKeyCredential?.getClientCapabilities === 'function'`, and gate the signal call with `?.`. Package `webauthn-polyfills` adds the JSON methods. Offer password or other MFA.
Support: as of 2026-11. Capabilities: Baseline Newly available since 2025-02-06. JSON methods: Baseline Newly available since 2025-03-31. Signal methods: Limited, Chrome 132, Edge 132, Safari 26, none in Firefox.
See also: `security/passkeys-overview`, `security/passkey-conditional-create`, `security/passkey-management`

## security/passkey-conditional-create

Use when: you want to add a passkey without a prompt after a password login.
Rules:
1. Trigger it only immediately after a full password login with all factors complete and a session active, not after magic link, SMS or federation, because the browser ties it to a used password.
2. Abort a pending conditional `get()` first, because only 1 request can run.
3. Send `rp.id` and `excludeCredentials`, so that no duplicate is made.
4. Ignore `InvalidStateError`, `NotAllowedError` and `AbortError` without UI, because the user did not ask for this.
5. Relax user presence on the server only for this trigger, decided from session state and not a client flag, because a client flag can be forged. Keep it strict for explicit creation.
6. If the server rejects the credential, signal it as unknown, so the password manager removes it.

Example (`postJSON` throws an error with `status`):

```js
export async function upgradeToPasskey(loginController, postJSON) {
  const caps = await window.PublicKeyCredential?.getClientCapabilities?.();
  if (!caps?.conditionalCreate) return;
  loginController?.abort();
  const options = await postJSON('/passkey/upgrade/options');
  const publicKey = PublicKeyCredential.parseCreationOptionsFromJSON(options);
  let credential;
  try {
    credential = await navigator.credentials.create({ publicKey, mediation: 'conditional' });
  } catch (error) {
    if (['InvalidStateError', 'NotAllowedError', 'AbortError'].includes(error.name)) return;
    throw error;
  }
  try {
    await postJSON('/passkey/upgrade/verify', credential.toJSON());
  } catch (error) {
    if (error.status === 400) {
      await PublicKeyCredential.signalUnknownCredential?.({ rpId: publicKey.rp.id, credentialId: credential.id });
    }
    throw error;
  }
}
```
Fallback: test that `conditionalCreate` is true in `getClientCapabilities()`; else do nothing. Package `webauthn-polyfills` adds capabilities and JSON methods.
Support: no date for `conditionalCreate`, as of 2026-11. Capabilities: Baseline Newly available since 2025-02-06. JSON methods: Baseline Newly available since 2025-03-31. Signal methods: Limited, none in Firefox.
See also: `security/passkey-registration`, `security/passkey-authentication`

## security/passkey-authentication

Use when: users sign in with passkeys, by autofill or by a button.
Rules:
1. Send a fixed `rpId`, a random session challenge, empty `allowCredentials` and `userVerification` `preferred` or `required`, so that the user need not type a name.
2. Store the requested verification level in the session and enforce it at verify, because the client can lie.
3. Answer 404 if the credential id is not known, so that the client can tell this case from other failures.
4. Put `webauthn` last in `autocomplete` of the username field and label each field visibly, because autofill and users depend on it.
5. Use `autofocus` only on a dedicated sign-in page or dialog, with `aria-describedby`, because a focus jump elsewhere confuses.
6. At page load, if `conditionalGet`, start a conditional `get` with an abort signal, so that autofill offers passkeys.
7. On button click, abort it, make a new controller and run a normal `get`. If the user cancels, start the conditional request again, or autofill stays off.
8. Ignore `NotAllowedError` and `AbortError`, because they are normal. Show a message for a server failure.
9. Call `signalUnknownCredential` only on 404 and before login, with the server `rpId` and the Base64URL string `id`, not `rawId`, because other failures do not prove removal.

Example (`options` fetches the server options and `verify` posts the result and signals on 404; call `signIn(options, verify, 'conditional')` at load and `signIn(options, verify, 'optional')` on click):

```html
<form action="/login" method="post">
  <label>Username <input name="user" autocomplete="username webauthn"></label>
  <label>Password <input name="pass" type="password" autocomplete="current-password"></label>
  <button>Sign in</button>
  <button type="button" id="passkey">Use a passkey</button>
</form>
```

```js
let controller;
export async function signIn(options, verify, mediation) {
  const caps = await window.PublicKeyCredential?.getClientCapabilities?.();
  if (!caps || (mediation === 'conditional' && !caps.conditionalGet)) return;
  controller?.abort();
  controller = new AbortController();
  const { signal } = controller;
  try {
    const publicKey = PublicKeyCredential.parseRequestOptionsFromJSON(await options());
    await verify(await navigator.credentials.get({ publicKey, mediation, signal }));
  } catch (error) {
    if (error.name === 'NotAllowedError' && mediation !== 'conditional') return signIn(options, verify, 'conditional');
    if (error.name !== 'AbortError' && error.name !== 'NotAllowedError') throw error;
  }
}
```
Fallback: test `conditionalGet` in `getClientCapabilities()`; without it, skip the conditional calls and keep the password form. Package `webauthn-polyfills` adds capabilities and JSON methods.
Support: as of 2026-11. Capabilities: Baseline Newly available since 2025-02-06. JSON methods: since 2025-03-31. Signal methods: Limited, Chrome 132, Edge 132, Safari 26, none in Firefox.
See also: `security/passkeys-overview`, `security/quick-sign-ins`, `security/passkey-reauthentication`

## security/passkey-management

Use when: users view, rename or delete passkeys, and password managers must stay in sync.
Rules:
1. On the server list, rename and delete credentials and update user name and display name. Return 404 if the credential is not of the session user, so ids cannot be probed. Return `rpId` and the Base64URL user id.
2. Show provider icon, name, registered date, last used date, rename and delete in each row, and an empty state, so that users can tell passkeys apart.
3. Show a create button only if `passkeyPlatformAuthenticator` exists, because it would fail otherwise.
4. Call `signalAllAcceptedCredentials` on load and after a delete with all remaining ids from complete server data, because a wrong or empty list can hide valid passkeys.
5. Call `signalCurrentUserDetails` after a change of user name or display name. Keep a passkey nickname on the server only, because no signal carries it.
6. Use unpadded Base64URL ids (A-Z, a-z, 0-9, `-`, `_`, length modulo 4 not 1), also in tests, because wrong values throw `TypeError`.
7. Use the server `rpId`, and only log signal errors, because they are not fatal.
8. Look up the AAGUID in a local copy of a community registry (name, light icon, dark icon) for display only. Skip all zeros, because it means unknown.

Example:

```js
const isBase64url = (id) => /^[A-Za-z0-9_-]+$/.test(id) && id.length % 4 !== 1;

async function syncPasskeys({ rpId, userId, passkeys }) {
  const allAcceptedCredentialIds = passkeys.map((passkey) => passkey.id);
  if (![userId, ...allAcceptedCredentialIds].every(isBase64url)) return;
  try {
    await window.PublicKeyCredential?.signalAllAcceptedCredentials?.({ rpId, userId, allAcceptedCredentialIds });
  } catch (error) {
    console.warn('passkey sync failed', error);
  }
}

export async function load(render) {
  const response = await fetch('/passkeys');
  if (!response.ok) throw new Error(`HTTP ${response.status}`);
  const data = await response.json();
  render(data.passkeys);
  await syncPasskeys(data);
}

export async function remove(id, render) {
  const response = await fetch(`/passkeys/${encodeURIComponent(id)}`, { method: 'DELETE' });
  if (!response.ok) throw new Error(`HTTP ${response.status}`);
  await load(render);
}
```
Fallback: test each signal method, for example `typeof window.PublicKeyCredential?.signalAllAcceptedCredentials === 'function'`. Without it, list, rename and delete still work. Package `webauthn-polyfills` adds `getClientCapabilities`.
Support: as of 2026-11. Signal methods: Limited, Chrome 132, Edge 132 (2025-01), Safari 26 (2025-09), none in Firefox, no polyfill. Capabilities: Baseline Newly available since 2025-02-06.
See also: `security/passkey-registration`, `security/passkeys-overview`

## security/passkey-reauthentication

Use when: a signed-in user must confirm identity before a sensitive action.
Rules:
1. Require an active session and fill `allowCredentials` with that user's credentials and transports, because an empty list permits other accounts.
2. At verify, check that the credential owner equals the session user and reject all others, because the client is not trusted.
3. Abort background requests before the prompt, because only 1 request can run.
4. Set `userVerification: "required"` for high-risk actions, bind the result to the action and expire it fast, so that it cannot be reused.
5. On 404, signal the unknown credential with the server `rpId`, so the password manager drops it.

Example (`postJSON` throws an error with `status`):

```js
export async function confirmIdentity(action, postJSON, background) {
  background?.abort();
  const options = await postJSON('/reauth/options', { action });
  const publicKey = PublicKeyCredential.parseRequestOptionsFromJSON(options);
  const credential = await navigator.credentials.get({ publicKey });
  try {
    return await postJSON('/reauth/verify', { action, credential: credential.toJSON() });
  } catch (error) {
    if (error.status === 404) {
      await PublicKeyCredential.signalUnknownCredential?.({ rpId: options.rpId, credentialId: credential.id });
    }
    throw error;
  }
}
```
Fallback: test `typeof window.PublicKeyCredential?.parseRequestOptionsFromJSON === 'function'`; package `webauthn-polyfills` adds it. Gate the signal call. Offer another factor.
Support: as of 2026-11. JSON methods: Baseline Newly available since 2025-03-31 (Chrome 129, Edge 129, Firefox 119, Safari 18.4). Signal methods: Limited, none in Firefox.
See also: `security/passkey-authentication`, `security/quick-sign-ins`

## security/quick-sign-ins

Use when: a signed-out user starts an action and you want login in place.
Rules:
1. Expect a chooser if local passkeys or saved passwords exist, and `NotAllowedError` at once if none exist, so 1 branch can open the normal login.
2. Call it only from a user gesture just before a navigation to login (header sign-in, checkout, favorite, paywall), never on load, because it opens UI.
3. Check `immediateGet` first, because old browsers ignore the option and open a QR modal. Do not infer support from the browser name.
4. Pass no non-empty `allowCredentials` (rejected, to stop probing) and no `signal`. Abort a conditional request first. Private browsing always rejects.
5. Do not use it on the sign-in page, because it hides QR and security key options, or for reauthentication.
6. Branch on `cred.type`: `public-key` to passkey verify (404 for unknown, then signal), `password` to password verify with id and password, because the payloads differ.
7. Open the normal login with a return target on `NotAllowedError` only, because other errors are real failures.
8. After success complete the action, restore focus to the trigger or a control that still exists, and announce in a polite status region, so that users keep their place. For an inline form, focus the first field.

Example (`verifyPasskey` and `verifyPassword` are yours; the first signals on 404):

```js
async function authenticate(optionsJSON, verifyPasskey, verifyPassword) {
  const caps = await window.PublicKeyCredential?.getClientCapabilities?.();
  if (!caps?.immediateGet) throw new DOMException('not available', 'NotAllowedError');
  const publicKey = PublicKeyCredential.parseRequestOptionsFromJSON(optionsJSON);
  const cred = await navigator.credentials.get({ publicKey, password: true, uiMode: 'immediate' });
  return cred.type === 'public-key' ? verifyPasskey(cred.toJSON()) : verifyPassword(cred.id, cred.password);
}

export function quickSignIn(button, status, login, action, openLogin) {
  button.addEventListener('click', async () => {
    if (button.ariaBusy === 'true') return;
    button.ariaBusy = 'true';
    try {
      await login(authenticate);
      await action();
      status.textContent = 'Signed in. Your action is complete.';
      button.focus();
    } catch (error) {
      if (error.name === 'NotAllowedError') openLogin(location.href);
      else status.textContent = 'Sign-in failed. Try again.';
    } finally {
      button.ariaBusy = 'false';
    }
  });
}
```
Fallback: test `immediateGet`; return the same "not available" result, so that 1 path handles it. Password option: other browsers use form autofill. Fetch `optionsJSON` before the click, so that user activation stays.
Support: immediate mode: no date given, as of 2026-11. Password credentials: Limited, Chrome 60, Edge 79. Capabilities: Baseline Newly available since 2025-02-06. JSON methods: since 2025-03-31.
See also: `security/passkey-authentication`, `security/passkey-reauthentication`

## security/restrict-outbound-connections

Use when: a page or worker must be able to connect only to a known set of endpoints.
Rules:
1. Send `Connection-Allowlist` to cover all connections of the context, because CSP does not cover hints and WebRTC.
2. Write 1 parenthesized list with spaces: `response-origin` without quotes, patterns in double quotes, parameters after the closing parenthesis without quotes, because the parser is strict.
3. Test the header value, because bad syntax blocks everything. `()` blocks all on purpose. `data:`, `blob:`, `about:` and `filesystem:` stay permitted.
4. Give patterns a scheme and host, no regular expression groups, no relative path. Omit the trailing slash for a full origin, because a slash matches only the root. Write `https://` for `wss://` endpoints.
5. Include outbound link, form, login and payment targets, because navigations count.
6. Add `redirects=allow` or `webrtc=allow` only when necessary, because both are blocked by default.
7. Send it for `Sec-Fetch-Dest: document`, `iframe`, `worker`, `sharedworker` and `serviceworker` with `Vary: Sec-Fetch-Dest`. Make a service worker list a superset of its pages, or their requests fail.
8. Always report. Start report-only, or enforce a base list and report a stricter one, to find breaks early. A report has `url`, `connection`, `allowlist`, `disposition`.
9. Catch the `TypeError` of a blocked fetch and the socket error, and show a state, so that the user is not left waiting.
10. Do not use the iframe attribute or the embedded enforcement header in production, because they are off by default.

Example:

```js
const destinations = new Set(['document', 'iframe', 'worker', 'sharedworker', 'serviceworker']);

function allowlist(urls) {
  const items = urls.map((url) => {
    const { hostname, port } = new URL(url);
    return `"https://${hostname}${port ? `:${port}` : ''}"`;
  });
  return `(${['response-origin', ...items].join(' ')});report-to=connections`;
}

export function connectionPolicy(urls) {
  const value = allowlist(urls);
  return (req, res, next) => {
    res.vary('Sec-Fetch-Dest');
    if (destinations.has(req.get('Sec-Fetch-Dest'))) {
      res.set('Reporting-Endpoints', 'connections="/reports"');
      res.set('Connection-Allowlist-Report-Only', value);
    }
    next();
  };
}
```
Fallback: no polyfill and no script test; unsupported browsers ignore the header. Pair it with CSP: `default-src 'self'`, per-type lists, `form-action` (no fallback from `default-src`), `worker-src 'self'` without `blob:`, `object-src 'none'`, `base-uri 'self'`, `wss://` origins in `connect-src`. On static hosts use the meta element.
Support: Limited as of 2026-11. Chrome 152, Edge 152 (2026-08). None: Firefox, Safari.
See also: `security/overview`, `security/secure-external-subresources`

## security/sanitize-untrusted-html

Use when: you must show HTML that a user or another system wrote.
Rules:
1. Use `setHTML()`, because it parses, sanitizes and inserts in 1 step.
2. Do not use `setHTMLUnsafe()` or `Document.parseHTMLUnsafe()` for untrusted input, because they can permit script. The safe methods always remove it, and a custom config can only restrict more.
3. List an element in `replaceWithChildrenElements` to keep its text, because an element not in `elements` goes with its content.
4. To inspect first, use `Document.parseHTML()` and move its nodes. Do not serialize and parse again, because mutation XSS can return.
5. Sanitize on the server too if other clients, server pages or email show the content, and keep the 2 rule sets compatible.

Example:

```js
const elements = ['p', 'ul', 'ol', 'li', 'strong', 'em', 'a'];
const attributes = ['href'];

export async function showHTML(target, html) {
  if ('setHTML' in Element.prototype) {
    target.setHTML(html, { sanitizer: new Sanitizer({ elements, attributes }) });
    return;
  }
  const { default: DOMPurify } = await import('dompurify');
  target.innerHTML = DOMPurify.sanitize(html, {
    ALLOWED_TAGS: [...elements, '#text'],
    ALLOWED_ATTR: attributes,
    ALLOW_ARIA_ATTR: false,
    ALLOW_DATA_ATTR: false,
    KEEP_CONTENT: false,
    RETURN_TRUSTED_TYPE: 'trustedTypes' in window,
  });
}
```
Fallback: test `'setHTML' in Element.prototype`. If absent, import DOMPurify dynamically, as above. It has no equal of `replaceWithChildrenElements`. With Trusted Types, request a trusted value and permit the policy name `dompurify`.
Support: Limited as of 2026-11. Chrome 146, Edge 146 (2026-03), Firefox 148 (2026-02). None: Safari.
See also: `security/trusted-types`, `performance/out-of-order-html-streaming`

## security/secure-external-subresources

Use when: a page loads scripts, styles, fonts or images from another origin.
Rules:
1. Compute digests in the build from known bytes, or use the publisher's, never from a live response, because that can be the attack. Default `sha384-`.
2. Use immutable versioned URLs. For a mutable script omit integrity and restrict it by CSP or a sandboxed frame, because each update would break it.
3. List several digests with spaces to permit a change of file. Any match of the strongest algorithm passes.
4. Get CORS from the host and set `crossorigin`, because cross-origin integrity is blocked without both.
5. Set integrity, `crossorigin="anonymous"` and `referrerpolicy="no-referrer"` together on external scripts, styles and preloads, to send neither cookies nor URLs. Document default: `strict-origin-when-cross-origin`.
6. In CSS, quote the URL and use each modifier once, or the value is invalid. `cross-origin()` and `referrer-policy()` take keywords without quotes, `integrity()` a quoted string.
7. Pair `integrity()` with `cross-origin(anonymous)`, because backgrounds, `content`, `border-image-source` and `@import` use no-CORS by default, and filters same-origin.
8. Put font `format()` outside `url()`, because it belongs to `src`.

Example (replace the digest with the one from your build):

```html
<meta name="referrer" content="strict-origin-when-cross-origin">
<link rel="stylesheet" href="https://cdn.example/ui-4.2.1.css" integrity="sha384-BUILD_DIGEST" crossorigin="anonymous" referrerpolicy="no-referrer">
```

```css
@font-face {
  font-family: "Body";
  src: url("https://cdn.example/body-1.woff2") format("woff2");
  src: url("https://cdn.example/body-1.woff2" cross-origin(anonymous) referrer-policy(no-referrer)) format("woff2");
  src: url("https://cdn.example/body-1.woff2" cross-origin(anonymous) referrer-policy(no-referrer) integrity("sha384-BUILD_DIGEST")) format("woff2");
}
```
Fallback: use `<link>` instead of `@import` for cross-browser integrity. Use 3 separate declarations, as above; never put a plain URL in the same comma list as the verified one, because a failed check then loads it. Test `CSS.supports('background-image', 'url("a.png" cross-origin(anonymous) integrity("sha384-BUILD_DIGEST"))')`.
Support: `cross-origin()` and `referrer-policy()`: Limited, Chrome 150 (2026-06), Edge 150 (2026-07), Safari 26.2 (2025-12). `integrity()`: Limited, Chrome 150 (2026-06), Edge 150 (2026-07). HTML attributes: widely available. As of 2026-11.
See also: `security/overview`, `security/restrict-outbound-connections`

## security/trusted-types

Use when: you prevent DOM XSS in all code of a page.
Rules:
1. Make a named policy whose `createHTML` sanitizes, never one that returns its input, because that only hides the problem.
2. Give sinks only trusted values: `innerHTML`, `outerHTML`, `document.write`, `setHTMLUnsafe`, `Document.parseHTMLUnsafe`, script text, `eval`, script `src`, `Worker()`, `SharedWorker()`. Under enforcement a string throws.
3. Do not use an escape function as a sanitizer or put its output in an attribute or URL, because it makes text only. For text use `textContent`.
4. Use a temporary `default` policy that logs and sanitizes, to find old sinks.
5. Roll out report-only, fix, then enforce. Check that the framework and libraries produce trusted values, or they break.
6. List policy names in `trusted-types`, with `dompurify` and `default` if used, because unlisted names throw.
7. Prefer the header, because a meta element is weaker and must be first in `<head>`.
8. Make no policy for `setHTML()` and `Document.parseHTML()`, because they are safe already.

Example (send `Content-Security-Policy: require-trusted-types-for 'script'; trusted-types app dompurify`):

```js
import DOMPurify from 'dompurify';

const rules = {
  createHTML: (html) => DOMPurify.sanitize(html),
  createScriptURL: (value) => {
    const url = new URL(value, location.origin);
    if (url.origin !== location.origin) throw new TypeError('script origin not permitted');
    return url.href;
  },
};

export const policy = window.trustedTypes?.createPolicy('app', rules) ?? rules;

export function render(target, html) {
  target.innerHTML = policy.createHTML(html);
}
```
Fallback: test `window.trustedTypes`. If absent, use the rules object itself, as above, so that the sanitizer still runs.
Support: Baseline Newly available since 2026-02-24, as of 2026-11. Chrome 83, Edge 83 (2020-05), Firefox 148 (2026-02), Safari 26 (2025-09).
See also: `security/sanitize-untrusted-html`, `security/overview`

## security/validate-origins

Use when: you compare origins or sites in messages, redirects or links.
Rules:
1. Use `isSameOrigin` for privileged messages, because a sibling subdomain is a different origin.
2. Use `isSameSite` for redirect targets and link types across subdomains, because it includes the scheme and uses the public suffix list.
3. Compare 2 `Origin` objects, because a string throws `TypeError`.
4. Give `Origin.from` a URL string, `URL`, `<a>`, `<area>`, a same-origin window or worker scope, or a real message event. Use `self` or `.url` instead of `Location`, `Document`, `Request` or `Response`, because those throw, as do bad strings and `"null"`.
5. Wrap it in `try`/`catch` and return false, so that bad input fails closed. Synthetic events in tests need the `event.origin` string.
6. Never compare 2 `"null"` strings, because all opaque origins serialize so. Pin the `Origin` of the first init message of the expected frame window and compare later messages to it.
7. Start with `new Origin()`, because it matches nothing else.
8. Do not use `startsWith`, `includes`, `endsWith` or a split on dots, because an attacker can register a matching host.

Example:

```js
function extract(value) {
  try {
    if ('Origin' in globalThis) return Origin.from(value);
    const url = new URL(typeof value === 'string' ? value : value.origin);
    return url.origin === 'null' ? null : url.origin;
  } catch {
    return null;
  }
}

export function sameOrigin(a, b) {
  const [left, right] = [extract(a), extract(b)];
  if (!left || !right) return false;
  return typeof left === 'string' ? left === right : left.isSameOrigin(right);
}

export function listen(trustedURL, handle) {
  window.addEventListener('message', (event) => {
    if (!sameOrigin(event, trustedURL)) return;
    handle(event.data);
  });
}
```
Fallback: test `'Origin' in globalThis`. Else parse with `new URL()`, reject `"null"` and compare `origin`. For same-site use your own domain with an exact or dot-prefixed host and the same protocol, or a public suffix library. For sandboxed frames compare `event.source`, or use a transferred `MessagePort`.
Support: Limited as of 2026-11. Chrome 145, Edge 145 (2026-02), Safari 26.5 (2026-05). None: Firefox.
See also: `security/overview`

## security/verify-email-ownership

Use when: you must prove that a user owns an email address without a code by email.
Rules:
1. Send the origin trial token by header or meta, because it is a trial. Third-party trial use needs a registrant origin that is same-site with the issuer.
2. Put the email input and the hidden input in 1 form with a nonce of at least 128 bits, new for each render, kept in server session state and not a cookie. Serve it with `Cache-Control: no-store`, so that no nonce repeats.
3. Verify only on the server, and read and delete the nonce atomically at the POST, to stop replay.
4. Use proven SD-JWT and JOSE libraries, not your own parser, and pass the expected nonce, or key binding is not checked.
5. Check that issuer and key-binding tokens are present, `email_verified` is true and the email matches without case difference, because each can be absent.
6. Before any request to the issuer, check DNS TXT `_email-verification.<domain>` (`iss=<host>`) against `iss` exactly, to stop a false issuer. Then fetch `/.well-known/email-verification` by HTTPS, check `issuer`, and load the keys.
7. If the token has no `kid`, try each key, because some large providers omit it.
8. Permit only `Ed25519`, `ES256` and, in the transition, `EdDSA`, matched to the holder key. Check types `ev+sd-jwt` and `kb+jwt`, max age 5 min, clock tolerance 1 min, and audience equal to your origin, because looser checks permit forged or old tokens.
9. Do not treat proof of ownership as proof of delivery, because mail can still fail.
10. Never block login or sign-up on a missing or bad token. Use the normal code or link, because most users have no token.

Example (the server makes the nonce):

```html
<form method="post" action="/signup">
  <label for="email">Email</label>
  <input id="email" name="email" type="email" autocomplete="email" required>
  <input type="hidden" name="token" autocomplete="email-verification-token" nonce="SERVER_NONCE">
  <button>Continue</button>
</form>
```

```js
export async function signup(session, body, { takeNonce, verifyToken, sendEmail }) {
  const nonce = await takeNonce(session);
  try {
    if (body.token && nonce && (await verifyToken(body.token, { nonce, email: body.email }))) return 'verified';
  } catch (error) {
    console.warn('email token rejected', error.name);
  }
  await sendEmail(body.email);
  return 'email sent';
}
```
Fallback: an empty token is the test. Old browsers, domains without the record and users without a provider session send none, so send the normal email.
Support: origin trial, no Baseline status given, as of 2026-11. Based on the draft `draft-hardt-email-verification-02`.
See also: `security/overview`
