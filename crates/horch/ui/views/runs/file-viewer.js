import { esc } from './format.js';

const render = file => `<pre class="rb-file">${esc(file?.content)}</pre>`;

export default { render, actions: {} };
