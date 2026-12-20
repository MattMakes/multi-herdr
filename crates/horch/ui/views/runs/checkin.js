import { esc } from './format.js';

const banner = part => `<p class="rb-headline" id="checkin-headline">${esc(part.board.headline?.text)}</p>`;
const render = part => `${banner(part)}<section class="card rb-card" id="checkin-card-1"><p class="note">The Check-in cards are not built yet.</p></section>`;

export default { banner, render, actions: {} };
