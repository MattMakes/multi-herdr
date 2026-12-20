import { esc } from './format.js';

const crumb = entry => `<span class="rb-crumb">${esc(entry)}</span>`;
const crumbs = part => [part.state.mode, ...part.state.dive].map(crumb).join('<span class="rb-crumb-sep">/</span>');
const bar = part => `<div class="rb-crumbs" role="navigation" aria-label="Deep dive"><button data-action="run-back">← Back</button>${crumbs(part)}</div>`;
const render = part => `${bar(part)}<section class="card rb-card"><p class="note">Deep dives are not built yet.</p></section>`;
const load = async () => null;

export default { load, render, actions: {} };
