# WebAssembly guides

## wasm/cpp-on-the-web

Use when: C or C++ code must run in the browser through Emscripten.
Rules:
1. Set `-sSTRICT` (no legacy features), `-sEXPORT_ES6` (implies `-sMODULARIZE`), `-sENVIRONMENT=` with `web`, `worker` or both (removes Node code), `-sALLOW_MEMORY_GROWTH` and `-Wall -Werror`, so that the output is small and errors show early.
2. Release with `-O3` for speed or `-Os` or `-Oz` for size, and `-flto` at compile and link, without `-g` and `-sASSERTIONS`. Add `--closure=1` at link if no bundler minifies the glue code.
3. Debug with `-g` at compile, `-g`, `-gline-tables-only` or `-gsource-map` at link, and `-sASSERTIONS`, without optimization or LTO, so that errors map to source.
4. Omit default settings (`-sWASM`) and `=1`, use `-pthread` and `-m64`, separate lists by commas without brackets, and put long lists in a response file (`@file`), to keep commands readable.
5. Compile several files to objects and then link, because only changed files compile again.
6. Export only what is necessary, such as the entry point, `_malloc`, `_free` and the runtime method `HEAPU8`, because exports add size.
7. Process a full buffer in 1 call, because a call for each pixel or sample costs more than it gains.
8. Allocate, call, copy the result out, and free in `finally`. Read `HEAPU8` again after each call, because memory growth detaches the old buffer.
9. Move work of more than a few ms to a module worker and transfer the copied result, because it blocks the main thread.
10. Send COOP `same-origin` and COEP `require-corp` for `-pthread`, because threads need `SharedArrayBuffer`.
11. Run 1 frame for each turn with `emscripten_set_main_loop`, because a long loop blocks the page. For synchronous C that waits for async JavaScript use `-sJSPI` or `-sASYNCIFY`.
12. Make deep recursion a loop or set `-sSTACK_SIZE`, for example 1 MB, because the stack is 64 KB and an overflow can corrupt memory.
13. Link statically. Use `-sMAIN_MODULE` and `-sSIDE_MODULE` only for plugins at run time, because they add size and cost.
14. Run the Wasm build before the bundle step, because the bundler needs its output. CMake: `emcmake` and `emmake`. Autoconf: `emconfigure` with host `wasm32-unknown-emscripten` and no shared libraries, then `emmake`.
15. Test in a real browser with assertions and no console warning, then build the release without them, because they cost speed.

Example (compile: `emcc -O3 -flto -c filter.c -o filter.o`; link: `emcc -O3 -flto filter.o -o filter.js -sSTRICT -sEXPORT_ES6 -sENVIRONMENT=worker -sALLOW_MEMORY_GROWTH -sEXPORTED_FUNCTIONS=_filter,_malloc,_free -sEXPORTED_RUNTIME_METHODS=HEAPU8`):

```js
import createModule from './filter.js';
const ready = createModule();
self.addEventListener('message', async ({ data: { id, bytes } }) => {
  let [wasm, pointer] = [null, 0];
  try {
    wasm = await ready;
    pointer = wasm._malloc(bytes.length);
    if (pointer === 0) throw new Error('out of memory');
    wasm.HEAPU8.set(bytes, pointer);
    wasm._filter(pointer, bytes.length);
    const result = wasm.HEAPU8.slice(pointer, pointer + bytes.length);
    self.postMessage({ id, result }, [result.buffer]);
  } catch (error) {
    self.postMessage({ id, error: error.message });
  } finally {
    if (pointer !== 0) wasm._free(pointer);
  }
});
```
Fallback: test `typeof WebAssembly === 'object'`, and `crossOriginIsolated` before threads. Without it, use a JavaScript version or a server, or disable the feature with a message.
Support: no Baseline data given, as of 2026-11. Check each feature, such as threads, for your target browsers.
See also: `security/overview`
