# Privacy guides

## privacy/overview

Use when: a web application collects, stores or shares data about its users, or loads third parties.
Rules:
1. Protect by default instead of by many consent choices, because attention is limited.
2. Collect the least data at the coarsest level (an age range, not a birth date), nothing for a possible later use, and offer checkout without an account, because absent data cannot leak.
3. Use data only for its stated purpose and ask again for a new one, because consent is specific: a phone number for security is not for marketing.
4. Delete data when the purpose ends and add noise to aggregate statistics, so that individuals stay hidden.
5. Explain next to the field and before a permission prompt, not in a long policy, so that the choice is informed. Use no deceptive patterns.
6. Where supported, use `<geolocation>` for location with a normal button as child content, so that the request starts from the user.
7. At logout send `Clear-Site-Data: "cookies", "storage", "cache"` on a subresource, because a cache clear can block the display on slow devices. `"*"` also clears all other types.
8. Make deletion and opt-out as easy as sign-up, and give access and correction without a bad effect on the service, because these are user rights.
9. Mask emails, tokens and ids in logs, and rate-limit search and profile endpoints, to stop leaks and bulk reads.
10. Set the session cookie `Secure; HttpOnly; SameSite=Lax`, and embedded state `SameSite=None; Secure; Partitioned`. Do not depend on unpartitioned cross-site cookies, because browsers block them. Keep tokens and personal data out of `localStorage`, because scripts can read it.
11. Audit third-party requests regularly (developer tools, HAR) and load none on checkout or health pages unless necessary, because popular does not mean private.
12. For heavy embeds show a static image first, the frame after a click, in the provider's privacy mode. Use plain links with `rel="noopener"` for share buttons. Sign in by FedCM (`navigator.credentials.get` with `identity`), so the provider does not see the site before consent.
13. Send `Permissions-Policy: geolocation=(), camera=(), microphone=(), accelerometer=()` for unused features and `Referrer-Policy: strict-origin-when-cross-origin`, to limit what embeds learn.
14. Do not identify users covertly by canvas, fonts or devices. Test features, not the user agent string, and use client hints if device data is necessary, because the request is then visible.

Example:

```html
<div id="video" data-src="https://video.example/embed/42">
  <img src="/video-42.jpg" alt="" width="640" height="360">
  <button type="button">Load video from video.example</button>
</div>
<script type="module">
  const box = document.querySelector('#video');
  box.querySelector('button').addEventListener('click', () => {
    const frame = document.createElement('iframe');
    frame.src = box.dataset.src;
    frame.title = 'Workshop video';
    frame.width = '640';
    frame.height = '360';
    box.replaceChildren(frame);
    frame.focus();
  });
</script>
```
Fallback: the child content of `<geolocation>` holds a normal button. Test `'userAgentData' in navigator` before use. Catch a FedCM rejection and offer the redirect sign-in.
Support: no Baseline data given, as of 2026-11. Check each feature for your target browsers.
See also: `security/overview`
