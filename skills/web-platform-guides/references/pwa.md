# PWA guides

## pwa/install-web-app

Use when: a page gives the user a button to install this web app or a different one.
Rules:
1. Expect the browser to ask the user each time, because silent installation is not possible.
2. Use `<install>` for a trusted control with no script and no extra permission prompt; its style is restricted and its count on a page limited. Use `navigator.install()` for own design or large catalogs; a different app adds a permission prompt.
3. Give the manifest a stable same-origin `id`, names, `start_url`, `display: standalone` and icons of 192 and 512 px, link it from the document and keep its URL stable, because these identify the app.
4. Serve the manifest of a different app by HTTPS, without credentials or redirect, with a JSON content type, on the origin of its `start_url`, or it is rejected. CORS headers are not necessary.
5. If the target manifest has no `id`, give the computed one (`manifestid` or `manifestId`): `start_url` resolved against the manifest URL, with the query, without the fragment. It is only a check. A relative value resolves against the document base, so prefer an absolute one.
6. Do not cover, transform or copy the browser control, because users must trust it. Read `result` of `installresult`: `success`, `aborted` or `invalid-data`. Success also covers the opening of an installed app, so do not count installs by it.
7. Call `navigator.install()` directly in the click handler of a secure top-level document, or user activation is lost.
8. Handle `AbortError` (cancel, denied permission, no support, second attempt, navigation), `DataError` (bad manifest or id), `NotAllowedError` (no activation), `TypeError` (options), `InvalidStateError` (frame or detached), `SecurityError` (policy `web-app-installation` or sandbox), because each needs a different fix.
9. During the call use `aria-disabled`, not `disabled`, so focus stays. Report in `role="status"`. Keep the button after a cancel, because a cancel is normal.
10. Hide a custom button until a mechanism exists, because a dead button misleads.

Example:

```html
<button id="install" hidden>Install this app</button>
<p id="status" role="status"></p>
<script type="module">
  const [button, status] = ['#install', '#status'].map((id) => document.querySelector(id));
  const native = typeof Navigator.prototype.install === 'function';
  let saved = null;
  button.hidden = !native;
  if (!native) window.addEventListener('beforeinstallprompt', (event) => {
    event.preventDefault();
    [saved, button.hidden] = [event, false];
  });
  button.addEventListener('click', async () => {
    const event = saved;
    if (button.ariaDisabled === 'true' || (!native && !event)) return;
    [saved, button.ariaDisabled] = [null, 'true'];
    try {
      const choice = await (native ? navigator.install() : (event.prompt(), event.userChoice));
      status.textContent = choice?.outcome === 'dismissed' ? 'Not installed.' : 'The app is ready.';
    } catch (error) {
      status.textContent = error.name === 'AbortError' ? 'Not installed.' : 'Installation failed.';
    } finally { button.ariaDisabled = 'false'; }
  });
</script>
```
Fallback: test `typeof Navigator.prototype.install === 'function'`, else `beforeinstallprompt`, which works 1 time and for the current app only. With neither, show no button. Child content of `<install>` shows only without support: a help link or nothing. The app must work in the tab.
Support: as of 2026-11. `<install>`, `navigator.install()`: no major browser. `beforeinstallprompt`: Limited, Chrome 76 (2019-07), Edge 79 (2020-01). Manifest: Limited, Chrome 53 (2016-08), Edge 79, Safari 17 (2023-09), Safari iOS 15.4 (2022-03), none in Firefox.
See also: `pwa/migrate-web-app-origin`

## pwa/migrate-web-app-origin

Use when: an installed web app moves to a new origin of the same site.
Rules:
1. Move data by the server or cross-origin messages, because the migration carries only the installation (icons, shortcuts), not storage, cookies or permissions.
2. Keep the same registrable domain, because only a subdomain or path change is permitted.
3. Give the new manifest an `id` and list the old app id in `migrate_from`, so that the browser links the 2 apps.
4. Serve `/.well-known/web-app-origin-association` on the old origin with the new app id as key and `allow_migration` true, to stop a takeover by another origin.
5. Add `migrate_to` (`id`, `install_url`) to the old manifest if old installations must find the move without a visit to the new site.
6. Add `behavior: "force"` to the new entry only if the user must update or remove the old app, because it does not remove silently. The default is a suggestion.

Example, new manifest at `https://app.example.com`:

```json
{
  "id": "https://app.example.com/",
  "name": "Planner",
  "start_url": "/",
  "display": "standalone",
  "migrate_from": [{ "id": "https://www.example.com/planner/" }]
}
```

Association file on `https://www.example.com`:

```json
{
  "https://app.example.com/": { "allow_migration": true }
}
```

Banner on the old origin:

```html
<p role="note">This app has moved. <a href="https://app.example.com/">Open and install the new app</a></p>
```
Fallback: no feature test is given. Show the banner on the old origin for browsers without support. The user installs by hand, settings do not move, and the old app stays.
Support: Limited as of 2026-11. Chrome 149, Edge 149 (2026-06). None: Firefox, Safari.
See also: `pwa/install-web-app`
