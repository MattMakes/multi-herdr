# WebMCP guides

## webmcp/overview

Use when: a web page offers its own client-side functions as named tools to a browser assistant, and you design those tools.
Rules:
1. Treat the page as the tool registry, because all code runs in the tab: no server, HTTP, SSE or stdio transport, and only tools, no resources or prompts.
2. Use JavaScript registration for dynamic cases and form attributes for standard forms, because each needs the least code there.
3. Name a tool by its exact effect with a verb, and say what it does instead of listing limits, so that the consumer picks correctly.
4. Put purpose and time of use in the description, and types, options, defaults and limits in the schema, because the consumer receives the schema already.
5. Accept raw user values and explain each parameter, so that the consumer need not calculate.
6. Validate in code, return clear errors and handle rate limits, because input is not checked for you.
7. Return only after the interface shows the new state, so that user and consumer see the same.
8. Keep tools small, separate and easy to combine, without call order in the text, because the consumer plans.
9. Register and remove tools with the page state, by abort signal, so that no stale tool stays.
10. Mark tools that do not change state as read-only, so that fewer confirmations are necessary.
11. Keep secrets out of the client and use checked server APIs, because users can read page code. Use workers or Wasm for heavy work.
12. Offer no destructive action without user confirmation in the interface, and no data that changes faster than the consumer can react.

Example:

```js
const tools = [
  { name: 'searchProducts', exposure: 'form', kind: 'read', confirm: false },
  { name: 'addToCart', exposure: 'javascript', kind: 'write', confirm: false },
  { name: 'deleteAccount', exposure: 'none', kind: 'write', confirm: true },
];

export const exposed = () =>
  'modelContext' in document ? tools.filter((tool) => tool.exposure !== 'none') : [];
```
Fallback: test `'modelContext' in document`. The page must work without tools.
Support: early preview as of 2026-11, no Baseline status. Chromium 146.0.7672.0 or later with the flag `#enable-webmcp-testing`, in a secure context. Community group draft, not a standard.
See also: `webmcp/agentic-forms`, `webmcp/agentic-javascript-tools`

## webmcp/agentic-forms

Use when: a self-contained standard form is to be a tool with markup only.
Rules:
1. Set a unique `toolname` and a `tooldescription` on the form, because the browser makes the JSON Schema from the controls.
2. Describe a parameter by meaning or sample values, not limits. The order is `toolparamdescription`, label text, `aria-description`. For a radio group set it on the nearest `fieldset`, because the group is 1 parameter.
3. In the submit handler prevent the default, validate, and if `agentInvoked` call `respondWith()` with a promise of the result or of 1 error string that names the fields, so that the consumer can correct them.
4. Use `toolautosubmit` only for queries and low-risk changes that a user can undo, because it submits without the user.
5. Omit it for deletion, reset, payment, orders, messages to people, publication, and password, role or billing changes, because these need a review.
6. Listen to `toolactivated` and `toolcancel` (they carry `toolName`) on `document.modelContext` from Chrome 156 and on `window` before. Test for the `on` property to select.
7. Style `:tool-form-active` and `:tool-submit-active`, so that users see the active form and the button that waits for review. Put each in its own rule, because an unknown selector drops the rule.
8. Do not use it for dependent fields, custom controls that do not serialize, or wizards, because the schema cannot describe them.
9. With Angular signal forms use `provideExperimentalWebMcpForms()` and `experimentalWebMcpTool`, not the attributes, or the form registers 2 times.

Example:

```html
<form id="search" toolname="searchProducts" tooldescription="Finds products by words in the name." toolautosubmit>
  <label for="words">Words</label>
  <input id="words" name="words" toolparamdescription="Product words, such as red kettle">
  <button>Search</button>
</form>
<style>
  form:tool-form-active { outline: 2px solid Highlight; }
  button:tool-submit-active { outline: 2px dashed Highlight; }
</style>
<script type="module">
  document.querySelector('#search').addEventListener('submit', (event) => {
    event.preventDefault();
    const words = new FormData(event.target).get('words').trim();
    const invalid = words === '' ? 'words: enter at least 1 word' : '';
    if (event.agentInvoked) event.respondWith(Promise.resolve(invalid || { searched: words }));
    document.querySelector('#words').setCustomValidity(invalid);
  });
</script>
```
Fallback: unknown attributes are ignored and the form works as usual. Test `event.agentInvoked` before `respondWith()`. In the real handler, run the search and update the page before the result promise resolves.
Support: not in any major browser without a flag, as of 2026-11. Early preview: Chromium 146.0.7672.0 or later with `#enable-webmcp-testing`.
See also: `webmcp/overview`, `webmcp/agentic-javascript-tools`

## webmcp/agentic-javascript-tools

Use when: tools depend on route or user state, or need code.
Rules:
1. Use `registerTool(definition, options)` in the page. `getTools` and `executeTool` are for assistants in the page and tests, because the browser runs tools itself.
2. Remove a tool by abort of the registration signal. It does not stop a run in progress.
3. Give the signal of `execute(input, { signal })` to `fetch`, or check `throwIfAborted()` between steps and clear timers. On cancel, roll back the interface and throw again, so that no half state stays.
4. Validate and apply defaults in `execute()`, because the browser does neither.
5. Return an error object with useful data, because a thrown message does not reach the consumer. Throw only if `signal.aborted`.
6. Return results that serialize to JSON. Use a plain function for memory work and an async one for I/O, to keep it simple.
7. Add `outputSchema` (Chrome 159) for several fields, new state or ids that another tool needs, and omit it for simple results. Include the error shape, for example by `anyOf`, or a check can hide the error. Return only declared fields.
8. Set `readOnlyHint` for reads, `consequentialHint` (Chrome 154) for high stakes, `untrustedContentHint` for content from others, `debugging` (Chrome 156) for developer tools. Keep the app confirmation, because a hint enforces nothing.
9. List secure origins in `exposedTo` for others, and the reader lists the provider in `fromOrigins`, because a tool is visible only to its origin. An insecure origin gives `SecurityError`.
10. From Chrome 155 `inputSchema` of a listed tool is an object copy and `executeTool` takes an object. For older versions retry with a JSON string only if the error text starts with "Failed to parse input", so other errors stay visible.
11. Expect a string from `executeTool`. It rejects on abort, removed tool, run error or input that cannot serialize.
12. Give stores to tools by factory functions, so that tests can replace them. Register from 1 controller for each view.
13. Use `useWebMCP` from `use-webmcp-tool` (React) or `@vueuse/core` (Vue), or `provideExperimentalWebMcpTools` or `declareExperimentalWebMcpTool` from `@angular/core`, because they own tests and cleanup. Set `enabled` instead of a conditional hook call. They can wrap results and errors.
14. Type with `webmcp-types` in `types` of `tsconfig.json`. The context is optional there, so check it.
15. Remove `navigator.modelContext` (deprecated in Chromium 150), `unregisterTool`, `provideContext` and `clearContext`, because they are obsolete.

Example:

```js
const cartTool = (cart) => ({
  name: 'addToCart',
  description: 'Adds a product to the cart.',
  inputSchema: { type: 'object', properties: { id: { type: 'string' } }, required: ['id'] },
  async execute(input, { signal }) {
    if (typeof input?.id !== 'string') return { error: 'id must be a string' };
    return cart.add(input.id, signal).then((count) => ({ count }), (error) => {
      if (signal.aborted) throw error;
      return { error: 'The product was not added.' };
    });
  },
});

export function enterView(cart) {
  const controller = new AbortController();
  if ('modelContext' in document) document.modelContext.registerTool(cartTool(cart), { signal: controller.signal });
  return () => controller.abort();
}
```
Fallback: test `'modelContext' in document` and register only then. It needs HTTPS. The page must work without tools.
Support: not in any major browser without a flag, as of 2026-11. Early preview: Chromium 146.0.7672.0 or later with `#enable-webmcp-testing`.
See also: `webmcp/overview`, `webmcp/agentic-forms`
