# Built-in AI guides

## built-in-ai/prompt-api

Use when: the page needs free-form prompts to an on-device language model.
Rules:
1. Check `LanguageModel.availability()` (`available`, `downloadable`, `downloading`, `unavailable`) and never call `create()` for `unavailable`. A create that starts or joins a download needs a user gesture, else `NotAllowedError`. Show `downloadprogress` in a labelled progress element and announce the end politely.
2. Expect desktop only: Windows 10 or 11, macOS 13 or later, Linux or Chromebook Plus, 22 GB free disk, 16 GB RAM, 4 cores, 4 GB VRAM for a GPU. The network is necessary only for the download. Cross-origin frames need `allow="language-model"`. Do not use `window.ai`, because it is old.
3. Have the system text ready in `initialPrompts` at `create()`, because it cannot be set later and late text slows the first answer.
4. Create the session at clear intent, not at the final click, because the load takes time.
5. Use `prompt()` for short results and `promptStreaming()` for long ones, and join its chunks, because they are separate parts.
6. Make the output a polite live region from page load, with `aria-busy` true during the stream and false in `finally`, and do not move focus, so that assistive technology reads it once. Set `lang` if it is not the page language.
7. Declare input and output types (text; image, canvas, video frame; audio), because the model loads for them. Audio needs the GPU.
8. Expect the oldest messages to drop when the window is full (`contextUsage`, `contextWindow`). The system text stays.
9. Clone 1 base session for unrelated tasks, so that old history does not leak in. Destroy each clone, then the base, to free memory.
10. Restore a chat by its roles and contents as `initialPrompts`. Local storage is plain text and stays, so consider personal data.
11. Get structured data by a JSON Schema object in `responseConstraint` and parse in `try`, because words such as "JSON only" are not reliable. Cut text in code, because a strict `maxLength` can give nonsense. A last assistant message with `prefix: true` sets the start.
12. Stop by an `AbortController` signal in the prompt call, not in `create()`. Treat `AbortError` as normal, and move focus if the stop button hides.
13. Catch errors of create, prompt, stream and parse and show plain text in the live region, because each can fail.
14. Send only necessary input without HTML, because time grows with size. Cache by normalized input or hash for a short time, and let the user run again.
15. Give undo, history and manual edit, show progress, and never replace silently, so that the user keeps control. For near-instant results, a delay of 1 to 2 s can look more credible.
16. Do not trust output: use `textContent`, a sanitizer on the full joined output, or a streaming Markdown parser. Never set `innerHTML` for each chunk.

Example:

```js
export async function run(session, text, output, controller) {
  output.setAttribute('aria-busy', 'true');
  output.textContent = '';
  try {
    for await (const chunk of session.promptStreaming(text, { signal: controller.signal })) {
      output.textContent += chunk;
    }
  } catch (error) {
    if (error.name !== 'AbortError') output.textContent = 'No answer. Try again.';
  } finally {
    output.setAttribute('aria-busy', 'false');
  }
}
```
Fallback: test `'LanguageModel' in self`. If absent or `unavailable`, use a server endpoint or local model library, or disable the control with a clear message. Package `prompt-api-polyfill` can send text to a remote server, which loses privacy and costs money, so tell the user.
Support: Limited as of 2026-11. Chrome 148 desktop (2026-05). None: Edge, Firefox, Safari.
See also: `security/sanitize-untrusted-html`, `ui-behaviors/motion`, `built-in-ai/language-model`

## built-in-ai/language-model

Use when: you meet the class `LanguageModel`. This is an alias: "Prompt API" is the name of the feature, and the full guide is `built-in-ai/prompt-api`.
Rules:
1. Read `built-in-ai/prompt-api` for all rules, because there is no different fact here.
2. Call `availability()` before `create()`, never create for `unavailable`, and call it from a user gesture if it can download, else it rejects with `NotAllowedError`.
3. Put the system text in `initialPrompts`, because it cannot be set later.
4. Show output by `textContent`, because model output is not trusted. Call `destroy()` when done, to free memory.

Example:

```js
export async function openSession(system, onProgress) {
  if (!('LanguageModel' in self)) return null;
  if ((await LanguageModel.availability()) === 'unavailable') return null;
  return LanguageModel.create({
    initialPrompts: [{ role: 'system', content: system }],
    monitor(target) {
      target.addEventListener('downloadprogress', (event) => onProgress(event.loaded));
    },
  });
}
```
Fallback: test `'LanguageModel' in self`. Else use a server endpoint or local model library, or disable the control with a clear message.
Support: Limited as of 2026-11. Chrome 148 desktop (2026-05). None: Edge, Firefox, Safari.
See also: `built-in-ai/prompt-api`

## built-in-ai/language-detection

Use when: the page must find the language of a text on the device, for example before a translation or to set `lang`.
Rules:
1. Check `availability()`, then create in a click handler with a progress monitor, because a download needs a user gesture, else `NotAllowedError`. Never create for `unavailable`.
2. Read `detect()` as a ranked list with `detectedLanguage` and `confidence` from 0 to 1, because more than 1 language can fit.
3. Do not use it for 1 word or a very short phrase, because the accuracy is low.
4. Set a minimum confidence and keep the page language below it, because a wrong `lang` is worse than the default.
5. Use the result as translator source, filter model choice, `lang` or interface language. Text does not leave the device.
6. Expect desktop only (22 GB free disk, 16 GB RAM, 4 cores) and no workers. The browser removes the model if free disk falls below 10 GB. Cross-origin frames need `allow="language-detector"`, because the policy blocks them.
7. Call `destroy()` when the detector is not needed, to free memory.

Example:

```js
let detector;

export function setup(button, status) {
  button.addEventListener('click', async () => {
    if ((await LanguageDetector.availability()) === 'unavailable') {
      status.textContent = 'Language detection is not available here.';
      return;
    }
    detector ??= await LanguageDetector.create({
      monitor(target) {
        target.addEventListener('downloadprogress', (event) => {
          status.textContent = `Model ${Math.round(event.loaded * 100)} %`;
        });
      },
    });
  });
}

export async function languageOf(text, minimum = 0.7) {
  const [best] = (await detector?.detect(text)) ?? [];
  return best && best.confidence >= minimum ? best.detectedLanguage : document.documentElement.lang;
}
```
Fallback: test `'LanguageDetector' in self`. Else use a server endpoint, or disable the control and say why. Package `built-in-ai-task-apis-polyfills` can send text to a remote server, so tell the user.
Support: Limited as of 2026-11. Chrome 138 (2025-06), Edge 148 (2026-05). None: Firefox, Safari.
See also: `built-in-ai/translator`

## built-in-ai/summarizer

Use when: the page gives a short version of a text on the device.
Rules:
1. Use 1 options object for `availability()` and `create()`, because the answer depends on it. Never create for `unavailable`.
2. Choose `type` (`key-points`, `tldr`, `teaser`, `headline`), `format` (`markdown`, `plain-text`), `length` (`short`, `medium`, `long`) and `preference` (`auto`, `speed`, `capability`) explicitly, so the result fits the place.
3. Give a progress monitor when a download can start, because it takes long.
4. Check `navigator.userActivation.isActive` before a create that can download, because it needs a gesture, else `NotAllowedError`.
5. Give `sharedContext` for all calls and `context` for 1 call, for example the audience, to steer the text.
6. Send the visible text of the article, not its HTML, because markup adds size and noise.
7. Use `summarize()` for short and `summarizeStreaming()` for progressive output, so that users do not wait.
8. Set `lang` on the summary to `outputLanguage` if it is not the page language. Write by `textContent`, because output is not trusted.
9. Expect desktop only (22 GB free disk, 16 GB RAM, 4 cores), no workers, and `allow="summarizer"` for cross-origin frames. Call `destroy()` when done, to free memory.

Example:

```js
const options = { type: 'tldr', format: 'plain-text', length: 'short', outputLanguage: 'en' };

export async function summarizeInto(article, output, progress) {
  const state = 'Summarizer' in self ? await Summarizer.availability(options) : 'unavailable';
  if (state === 'unavailable') return 'unavailable';
  if (state !== 'available' && !navigator.userActivation.isActive) return 'needs click';
  const summarizer = await Summarizer.create({
    ...options,
    monitor(target) {
      target.addEventListener('downloadprogress', (event) => { progress.value = event.loaded; });
    },
  });
  try {
    output.textContent = await summarizer.summarize(article.innerText, { context: 'For new readers.' });
    output.lang = options.outputLanguage;
    return 'done';
  } finally {
    summarizer.destroy();
  }
}
```
Fallback: test `'Summarizer' in self`. If absent or `unavailable`, use a server endpoint or local model library, or disable the control with a clear message. Package `built-in-ai-task-apis-polyfills` can send text to a remote server, so tell the user.
Support: Limited as of 2026-11. Chrome 138, Edge 138 (2025-06). None: Firefox, Safari.
See also: `built-in-ai/prompt-api`

## built-in-ai/translator

Use when: the page translates short-lived text on the device.
Rules:
1. Use 1 options object with both BCP 47 codes for `availability()` and `create()`, because availability is for the pair. Never create for `unavailable`.
2. Create from a user gesture also for `downloading`, because the call joins the download, else `NotAllowedError`.
3. Use `translate()` for short and `translateStreaming()` for long text, so that users do not wait.
4. Set `lang` of the result to the target language, so that it is spoken correctly. Write by `textContent`, because output is not trusted.
5. Check the pair at run time. Chrome has 39 codes: ar, bg, bn, cs, da, de, el, en, es, fi, fr, hi, hr, hu, id, it, he, ja, kn, ko, lt, mr, nl, no, pl, pt, ro, ru, sk, sl, sv, ta, te, th, tr, uk, vi, zh, zh-Hant.
6. Tell users that no text goes to a server after the download, because it can decide their trust.
7. Expect desktop only (22 GB free disk, 16 GB RAM, 4 cores), no workers, and `allow="translator"` for cross-origin frames. Call `destroy()` when done, to free memory.

Example:

```js
const pair = { sourceLanguage: 'en', targetLanguage: 'fr' };

export async function setup(button, source, output, progress) {
  const state = 'Translator' in self ? await Translator.availability(pair) : 'unavailable';
  button.disabled = state === 'unavailable';
  if (state === 'unavailable') output.textContent = 'Translation is not available here.';
  if (state === 'downloadable') button.textContent = 'Download and translate';
  if (state === 'downloading') button.textContent = 'Join download and translate';
  button.addEventListener('click', async () => {
    try {
      const translator = await Translator.create({
        ...pair,
        monitor(target) {
          target.addEventListener('downloadprogress', (event) => { progress.value = event.loaded; });
        },
      });
      output.textContent = await translator.translate(source.value);
      output.lang = pair.targetLanguage;
      translator.destroy();
    } catch {
      output.textContent = 'No translation. Try again.';
    }
  });
}
```
Fallback: test `'Translator' in self`, not the old namespace. If absent or `unavailable`, use a server endpoint or local model library, or disable the control. Package `built-in-ai-task-apis-polyfills` can send text to a remote server, so tell the user.
Support: Limited as of 2026-11. Chrome 138 (2025-06), Edge 148 (2026-05), desktop only. None: mobile, Firefox, Safari.
See also: `built-in-ai/language-detection`
